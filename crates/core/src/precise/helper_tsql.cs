// The precise level of the DeepScannerr call graph for T-SQL: reads each
// SQL file with the T-SQL parser of Microsoft (ScriptDom), and prints as
// JSON on standard output the routines each file creates and the routines
// each of them calls. ScriptDom is a parser and runs nothing: no database is
// reached, and nothing of the scanned files is executed. The newest parser
// the ScriptDom given has (TSql170Parser, TSql180Parser...) is used. Written
// for C# 10, with what the SDK and ScriptDom hold only.
//
// Usage: dotnet exec DeepScannerrTSql.dll check <directory>
//
// <directory> holds `files.json`, the path of each file relative to the
// scanned directory, and for the file counted n from 0 a file named n that
// holds its text as UTF-8. Nothing else is read.
//
// Output: {"parser": the class of the parser,
//          "files": [{"read": whether the parser read it without error,
//                     "error": the first error, when it did not,
//                     "functions": [{"line", "end_line", "name"}],
//                     "calls": [{"line", "caller_line", "name"}]}]}
// in the order of `files.json`. A name is written in upper case, with its
// schema when the file writes one (`DBO.SAVE`), and its database before
// it (`SALES.DBO.SAVE`, `SALES..SAVE`). `caller_line` is the line of the
// routine the call is written in, 0 outside any.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.SqlServer.TransactSql.ScriptDom;

sealed class Routine
{
    public int Line;
    public int EndLine;
    public string Name;
}

sealed class Called
{
    public int Line;
    public string Name;
}

// Collects the routines a fragment creates and the routines it calls.
sealed class Collector : TSqlFragmentVisitor
{
    readonly Func<string, int, IList<Called>> reparse;
    // The line every call is reported at, for the text of dynamic SQL,
    // which has lines of its own; 0 for the line where it is written.
    readonly int at;
    public readonly List<Routine> Routines = new List<Routine>();
    public readonly List<Called> Calls = new List<Called>();

    public Collector(Func<string, int, IList<Called>> reparse, int at)
    {
        this.reparse = reparse;
        this.at = at;
    }

    int LineOf(TSqlFragment fragment)
    {
        return at > 0 ? at : fragment.StartLine;
    }

    static string Name(SchemaObjectName name)
    {
        if (name == null || name.BaseIdentifier == null)
        {
            return null;
        }
        string schema = name.SchemaIdentifier?.Value ?? "";
        string text = name.DatabaseIdentifier != null
            ? name.DatabaseIdentifier.Value + "." + schema + "." + name.BaseIdentifier.Value
            : (schema.Length > 0 ? schema + "." : "") + name.BaseIdentifier.Value;
        return text.ToUpperInvariant();
    }

    void Create(TSqlFragment statement, SchemaObjectName name)
    {
        string named = Name(name);
        if (named == null || at > 0)
        {
            return;
        }
        int last = statement.LastTokenIndex;
        int end = last >= 0 && last < statement.ScriptTokenStream.Count
            ? statement.ScriptTokenStream[last].Line
            : statement.StartLine;
        Routines.Add(new Routine { Line = statement.StartLine, EndLine = Math.Max(end, statement.StartLine), Name = named });
    }

    void Call(TSqlFragment fragment, string name)
    {
        if (name != null)
        {
            Calls.Add(new Called { Line = LineOf(fragment), Name = name });
        }
    }

    // A literal text, or literals joined with `+`.
    static string Literal(ScalarExpression expression)
    {
        if (expression is StringLiteral literal)
        {
            return literal.Value;
        }
        if (expression is BinaryExpression joined && joined.BinaryExpressionType == BinaryExpressionType.Add)
        {
            string left = Literal(joined.FirstExpression);
            string right = Literal(joined.SecondExpression);
            return left != null && right != null ? left + right : null;
        }
        return null;
    }

    public override void Visit(ProcedureStatementBody node)
    {
        Create(node, node.ProcedureReference?.Name);
    }

    public override void Visit(FunctionStatementBody node)
    {
        Create(node, node.Name);
    }

    public override void Visit(TriggerStatementBody node)
    {
        Create(node, node.Name);
    }

    public override void Visit(ViewStatementBody node)
    {
        Create(node, node.SchemaObjectName);
    }

    // EXEC name, EXEC @rc = name; not EXEC @variable.
    public override void Visit(ExecutableProcedureReference node)
    {
        ProcedureReference reference = node.ProcedureReference?.ProcedureReference;
        if (reference == null)
        {
            return;
        }
        string name = Name(reference.Name);
        Call(node, name);
        // sp_executesql N'...': the text is read as T-SQL too.
        if (name != null && name.EndsWith("SP_EXECUTESQL", StringComparison.Ordinal) && node.Parameters.Count > 0)
        {
            string text = Literal(node.Parameters[0].ParameterValue);
            if (text != null)
            {
                Calls.AddRange(reparse(text, LineOf(node)));
            }
        }
    }

    // EXEC ('...'): the text is read as T-SQL too.
    public override void Visit(ExecutableStringList node)
    {
        var text = new StringBuilder();
        foreach (ValueExpression part in node.Strings)
        {
            if (!(part is StringLiteral literal))
            {
                return;
            }
            text.Append(literal.Value);
        }
        Calls.AddRange(reparse(text.ToString(), LineOf(node)));
    }

    // dbo.Total(...): a function of a schema. One named alone is one of the
    // language's own, as T-SQL asks a function of the database for its schema.
    public override void Visit(FunctionCall node)
    {
        if (node.CallTarget is MultiPartIdentifierCallTarget target && node.FunctionName != null)
        {
            var parts = target.MultiPartIdentifier.Identifiers.Select(part => part.Value).ToList();
            parts.Add(node.FunctionName.Value);
            Call(node, string.Join(".", parts).ToUpperInvariant());
        }
    }

    // FROM dbo.Lines(@id): a function that returns a table.
    public override void Visit(SchemaObjectFunctionTableReference node)
    {
        Call(node, Name(node.SchemaObject));
    }
}

static class Program
{
    static Type parserType;

    static TSqlParser NewParser()
    {
        return (TSqlParser)Activator.CreateInstance(parserType, new object[] { true });
    }

    // The calls of a text of dynamic SQL, reported at `line`.
    static IList<Called> Reparse(string text, int line, int depth)
    {
        if (depth > 3)
        {
            return new List<Called>();
        }
        TSqlFragment fragment = NewParser().Parse(new StringReader(text), out IList<ParseError> errors);
        if (fragment == null || errors.Count > 0)
        {
            return new List<Called>();
        }
        var collector = new Collector((inner, at) => Reparse(inner, at, depth + 1), line);
        fragment.Accept(collector);
        return collector.Calls;
    }

    static int Main(string[] arguments)
    {
        if (arguments.Length != 2 || arguments[0] != "check")
        {
            Console.Error.WriteLine("usage: check <directory>");
            return 2;
        }
        string directory = arguments[1];
        string[] paths = JsonSerializer.Deserialize<string[]>(File.ReadAllText(Path.Combine(directory, "files.json")));
        // The newest parser of the ScriptDom given.
        var named = new Regex("^TSql([0-9]+)Parser$");
        parserType = typeof(TSqlParser).Assembly.GetTypes()
            .Where(type => !type.IsAbstract && typeof(TSqlParser).IsAssignableFrom(type) && named.IsMatch(type.Name))
            .OrderByDescending(type => int.Parse(named.Match(type.Name).Groups[1].Value))
            .First();

        var encoding = new UTF8Encoding(false);
        using (Stream standard = Console.OpenStandardOutput())
        using (var output = new Utf8JsonWriter(standard))
        {
            output.WriteStartObject();
            output.WriteString("parser", parserType.Name);
            output.WriteStartArray("files");
            for (int file = 0; file < paths.Length; file++)
            {
                string text = File.ReadAllText(Path.Combine(directory, file.ToString()), encoding);
                TSqlFragment fragment = NewParser().Parse(new StringReader(text), out IList<ParseError> errors);
                bool read = fragment != null && errors.Count == 0;
                var collector = new Collector((inner, at) => Reparse(inner, at, 1), 0);
                if (read)
                {
                    fragment.Accept(collector);
                }
                output.WriteStartObject();
                output.WriteBoolean("read", read);
                if (!read && errors != null && errors.Count > 0)
                {
                    output.WriteString("error", "line " + errors[0].Line + ": " + errors[0].Message);
                }
                output.WriteStartArray("functions");
                foreach (Routine routine in collector.Routines)
                {
                    output.WriteStartObject();
                    output.WriteNumber("line", routine.Line);
                    output.WriteNumber("end_line", routine.EndLine);
                    output.WriteString("name", routine.Name);
                    output.WriteEndObject();
                }
                output.WriteEndArray();
                output.WriteStartArray("calls");
                foreach (Called called in collector.Calls)
                {
                    Routine caller = collector.Routines.FirstOrDefault(
                        routine => routine.Line <= called.Line && called.Line <= routine.EndLine);
                    output.WriteStartObject();
                    output.WriteNumber("line", called.Line);
                    output.WriteNumber("caller_line", caller?.Line ?? 0);
                    output.WriteString("name", called.Name);
                    output.WriteEndObject();
                }
                output.WriteEndArray();
                output.WriteEndObject();
            }
            output.WriteEndArray();
            output.WriteEndObject();
        }
        return 0;
    }
}
