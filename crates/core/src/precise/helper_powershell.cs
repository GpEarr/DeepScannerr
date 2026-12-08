// The precise level of the DeepScannerr call graph for PowerShell: reads
// each PowerShell file with the parser of PowerShell itself
// (System.Management.Automation.Language.Parser), and prints as JSON on
// standard output the functions each file declares and the commands each
// of them runs. The parser only reads: no command is run, no runspace is
// opened, and nothing of the scanned files is executed. The parser itself
// loads a module for `using module`, an assembly for `using assembly` and
// the resources of DSC for a `configuration`, which it does in a runspace:
// so the first two are made comments before a file is read, and a
// `configuration` is read as a function of the same name, on the same
// lines. The helper stops at once if an assembly is ever loaded from
// anywhere but the runtime and its own directory, or if a runspace is
// there after a file is read. Written for C# 10,
// with what the SDK and System.Management.Automation hold only.
//
// Usage: dotnet exec DeepScannerrPowerShell.dll check <directory>
//
// <directory> holds `files.json`, the path of each file relative to the
// scanned directory, and for the file counted n from 0 a file named n that
// holds its text as UTF-8. Nothing else is read.
//
// Output: {"parser": the version of the parser's assembly,
//          "files": [{"read": whether the parser read it without error,
//                     "error": the first error, when it did not,
//                     "functions": [{"line", "end_line", "name"}],
//                     "calls": [{"line", "caller_line", "name"}]}]}
// in the order of `files.json`. A command is named in lower case, as
// written (`get-data`), without a path; `caller_line` is the line of the
// innermost function the command is written in, 0 outside any. A command
// run by dot-sourcing (`. ./lib.ps1`) or with a name the parser cannot
// tell (`& $command`) is left out.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Management.Automation.Language;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

static class Program
{
    static int Main(string[] arguments)
    {
        if (arguments.Length != 2 || arguments[0] != "check")
        {
            Console.Error.WriteLine("usage: check <directory>");
            return 2;
        }
        string directory = arguments[1];
        // The runtime and the helper are the only places code comes from.
        string runtime = Path.GetDirectoryName(typeof(object).Assembly.Location) + Path.DirectorySeparatorChar;
        string own = Path.GetDirectoryName(typeof(Program).Assembly.Location) + Path.DirectorySeparatorChar;
        AppDomain.CurrentDomain.AssemblyLoad += (_, loaded) =>
        {
            string location = loaded.LoadedAssembly.IsDynamic ? "" : loaded.LoadedAssembly.Location;
            if (location.Length > 0 && !location.StartsWith(runtime, StringComparison.Ordinal)
                && !location.StartsWith(own, StringComparison.Ordinal))
            {
                Console.Error.WriteLine("stopped: an assembly was loaded from " + location);
                Environment.Exit(3);
            }
        };
        // The runspaces of the process, which PowerShell keeps to itself.
        System.Reflection.PropertyInfo runspaces = typeof(System.Management.Automation.Runspaces.Runspace).GetProperty(
            "RunspaceList", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static);
        var configuration = new Regex(@"^([ \t]*)configuration(?=[ \t]+[\w-]+[ \t]*(\{|$))", RegexOptions.IgnoreCase | RegexOptions.Multiline);
        var loads = new Regex(@"^([ \t]*)using(?=[ \t]+(module|assembly)\b)", RegexOptions.IgnoreCase | RegexOptions.Multiline);
        string[] paths = JsonSerializer.Deserialize<string[]>(File.ReadAllText(Path.Combine(directory, "files.json")));
        var encoding = new UTF8Encoding(false);
        using (Stream standard = Console.OpenStandardOutput())
        using (var output = new Utf8JsonWriter(standard))
        {
            output.WriteStartObject();
            output.WriteString("parser", typeof(Parser).Assembly.GetName().Version?.ToString() ?? "");
            output.WriteStartArray("files");
            for (int file = 0; file < paths.Length; file++)
            {
                string text = File.ReadAllText(Path.Combine(directory, file.ToString()), encoding);
                text = loads.Replace(text, "$1#sing");
                text = configuration.Replace(text, "$1function     ");
                ScriptBlockAst tree = Parser.ParseInput(text, out Token[] _, out ParseError[] errors);
                if (runspaces?.GetValue(null) is System.Collections.ICollection opened && opened.Count > 0)
                {
                    Console.Error.WriteLine("stopped: the parser opened a runspace for " + paths[file]);
                    Environment.Exit(3);
                }
                bool read = tree != null && errors.Length == 0;
                output.WriteStartObject();
                output.WriteBoolean("read", read);
                if (!read && errors.Length > 0)
                {
                    output.WriteString("error", "line " + errors[0].Extent.StartLineNumber + ": " + errors[0].Message);
                }
                output.WriteStartArray("functions");
                if (read)
                {
                    foreach (Ast found in tree.FindAll(ast => ast is FunctionDefinitionAst, true))
                    {
                        var function = (FunctionDefinitionAst)found;
                        output.WriteStartObject();
                        output.WriteNumber("line", function.Extent.StartLineNumber);
                        output.WriteNumber("end_line", function.Extent.EndLineNumber);
                        output.WriteString("name", function.Name);
                        output.WriteEndObject();
                    }
                }
                output.WriteEndArray();
                output.WriteStartArray("calls");
                if (read)
                {
                    foreach (Ast found in tree.FindAll(ast => ast is CommandAst, true))
                    {
                        var command = (CommandAst)found;
                        if (command.InvocationOperator == TokenKind.Dot)
                        {
                            continue;
                        }
                        string name = command.GetCommandName();
                        if (string.IsNullOrEmpty(name))
                        {
                            continue;
                        }
                        name = name.Replace('\\', '/');
                        name = name.Substring(name.LastIndexOf('/') + 1).ToLowerInvariant();
                        int caller = 0;
                        for (Ast parent = command.Parent; parent != null; parent = parent.Parent)
                        {
                            if (parent is FunctionDefinitionAst function)
                            {
                                caller = function.Extent.StartLineNumber;
                                break;
                            }
                        }
                        output.WriteStartObject();
                        output.WriteNumber("line", command.Extent.StartLineNumber);
                        output.WriteNumber("caller_line", caller);
                        output.WriteString("name", name);
                        output.WriteEndObject();
                    }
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
