// The precise level of the DeepScannerr call graph for C#: asks the C#
// compiler (Roslyn) of the .NET SDK it is compiled with which method each
// call of a group of projects reaches, and prints it as JSON on standard
// output. It parses the sources and works out their types, and never
// generates an assembly; no analyzer and no source generator is loaded, and
// the only assemblies given to the compiler are the reference assemblies of
// the SDK, which it reads and never runs: nothing of the projects is loaded
// or run. Written for C# 10, with what the SDK holds only.
//
// Usage: dotnet exec DeepScannerrCSharp.dll check <directory>
//
// <directory> holds `project.json`:
//   {"references": the directory of the reference assemblies,
//    "web_references": the directory of those of ASP.NET Core, or null,
//    "frameworks": directories of those of .NET Framework,
//    "files": the path of each source, relative to the scanned directory
//             with "/",
//    "projects": [{"name", "files": positions in `files`,
//                  "references": positions in `projects`,
//                  "usings": the namespaces every file of it uses,
//                  "uncertain_usings": whether it may use others,
//                  "web": whether it has the shared framework of ASP.NET
//                         Core, through itself or a project it uses,
//                  "packages": the packages it or a project it uses
//                              names,
//                  "framework": the position in `frameworks` of the
//                               reference assemblies it is given in place
//                               of those of .NET, or null}]}
// and, for the source counted n from 0, a file named n that holds its text
// as UTF-8. Nothing else is read, but the reference assemblies.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text;
using System.Text.RegularExpressions;
using System.Text.Json;
using System.Threading;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;

static class DeepScannerrCSharp
{
    static int Main(string[] args)
    {
        if (args.Length != 2 || args[0] != "check")
        {
            return 2;
        }
        string output = null;
        // Deep expressions need a deep stack.
        var thread = new Thread(() =>
        {
            try
            {
                output = new Checker().Check(args[1]);
            }
            catch (Exception)
            {
                // What went wrong is not printed: it may quote the code.
                output = null;
            }
        }, 256 * 1024 * 1024);
        thread.Start();
        thread.Join();
        if (output == null)
        {
            return 5;
        }
        try
        {
            byte[] bytes = new UTF8Encoding(false).GetBytes(output);
            using (Stream stdout = Console.OpenStandardOutput())
            {
                stdout.Write(bytes, 0, bytes.Length);
                stdout.Flush();
            }
        }
        catch (Exception)
        {
            return 4;
        }
        return 0;
    }

    internal static string Quote(string text)
    {
        var quoted = new StringBuilder("\"");
        foreach (char c in text)
        {
            if (c == '"' || c == '\\')
            {
                quoted.Append('\\').Append(c);
            }
            else if (c < 0x20)
            {
                quoted.Append("\\u").Append(((int)c).ToString("x4"));
            }
            else
            {
                quoted.Append(c);
            }
        }
        return quoted.Append('"').ToString();
    }

    internal static void Strings(StringBuilder to, IEnumerable<string> values)
    {
        to.Append('[');
        string separator = "";
        foreach (string value in values)
        {
            to.Append(separator).Append(Quote(value));
            separator = ",";
        }
        to.Append(']');
    }
}

// A source, named by its path in the scanned directory.
sealed class Source
{
    public readonly string Path;
    public readonly string Text;
    // Where each line feed of the text is.
    readonly int[] feeds;

    public Source(string path, string text)
    {
        Path = path;
        Text = text;
        var found = new List<int>();
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '\n')
            {
                found.Add(i);
            }
        }
        feeds = found.ToArray();
    }

    // The line a place of the text is at, counted as the scan counts it:
    // one more than the line feeds before it. The lines of the compiler
    // are not used: it also ends a line at a carriage return, and a
    // `#line` directive moves them.
    public int Line(int offset)
    {
        int low = 0;
        int high = feeds.Length;
        while (low < high)
        {
            int middle = (low + high) >> 1;
            if (feeds[middle] < offset)
            {
                low = middle + 1;
            }
            else
            {
                high = middle;
            }
        }
        return low + 1;
    }
}

// Where a method, a constructor or a local function is written.
sealed class Place
{
    public string File;
    public int Line;
    public bool Body;
    // False when a part of it is compiled or not as a symbol says (`#if`):
    // the compiler read one of its forms only.
    public bool Resolved;
    // The names it calls that the compiler does not settle.
    public readonly SortedSet<string> Open = new SortedSet<string>(StringComparer.Ordinal);
}

sealed class Project
{
    public string Name;
    public int[] Files;
    public int[] References;
    public string[] Usings;
    public bool UncertainUsings;
    public bool Web;
    public string[] Packages;
    // The position of the reference assemblies of .NET Framework it is
    // given, or -1 for those of .NET.
    public int Framework = -1;
    // The reference assemblies of ASP.NET Core it is given.
    public readonly List<MetadataReference> WebReferences = new List<MetadataReference>();
    public readonly List<SyntaxTree> Kept = new List<SyntaxTree>();
    public readonly SortedSet<string> LeftOut = new SortedSet<string>(StringComparer.Ordinal);
    public SyntaxTree Implicit;
    public CSharpCompilation Compilation;
    public bool Building;
    public bool Built;
    // Whether every file of it may see the static members of a type, or
    // the extension methods of a namespace, that the compiler does not know.
    public bool Starred;
    public bool UnknownExtensions;
}

// One link, in the order the links are printed in.
sealed class Edge : IComparable<Edge>
{
    public string File;
    public int Line;
    public int Caller;
    public string CalleeFile;
    public int CalleeLine;
    public string Kind;
    public int Candidates;

    public int CompareTo(Edge other)
    {
        int order = string.CompareOrdinal(File, other.File);
        if (order == 0) order = Line.CompareTo(other.Line);
        if (order == 0) order = Caller.CompareTo(other.Caller);
        if (order == 0) order = string.CompareOrdinal(CalleeFile, other.CalleeFile);
        if (order == 0) order = CalleeLine.CompareTo(other.CalleeLine);
        if (order == 0) order = string.CompareOrdinal(Kind, other.Kind);
        if (order == 0) order = Candidates.CompareTo(other.Candidates);
        return order;
    }
}

sealed class Checker
{
    // The errors that only say the files are not one program: two `Main`,
    // statements outside any type in two files. The types are worked out
    // all the same.
    static readonly HashSet<string> NotOneProgram = new HashSet<string> { "CS0017", "CS8802", "CS8804" };

    static readonly SymbolEqualityComparer Same = SymbolEqualityComparer.Default;

    readonly Dictionary<SyntaxTree, Source> sources = new Dictionary<SyntaxTree, Source>();
    // The reference assemblies of each version of .NET Framework given.
    readonly List<List<MetadataReference>> frameworks = new List<List<MetadataReference>>();
    readonly Dictionary<SyntaxTree, SemanticModel> models = new Dictionary<SyntaxTree, SemanticModel>();
    readonly Dictionary<SyntaxTree, Project> owners = new Dictionary<SyntaxTree, Project>();
    // The files nothing is linked of: those with a syntax error.
    readonly HashSet<SyntaxTree> unread = new HashSet<SyntaxTree>();
    // The files that use every static member of a type that is not known:
    // any name used there without saying on what may be one of its methods.
    readonly HashSet<SyntaxTree> starred = new HashSet<SyntaxTree>();
    // The files that use a namespace, or the static members of a type,
    // that is not known: a method called on a value there may be an
    // extension method declared in it.
    readonly HashSet<SyntaxTree> unknownExtensions = new HashSet<SyntaxTree>();
    // The types the projects declare.
    readonly HashSet<INamedTypeSymbol> classes = new HashSet<INamedTypeSymbol>(Same);
    // Those declared in a file that is not read.
    readonly HashSet<INamedTypeSymbol> distrusted = new HashSet<INamedTypeSymbol>(Same);
    readonly Dictionary<(SyntaxTree, int), Place> declared = new Dictionary<(SyntaxTree, int), Place>();
    readonly Dictionary<Place, SyntaxNode> nodes = new Dictionary<Place, SyntaxNode>();
    // One of two functions written on one line: neither is linked.
    readonly HashSet<SyntaxNode> dropped = new HashSet<SyntaxNode>();
    // The names of the methods of the types that descend from a type that
    // is not known: such a type may override more than it shows.
    readonly HashSet<string> incomplete = new HashSet<string>(StringComparer.Ordinal);
    // The names of the extension methods of the projects that take
    // something of a type that is not known.
    readonly HashSet<string> extensionRivals = new HashSet<string>(StringComparer.Ordinal);
    // The names declared under a branch of `#if`, `#elif` or `#else`, in
    // any file of the group: the real build may leave one of them out, so
    // the calls of the name keep their syntactic links.
    readonly HashSet<string> conditionalNames = new HashSet<string>(StringComparer.Ordinal);
    // The files where an `#if` picks among `using` directives or the bases
    // of a type: what a name stands for in them depends on symbols that
    // are not known here, so nothing of them is linked.
    readonly HashSet<SyntaxTree> conditional = new HashSet<SyntaxTree>();
    // A name followed by what opens its arguments or its type arguments,
    // and the name of a type after the word that declares it.
    static readonly Regex NamedInText = new Regex(
        @"(?:\b(?:class|struct|record|interface)\s+@?(?<name>[\p{L}_][\p{L}\p{Nd}_]*))|(?:(?<name>[\p{L}_][\p{L}\p{Nd}_]*)\s*[(<])",
        RegexOptions.CultureInvariant);
    readonly Dictionary<INamedTypeSymbol, bool> unknown = new Dictionary<INamedTypeSymbol, bool>(Same);
    readonly Dictionary<INamedTypeSymbol, HashSet<INamedTypeSymbol>> ancestors =
        new Dictionary<INamedTypeSymbol, HashSet<INamedTypeSymbol>>(Same);
    readonly Dictionary<INamedTypeSymbol, HashSet<string>> rivals =
        new Dictionary<INamedTypeSymbol, HashSet<string>>(Same);
    readonly Dictionary<(ISymbol, ISymbol), List<Place>> overriding =
        new Dictionary<(ISymbol, ISymbol), List<Place>>(new Pairs());
    // The methods and receivers for which a method of the same name may
    // override or not: it takes something of a type not known.
    readonly HashSet<(ISymbol, ISymbol)> unsure = new HashSet<(ISymbol, ISymbol)>(new Pairs());
    readonly SortedSet<Edge> edges = new SortedSet<Edge>();

    sealed class Pairs : IEqualityComparer<(ISymbol, ISymbol)>
    {
        public bool Equals((ISymbol, ISymbol) left, (ISymbol, ISymbol) right)
        {
            return Same.Equals(left.Item1, right.Item1) && Same.Equals(left.Item2, right.Item2);
        }

        public int GetHashCode((ISymbol, ISymbol) pair)
        {
            return Same.GetHashCode(pair.Item1) * 31 + Same.GetHashCode(pair.Item2);
        }
    }

    public string Check(string directory)
    {
        JsonElement manifest;
        using (JsonDocument document = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(directory, "project.json"))))
        {
            manifest = document.RootElement.Clone();
        }
        string referenceDirectory = manifest.GetProperty("references").GetString();
        var paths = manifest.GetProperty("files").EnumerateArray().Select(path => path.GetString()).ToList();
        var projects = new List<Project>();
        foreach (JsonElement given in manifest.GetProperty("projects").EnumerateArray())
        {
            projects.Add(new Project
            {
                Name = given.GetProperty("name").GetString(),
                Files = given.GetProperty("files").EnumerateArray().Select(file => file.GetInt32()).ToArray(),
                References = given.GetProperty("references").EnumerateArray().Select(other => other.GetInt32()).ToArray(),
                Usings = given.GetProperty("usings").EnumerateArray().Select(used => used.GetString()).ToArray(),
                UncertainUsings = given.GetProperty("uncertain_usings").GetBoolean(),
                Web = given.GetProperty("web").GetBoolean(),
                Packages = given.GetProperty("packages").EnumerateArray().Select(name => name.GetString()).ToArray(),
                Framework = given.GetProperty("framework").ValueKind == JsonValueKind.Number
                    ? given.GetProperty("framework").GetInt32()
                    : -1,
            });
        }
        // A project of .NET Framework has its own libraries: none of ASP.NET
        // Core is given to it.
        foreach (Project project in projects.Where(project => project.Framework >= 0))
        {
            project.Web = false;
            project.Packages = new string[0];
        }
        JsonElement webDirectory = manifest.GetProperty("web_references");
        if (webDirectory.ValueKind == JsonValueKind.String)
        {
            GiveWebReferences(projects, webDirectory.GetString());
        }

        // The same references for every project: a type of a project is
        // then the same type for the projects that use it.
        string[] assemblies = Directory.GetFiles(referenceDirectory, "*.dll");
        Array.Sort(assemblies, StringComparer.Ordinal);
        var references = new List<MetadataReference>();
        foreach (string assembly in assemblies)
        {
            references.Add(MetadataReference.CreateFromFile(assembly));
        }
        // Those of each version of .NET Framework: the assemblies of the
        // directory, then the facades that forward the types of .NET
        // Standard to them.
        foreach (JsonElement framework in manifest.GetProperty("frameworks").EnumerateArray())
        {
            string directoryOf = framework.GetString();
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var given = new List<MetadataReference>();
            string facades = Path.Combine(directoryOf, "Facades");
            var files = Directory.GetFiles(directoryOf, "*.dll").OrderBy(path => path, StringComparer.Ordinal).ToList();
            if (Directory.Exists(facades))
            {
                files.AddRange(Directory.GetFiles(facades, "*.dll").OrderBy(path => path, StringComparer.Ordinal));
            }
            foreach (string assembly in files)
            {
                if (seen.Add(Path.GetFileName(assembly)))
                {
                    given.Add(MetadataReference.CreateFromFile(assembly));
                }
            }
            frameworks.Add(given);
        }

        // No symbol is defined: of the code under `#if` the compiler reads
        // what is compiled when none is.
        var options = new CSharpParseOptions(LanguageVersion.Latest, DocumentationMode.None, SourceCodeKind.Regular);
        var encoding = new UTF8Encoding(false);
        foreach (Project project in projects)
        {
            var trees = new List<SyntaxTree>();
            foreach (int file in project.Files)
            {
                string text = File.ReadAllText(Path.Combine(directory, file.ToString()), encoding);
                var source = new Source(paths[file], text);
                SyntaxTree tree = CSharpSyntaxTree.ParseText(SourceText.From(text, encoding), options, source.Path);
                sources[tree] = source;
                owners[tree] = project;
                trees.Add(tree);
                // What the compiler says of a file is never read: it may
                // quote the code.
                if (tree.GetDiagnostics().Any(found => found.Severity == DiagnosticSeverity.Error))
                {
                    unread.Add(tree);
                }
            }
            LeaveOut(project, trees);
        }

        var names = new HashSet<string>(StringComparer.Ordinal);
        for (int i = 0; i < projects.Count; i++)
        {
            Build(projects, i, references, options, names);
        }
        foreach (Project project in projects)
        {
            foreach (SyntaxTree tree in project.Kept)
            {
                Declare(tree);
            }
        }
        // Two functions written on one line cannot be told apart by the
        // line: neither is linked.
        var written = new Dictionary<(string, int), int>();
        foreach (Place place in declared.Values)
        {
            written.TryGetValue((place.File, place.Line), out int count);
            written[(place.File, place.Line)] = count + 1;
        }
        foreach (var entry in declared.ToList())
        {
            if (written[(entry.Value.File, entry.Value.Line)] > 1)
            {
                declared.Remove(entry.Key);
                if (nodes.TryGetValue(entry.Value, out SyntaxNode node))
                {
                    dropped.Add(node);
                }
            }
        }
        // The walker never enters a dropped function, so the functions written
        // inside it are not read: they must not be settled either.
        foreach (SyntaxNode node in dropped)
        {
            foreach (SyntaxNode inner in node.DescendantNodes().Where(IsFunction))
            {
                if (declared.TryGetValue((inner.SyntaxTree, inner.SpanStart), out Place nested))
                {
                    nested.Resolved = false;
                }
            }
        }
        foreach (INamedTypeSymbol type in classes)
        {
            bool doubtful = UnknownAncestor(type);
            foreach (IMethodSymbol method in type.GetMembers().OfType<IMethodSymbol>())
            {
                if (doubtful)
                {
                    incomplete.Add(Simple(method.Name));
                }
                if (method.IsExtensionMethod && DoubtfulParameters(method))
                {
                    extensionRivals.Add(method.Name);
                }
            }
        }
        foreach (Project project in projects)
        {
            Usings(project);
        }
        foreach (Project project in projects)
        {
            foreach (SyntaxTree tree in project.Kept)
            {
                ConditionalNames(tree);
            }
        }
        foreach (Project project in projects)
        {
            foreach (SyntaxTree tree in project.Kept)
            {
                if (!unread.Contains(tree) && !conditional.Contains(tree))
                {
                    new Calls(this, tree, project).Visit(tree.GetRoot());
                }
            }
        }

        var output = new StringBuilder("{\"projects\":[");
        string separator = "";
        foreach (Project project in projects)
        {
            var namespaces = new SortedSet<string>(StringComparer.Ordinal);
            var failed = new SortedSet<string>(StringComparer.Ordinal);
            var mistaken = new HashSet<SyntaxTree>();
            foreach (Diagnostic found in project.Compilation.GetDiagnostics())
            {
                if (found.Severity == DiagnosticSeverity.Error && found.Location.SourceTree != null
                    && !NotOneProgram.Contains(found.Id))
                {
                    mistaken.Add(found.Location.SourceTree);
                }
            }
            foreach (SyntaxTree tree in project.Kept)
            {
                List<string> declaredHere = Namespaces(tree);
                namespaces.UnionWith(declaredHere);
                if (mistaken.Contains(tree) || unread.Contains(tree))
                {
                    failed.UnionWith(declaredHere);
                }
            }
            output.Append(separator).Append("{\"namespaces\":").Append(namespaces.Count).Append(",\"failed\":");
            DeepScannerrCSharp.Strings(output, failed);
            output.Append(",\"left_out\":");
            DeepScannerrCSharp.Strings(output, project.LeftOut);
            output.Append('}');
            separator = ",";
        }
        output.Append("],\"edges\":[");
        separator = "";
        foreach (Edge edge in edges)
        {
            output.Append(separator).Append("{\"file\":").Append(DeepScannerrCSharp.Quote(edge.File))
                .Append(",\"line\":").Append(edge.Line).Append(",\"caller_line\":").Append(edge.Caller)
                .Append(",\"callee_file\":").Append(DeepScannerrCSharp.Quote(edge.CalleeFile))
                .Append(",\"callee_line\":").Append(edge.CalleeLine)
                .Append(",\"kind\":").Append(DeepScannerrCSharp.Quote(edge.Kind))
                .Append(",\"candidates\":").Append(edge.Candidates).Append('}');
            separator = ",";
        }
        output.Append("],\"functions\":[");
        separator = "";
        var functions = declared.Values.ToList();
        functions.Sort((left, right) =>
        {
            int order = string.CompareOrdinal(left.File, right.File);
            return order != 0 ? order : left.Line.CompareTo(right.Line);
        });
        foreach (Place place in functions)
        {
            output.Append(separator).Append("{\"file\":").Append(DeepScannerrCSharp.Quote(place.File))
                .Append(",\"line\":").Append(place.Line)
                .Append(",\"resolved\":").Append(place.Resolved ? "true" : "false").Append(",\"open\":");
            DeepScannerrCSharp.Strings(output, place.Open);
            output.Append('}');
            separator = ",";
        }
        return output.Append("]}\n").ToString();
    }

    static bool IsFunction(SyntaxNode node)
    {
        return node is MethodDeclarationSyntax || node is ConstructorDeclarationSyntax
            || node is LocalFunctionStatementSyntax;
    }

    // The name a method goes by: the one of an interface it implements by
    // name (`void IStore.Save()`) is the last part of it.
    static string Simple(string name)
    {
        int dot = name.LastIndexOf('.');
        return dot <= 0 ? name : name.Substring(dot + 1);
    }

    static string Joined(NameSyntax name)
    {
        return new string(name.ToString().Where(c => !char.IsWhiteSpace(c)).ToArray());
    }

    // The namespace a declaration is written in, the outer ones first.
    static string NamespaceOf(SyntaxNode node)
    {
        var parts = new List<string>();
        for (SyntaxNode at = node.Parent; at != null; at = at.Parent)
        {
            if (at is BaseNamespaceDeclarationSyntax within)
            {
                parts.Insert(0, Joined(within.Name));
            }
        }
        return string.Join(".", parts);
    }

    // The namespaces a file declares something in.
    static List<string> Namespaces(SyntaxTree tree)
    {
        var found = new List<string>();
        SyntaxNode root = tree.GetRoot();
        foreach (SyntaxNode node in root.DescendantNodes(inner => inner is CompilationUnitSyntax || inner is BaseNamespaceDeclarationSyntax))
        {
            if (node is BaseNamespaceDeclarationSyntax within)
            {
                string outer = NamespaceOf(within);
                found.Add(outer.Length == 0 ? Joined(within.Name) : outer + "." + Joined(within.Name));
            }
            else if (node.Parent is CompilationUnitSyntax && (node is MemberDeclarationSyntax))
            {
                found.Add("(global namespace)");
            }
        }
        if (found.Count == 0)
        {
            found.Add("(global namespace)");
        }
        return found;
    }

    // A type that two files declare, and not as the parts of one, would be
    // one type with the members of both: all of those files are left out.
    void LeaveOut(Project project, List<SyntaxTree> trees)
    {
        var declaring = new Dictionary<string, List<SyntaxTree>>(StringComparer.Ordinal);
        var whole = new HashSet<string>(StringComparer.Ordinal);
        foreach (SyntaxTree tree in trees)
        {
            foreach (SyntaxNode node in tree.GetRoot().DescendantNodes(inner => inner is CompilationUnitSyntax || inner is BaseNamespaceDeclarationSyntax))
            {
                string name;
                int arity;
                SyntaxTokenList modifiers;
                if (node is BaseTypeDeclarationSyntax type)
                {
                    name = type.Identifier.ValueText;
                    arity = (type as TypeDeclarationSyntax)?.TypeParameterList?.Parameters.Count ?? 0;
                    modifiers = type.Modifiers;
                }
                else if (node is DelegateDeclarationSyntax function)
                {
                    name = function.Identifier.ValueText;
                    arity = function.TypeParameterList?.Parameters.Count ?? 0;
                    modifiers = function.Modifiers;
                }
                else
                {
                    continue;
                }
                // A type of one file only (`file class`) is another type in
                // each file.
                if (modifiers.Any(modifier => modifier.ValueText == "file"))
                {
                    continue;
                }
                string key = NamespaceOf(node) + "." + name + "`" + arity;
                if (!declaring.TryGetValue(key, out List<SyntaxTree> files))
                {
                    declaring[key] = files = new List<SyntaxTree>();
                }
                files.Add(tree);
                if (!modifiers.Any(modifier => modifier.IsKind(SyntaxKind.PartialKeyword)))
                {
                    whole.Add(key);
                }
            }
        }
        var twice = new HashSet<SyntaxTree>();
        foreach (var entry in declaring)
        {
            if (entry.Value.Count > 1 && whole.Contains(entry.Key))
            {
                twice.UnionWith(entry.Value);
            }
        }
        foreach (SyntaxTree tree in trees)
        {
            if (twice.Contains(tree))
            {
                project.LeftOut.Add(sources[tree].Path);
            }
            else
            {
                project.Kept.Add(tree);
            }
        }
    }

    // Gives each project the reference assemblies of ASP.NET Core it may
    // use: all of them when it has the shared framework, and otherwise
    // those its packages are named after (a package of Microsoft.Extensions
    // that the shared framework also ships), with the assemblies these use
    // in turn. One reference for each assembly, shared by the projects, so
    // that a type of it is the same type in all of them.
    static void GiveWebReferences(List<Project> projects, string directory)
    {
        var byName = new SortedDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (string assembly in Directory.GetFiles(directory, "*.dll"))
        {
            byName[Path.GetFileNameWithoutExtension(assembly)] = assembly;
        }
        var shared = new Dictionary<string, MetadataReference>(StringComparer.OrdinalIgnoreCase);
        MetadataReference Reference(string name)
        {
            if (!shared.TryGetValue(name, out MetadataReference reference))
            {
                reference = MetadataReference.CreateFromFile(byName[name]);
                shared[name] = reference;
            }
            return reference;
        }
        foreach (Project project in projects)
        {
            var wanted = new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
            var pending = new Stack<string>(project.Web ? byName.Keys : project.Packages.Where(byName.ContainsKey));
            while (pending.Count > 0)
            {
                string name = pending.Pop();
                if (!wanted.Add(name))
                {
                    continue;
                }
                foreach (string used in UsedAssemblies(byName[name]))
                {
                    if (byName.ContainsKey(used))
                    {
                        pending.Push(used);
                    }
                }
            }
            foreach (string name in wanted)
            {
                project.WebReferences.Add(Reference(name));
            }
        }
    }

    // The names of the assemblies an assembly says it uses; none when it
    // cannot be read.
    static IEnumerable<string> UsedAssemblies(string path)
    {
        var found = new List<string>();
        try
        {
            using (FileStream stream = File.OpenRead(path))
            using (var image = new PEReader(stream))
            {
                MetadataReader reader = image.GetMetadataReader();
                foreach (AssemblyReferenceHandle handle in reader.AssemblyReferences)
                {
                    found.Add(reader.GetString(reader.GetAssemblyReference(handle).Name));
                }
            }
        }
        catch (Exception exception) when (exception is IOException || exception is BadImageFormatException
            || exception is InvalidOperationException || exception is UnauthorizedAccessException)
        {
        }
        return found;
    }

    // The compilation of a project, after those of the projects it uses.
    void Build(List<Project> projects, int index, List<MetadataReference> references, CSharpParseOptions options,
        HashSet<string> names)
    {
        Project project = projects[index];
        if (project.Built || project.Building)
        {
            return;
        }
        project.Building = true;
        var all = new List<MetadataReference>(
            project.Framework >= 0 && project.Framework < frameworks.Count ? frameworks[project.Framework] : references);
        all.AddRange(project.WebReferences);
        foreach (int other in project.References)
        {
            if (other < 0 || other >= projects.Count || other == index)
            {
                continue;
            }
            Build(projects, other, references, options, names);
            // Null for a project that uses this one in turn.
            if (projects[other].Compilation != null)
            {
                all.Add(projects[other].Compilation.ToMetadataReference());
            }
        }
        var trees = new List<SyntaxTree>(project.Kept);
        if (project.Usings.Length > 0)
        {
            var text = new StringBuilder();
            foreach (string used in project.Usings)
            {
                text.Append("global using global::").Append(used).Append(";\n");
            }
            project.Implicit = CSharpSyntaxTree.ParseText(SourceText.From(text.ToString(), new UTF8Encoding(false)), options, "");
            trees.Add(project.Implicit);
        }
        bool program = project.Kept.Any(tree =>
            ((CompilationUnitSyntax)tree.GetRoot()).Members.Any(member => member is GlobalStatementSyntax));
        string name = project.Name;
        if (!names.Add(name))
        {
            name = name + "_" + index;
            names.Add(name);
        }
        project.Compilation = CSharpCompilation.Create(
            name,
            trees,
            all,
            new CSharpCompilationOptions(
                program ? OutputKind.ConsoleApplication : OutputKind.DynamicallyLinkedLibrary,
                allowUnsafe: true,
                nullableContextOptions: NullableContextOptions.Enable));
        foreach (SyntaxTree tree in trees)
        {
            models[tree] = project.Compilation.GetSemanticModel(tree);
            owners[tree] = project;
        }
        project.Building = false;
        project.Built = true;
    }

    // Finds what one file declares: types, methods, constructors and local
    // functions.
    void Declare(SyntaxTree tree)
    {
        SemanticModel model = models[tree];
        Source source = sources[tree];
        bool mistaken = unread.Contains(tree);
        // An `#if` among the `using` directives, or in a type's header, changes
        // what the compiler binds in every function of the file, not only in
        // one. Trivia among the members of a type does not count here.
        bool conditionalHeader = tree.GetRoot().DescendantTrivia().Any(t => ConditionalTrivia(t)
            &&!(t.Token.Parent?.AncestorsAndSelf().OfType<BaseTypeDeclarationSyntax>().Any(type =>
                type.OpenBraceToken.Span.End <= t.SpanStart && t.Span.End <= type.CloseBraceToken.SpanStart) ?? false));
        if (conditionalHeader)
        {
            conditional.Add(tree);
        }
        foreach (SyntaxNode node in tree.GetRoot().DescendantNodes())
        {
            if (node is BaseTypeDeclarationSyntax || node is DelegateDeclarationSyntax)
            {
                if (model.GetDeclaredSymbol(node) is INamedTypeSymbol type)
                {
                    classes.Add(type.OriginalDefinition);
                    if (mistaken)
                    {
                        distrusted.Add(type.OriginalDefinition);
                    }
                }
            }
            else if (!mistaken && IsFunction(node) && model.GetDeclaredSymbol(node) is IMethodSymbol)
            {
                bool body;
                if (node is BaseMethodDeclarationSyntax method)
                {
                    body = method.Body != null || method.ExpressionBody != null;
                }
                else
                {
                    var local = (LocalFunctionStatementSyntax)node;
                    body = local.Body != null || local.ExpressionBody != null;
                }
                var place = new Place
                {
                    File = source.Path,
                    Line = source.Line(node.SpanStart),
                    Body = body,
                    Resolved = !conditionalHeader && !Conditional(node),
                };
                declared[(tree, node.SpanStart)] = place;
                nodes[place] = node;
            }
        }
    }

    // Adds the names of what one file declares under a branch of `#if`,
    // `#elif` or `#else`: the functions, the types, and the methods of the
    // types. A constructor goes by the name of its type. In a branch that
    // is not compiled nothing is declared for the compiler: there, every
    // name written as a function or a type is taken, from the text.
    void ConditionalNames(SyntaxTree tree)
    {
        SyntaxNode root = tree.GetRoot();
        foreach (SyntaxTrivia trivia in root.DescendantTrivia())
        {
            if (trivia.IsKind(SyntaxKind.DisabledTextTrivia))
            {
                foreach (Match found in NamedInText.Matches(trivia.ToString()))
                {
                    conditionalNames.Add(found.Groups["name"].Value);
                }
            }
        }
        // Each branch of a directive group as the span it runs over, found
        // with a stack: an `#if` opens a branch, `#elif`/`#else` end one and
        // open the next, `#endif` ends the last.
        var branches = new List<(int Start, int End)>();
        var open = new Stack<int>();
        foreach (DirectiveTriviaSyntax directive in root.DescendantTrivia()
            .Select(trivia => trivia.GetStructure()).OfType<DirectiveTriviaSyntax>())
        {
            if (directive is IfDirectiveTriviaSyntax)
            {
                open.Push(directive.Span.End);
            }
            else if (directive is ElifDirectiveTriviaSyntax || directive is ElseDirectiveTriviaSyntax)
            {
                if (open.Count > 0)
                {
                    branches.Add((open.Pop(), directive.SpanStart));
                    open.Push(directive.Span.End);
                }
            }
            else if (directive is EndIfDirectiveTriviaSyntax && open.Count > 0)
            {
                branches.Add((open.Pop(), directive.SpanStart));
            }
        }
        // A group that is never closed runs to the end of the file.
        foreach (int start in open)
        {
            branches.Add((start, root.Span.End));
        }
        foreach ((int start, int end) in branches)
        {
            foreach (SyntaxNode node in root.DescendantNodes())
            {
                if (node.SpanStart < start || node.SpanStart >= end)
                {
                    continue;
                }
                switch (node)
                {
                    case BaseTypeDeclarationSyntax type:
                        conditionalNames.Add(type.Identifier.ValueText);
                        foreach (MethodDeclarationSyntax method in type.ChildNodes().OfType<MethodDeclarationSyntax>())
                        {
                            conditionalNames.Add(method.Identifier.ValueText);
                        }
                        break;
                    case MethodDeclarationSyntax method:
                        conditionalNames.Add(method.Identifier.ValueText);
                        break;
                    case LocalFunctionStatementSyntax local:
                        conditionalNames.Add(local.Identifier.ValueText);
                        break;
                    case ConstructorDeclarationSyntax constructor:
                        conditionalNames.Add(constructor.Identifier.ValueText);
                        break;
                }
            }
        }
    }

    // A directive that picks code, or the text a directive hides.
    static bool ConditionalTrivia(SyntaxTrivia trivia)
    {
        return trivia.IsKind(SyntaxKind.IfDirectiveTrivia) || trivia.IsKind(SyntaxKind.ElifDirectiveTrivia)
            || trivia.IsKind(SyntaxKind.ElseDirectiveTrivia) || trivia.IsKind(SyntaxKind.EndIfDirectiveTrivia)
            || trivia.IsKind(SyntaxKind.DisabledTextTrivia);
    }

    // Whether a part of a function is compiled or not as a symbol says.
    static bool Conditional(SyntaxNode node)
    {
        foreach (SyntaxTrivia trivia in node.DescendantTrivia())
        {
            if (trivia.SpanStart <= node.SpanStart || trivia.Span.End > node.Span.End)
            {
                continue;
            }
            switch (trivia.Kind())
            {
                case SyntaxKind.IfDirectiveTrivia:
                case SyntaxKind.ElifDirectiveTrivia:
                case SyntaxKind.ElseDirectiveTrivia:
                case SyntaxKind.EndIfDirectiveTrivia:
                case SyntaxKind.DisabledTextTrivia:
                    return true;
            }
        }
        return false;
    }

    // Reads the `using` directives of a project that name something the
    // compiler does not know.
    void Usings(Project project)
    {
        if (project.UncertainUsings)
        {
            project.Starred = true;
            project.UnknownExtensions = true;
        }
        foreach (SyntaxTree tree in project.Compilation.SyntaxTrees)
        {
            SemanticModel model = models[tree];
            foreach (UsingDirectiveSyntax used in tree.GetRoot().DescendantNodes(inner => inner is CompilationUnitSyntax || inner is BaseNamespaceDeclarationSyntax).OfType<UsingDirectiveSyntax>())
            {
                if (used.Alias != null || used.Name == null)
                {
                    continue;
                }
                ISymbol named = model.GetSymbolInfo(used.Name).Symbol;
                bool everywhere = used.GlobalKeyword.IsKind(SyntaxKind.GlobalKeyword);
                bool members = used.StaticKeyword.IsKind(SyntaxKind.StaticKeyword);
                bool known = members
                    ? named is INamedTypeSymbol type && !Doubtful(type)
                    : named is INamespaceSymbol;
                if (known)
                {
                    continue;
                }
                if (everywhere)
                {
                    project.UnknownExtensions = true;
                    project.Starred = project.Starred || members;
                }
                else
                {
                    unknownExtensions.Add(tree);
                    if (members)
                    {
                        starred.Add(tree);
                    }
                }
            }
        }
    }

    // A type with everything it extends or implements, as far as it is known.
    HashSet<INamedTypeSymbol> Ancestors(INamedTypeSymbol type)
    {
        type = type.OriginalDefinition;
        if (!ancestors.TryGetValue(type, out HashSet<INamedTypeSymbol> found))
        {
            found = new HashSet<INamedTypeSymbol>(Same);
            var left = new Queue<INamedTypeSymbol>();
            left.Enqueue(type);
            while (left.Count > 0)
            {
                INamedTypeSymbol next = left.Dequeue();
                if (!found.Add(next))
                {
                    continue;
                }
                if (next.BaseType != null && next.BaseType.TypeKind != TypeKind.Error)
                {
                    left.Enqueue(next.BaseType.OriginalDefinition);
                }
                foreach (INamedTypeSymbol above in next.Interfaces)
                {
                    if (above.TypeKind != TypeKind.Error)
                    {
                        left.Enqueue(above.OriginalDefinition);
                    }
                }
            }
            ancestors[type] = found;
        }
        return found;
    }

    static bool NotKnown(INamedTypeSymbol above)
    {
        return above.TypeKind == TypeKind.Error
            || above.TypeArguments.Any(argument => argument.TypeKind == TypeKind.Error);
    }

    // Whether a type extends or implements, directly or not, a type the
    // compiler does not know, or is declared in a file that is not read.
    bool UnknownAncestor(INamedTypeSymbol type)
    {
        type = type.OriginalDefinition;
        if (!unknown.TryGetValue(type, out bool known))
        {
            known = false;
            foreach (INamedTypeSymbol ancestor in Ancestors(type))
            {
                known = known || (ancestor.BaseType != null && NotKnown(ancestor.BaseType))
                    || ancestor.Interfaces.Any(NotKnown) || distrusted.Contains(ancestor);
            }
            unknown[type] = known;
        }
        return known;
    }

    // Whether a type, or something it is made of or descends from, is not
    // known to the compiler, or is decided only when the program runs
    // (`dynamic`): what the compiler says of a call on such a value, or
    // with it, is then a guess.
    internal bool Doubtful(ITypeSymbol type)
    {
        return Doubtful(type, new HashSet<ISymbol>(Same), 0);
    }

    bool Doubtful(ITypeSymbol type, HashSet<ISymbol> seen, int depth)
    {
        if (type == null || type.TypeKind == TypeKind.Error || type.TypeKind == TypeKind.Dynamic)
        {
            return true;
        }
        if (depth > 32)
        {
            return false;
        }
        if (type is IArrayTypeSymbol array)
        {
            return Doubtful(array.ElementType, seen, depth + 1);
        }
        if (type is IPointerTypeSymbol pointer)
        {
            return Doubtful(pointer.PointedAtType, seen, depth + 1);
        }
        if (type is ITypeParameterSymbol parameter)
        {
            return seen.Add(parameter)
                && parameter.ConstraintTypes.Any(bound => Doubtful(bound, seen, depth + 1));
        }
        if (type is INamedTypeSymbol named)
        {
            return UnknownAncestor(named)
                || named.TypeArguments.Any(argument => Doubtful(argument, seen, depth + 1));
        }
        return false;
    }

    // The method as it is declared: not with the types a call gives it,
    // and for an extension method not in the form a call on a value has.
    static IMethodSymbol Definition(IMethodSymbol method)
    {
        return (method.ReducedFrom ?? method).OriginalDefinition;
    }

    // Whether a method takes something of a type that is not known: what
    // the compiler says it overrides, and whether a call fits it, is then
    // a guess.
    internal bool DoubtfulParameters(IMethodSymbol method)
    {
        return Definition(method).Parameters.Any(parameter => Doubtful(parameter.Type));
    }

    // The names of the methods a type has or inherits of which one takes
    // something of a type that is not known: which of them a call reaches
    // is then a guess.
    internal HashSet<string> Rivals(INamedTypeSymbol type)
    {
        type = type.OriginalDefinition;
        if (!rivals.TryGetValue(type, out HashSet<string> found))
        {
            found = new HashSet<string>(StringComparer.Ordinal);
            foreach (INamedTypeSymbol ancestor in Ancestors(type))
            {
                foreach (IMethodSymbol member in ancestor.GetMembers().OfType<IMethodSymbol>())
                {
                    if (member.MethodKind != MethodKind.Constructor && member.MethodKind != MethodKind.StaticConstructor
                        && DoubtfulParameters(member))
                    {
                        found.Add(Simple(member.Name));
                    }
                }
            }
            rivals[type] = found;
        }
        return found;
    }

    // Where a method is written, when it is one a line tells apart; for a
    // partial method, where its body is.
    internal Place PlaceOf(IMethodSymbol method)
    {
        method = Definition(method);
        if (method.PartialImplementationPart != null)
        {
            method = method.PartialImplementationPart;
        }
        foreach (SyntaxReference reference in method.DeclaringSyntaxReferences)
        {
            if (declared.TryGetValue((reference.SyntaxTree, reference.Span.Start), out Place place))
            {
                return place;
            }
        }
        return null;
    }

    // Whether `method` overrides `overridden`, directly or not.
    static bool Overrides(IMethodSymbol method, IMethodSymbol overridden)
    {
        int steps = 0;
        for (IMethodSymbol at = method.OverriddenMethod; at != null && steps < 64; at = at.OverriddenMethod, steps++)
        {
            if (Same.Equals(at.OriginalDefinition, overridden))
            {
                return true;
            }
        }
        return false;
    }

    // False when a type of the projects, though it descends from the
    // generic type a value is of, does so with other types in its place:
    // an `IHandler<Paid>` is never a class that is only an
    // `IHandler<Sent>`. Said only where it is plain: a type that is not
    // generic itself, and a receiver made with plain types that takes
    // them as they are (no `in`, no `out`).
    static bool Fits(INamedTypeSymbol type, INamedTypeSymbol receiver)
    {
        if (!receiver.IsGenericType || receiver.ContainingType != null)
        {
            return true;
        }
        for (INamedTypeSymbol at = type; at != null; at = at.ContainingType)
        {
            if (at.IsGenericType)
            {
                return true;
            }
        }
        if (receiver.TypeParameters.Any(parameter => parameter.Variance != VarianceKind.None)
            || receiver.TypeArguments.Any(argument => !(argument is INamedTypeSymbol plain) || plain.IsGenericType
                || plain.IsTupleType || plain.TypeKind == TypeKind.Error || plain.TypeKind == TypeKind.Dynamic))
        {
            return true;
        }
        var above = new List<INamedTypeSymbol>(type.AllInterfaces);
        int steps = 0;
        for (INamedTypeSymbol at = type; at != null && steps < 256; at = at.BaseType, steps++)
        {
            above.Add(at);
        }
        bool descends = false;
        foreach (INamedTypeSymbol found in above)
        {
            if (Same.Equals(found.OriginalDefinition, receiver.OriginalDefinition))
            {
                descends = true;
                if (Same.Equals(found, receiver))
                {
                    return true;
                }
            }
        }
        // Not found among them at all: nothing is said.
        return !descends;
    }

    // The methods with a body that may run in place of `method` when it is
    // called on a value of the type `receiver`: for each type of the
    // projects that is of that type, the method it implements or overrides
    // it with, also when it inherits it.
    internal List<Place> Overriders(IMethodSymbol method, INamedTypeSymbol receiver)
    {
        method = method.OriginalDefinition;
        var key = ((ISymbol)method, (ISymbol)receiver);
        if (overriding.TryGetValue(key, out List<Place> found))
        {
            return found;
        }
        found = new List<Place>();
        string name = Simple(method.Name);
        INamedTypeSymbol declaring = method.ContainingType.OriginalDefinition;
        foreach (INamedTypeSymbol type in classes)
        {
            if (type.TypeKind == TypeKind.Interface || !Ancestors(type).Contains(receiver.OriginalDefinition)
                || !Fits(type, receiver))
            {
                continue;
            }
            foreach (INamedTypeSymbol ancestor in Ancestors(type))
            {
                if (!classes.Contains(ancestor))
                {
                    continue;
                }
                foreach (IMethodSymbol member in ancestor.GetMembers().OfType<IMethodSymbol>())
                {
                    if (Simple(member.Name) == name && !Same.Equals(member, method) && DoubtfulParameters(member))
                    {
                        unsure.Add(key);
                    }
                }
            }
            // The method the type fills the place of `method` with: for a
            // method of an interface, the one that implements it.
            IMethodSymbol slot = method;
            if (declaring.TypeKind == TypeKind.Interface)
            {
                slot = null;
                foreach (INamedTypeSymbol implemented in type.AllInterfaces)
                {
                    if (!Same.Equals(implemented.OriginalDefinition, declaring))
                    {
                        continue;
                    }
                    foreach (IMethodSymbol member in implemented.GetMembers(method.Name).OfType<IMethodSymbol>())
                    {
                        if (slot == null && Same.Equals(member.OriginalDefinition, method))
                        {
                            slot = (type.FindImplementationForInterfaceMember(member) as IMethodSymbol)?.OriginalDefinition;
                        }
                    }
                }
                if (slot == null)
                {
                    continue;
                }
            }
            // Then the last method that overrides it, from the type up.
            IMethodSymbol runs = slot;
            int steps = 0;
            for (INamedTypeSymbol at = type; at != null && steps < 256; at = at.BaseType?.OriginalDefinition, steps++)
            {
                if (slot.ContainingType == null || Same.Equals(at, slot.ContainingType.OriginalDefinition))
                {
                    break;
                }
                IMethodSymbol last = at.GetMembers(Simple(slot.Name)).OfType<IMethodSymbol>()
                    .FirstOrDefault(member => member.IsOverride && Overrides(member, slot));
                if (last != null)
                {
                    runs = last;
                    break;
                }
            }
            if (runs == null || Same.Equals(runs.OriginalDefinition, method))
            {
                continue;
            }
            Place place = PlaceOf(runs);
            if (place != null && place.Body && !found.Contains(place))
            {
                found.Add(place);
            }
        }
        overriding[key] = found;
        return found;
    }

    // Links the calls of one file.
    sealed class Calls : CSharpSyntaxWalker
    {
        readonly Checker checker;
        readonly SyntaxTree tree;
        readonly Project project;
        readonly SemanticModel model;
        readonly Source source;
        // The functions the place being read is written in, innermost last.
        readonly Stack<Place> callers = new Stack<Place>();

        public Calls(Checker checker, SyntaxTree tree, Project project)
        {
            this.checker = checker;
            this.tree = tree;
            this.project = project;
            model = checker.models[tree];
            source = checker.sources[tree];
        }

        // An attribute is not a call of the function it is written on.
        public override void VisitAttributeList(AttributeListSyntax node)
        {
        }

        public override void VisitMethodDeclaration(MethodDeclarationSyntax node)
        {
            if (Enter(node))
            {
                base.VisitMethodDeclaration(node);
                callers.Pop();
            }
        }

        public override void VisitConstructorDeclaration(ConstructorDeclarationSyntax node)
        {
            if (Enter(node))
            {
                base.VisitConstructorDeclaration(node);
                callers.Pop();
            }
        }

        public override void VisitLocalFunctionStatement(LocalFunctionStatementSyntax node)
        {
            if (Enter(node))
            {
                base.VisitLocalFunctionStatement(node);
                callers.Pop();
            }
        }

        // False for one of two functions on a line: nothing of it is linked.
        bool Enter(SyntaxNode node)
        {
            if (checker.dropped.Contains(node)
                || !checker.declared.TryGetValue((tree, node.SpanStart), out Place place))
            {
                return false;
            }
            callers.Push(place);
            return true;
        }

        void Open(string name)
        {
            if (name != null && callers.Count > 0)
            {
                callers.Peek().Open.Add(name);
            }
        }

        void Add(SyntaxNode at, Place callee, string kind, int candidates)
        {
            checker.edges.Add(new Edge
            {
                File = source.Path,
                Line = source.Line(at.SpanStart),
                Caller = callers.Count > 0 ? callers.Peek().Line : 0,
                CalleeFile = callee.File,
                CalleeLine = callee.Line,
                Kind = kind,
                Candidates = candidates,
            });
        }

        // The last name of what is called, as the syntax reads it.
        static string LastName(ExpressionSyntax expression)
        {
            while (true)
            {
                switch (expression)
                {
                    case ParenthesizedExpressionSyntax inner:
                        expression = inner.Expression;
                        continue;
                    case CastExpressionSyntax cast:
                        expression = cast.Expression;
                        continue;
                    case AwaitExpressionSyntax awaited:
                        expression = awaited.Expression;
                        continue;
                    case PostfixUnaryExpressionSyntax postfix:
                        expression = postfix.Operand;
                        continue;
                    case SimpleNameSyntax simple:
                        return simple.Identifier.ValueText;
                    case MemberAccessExpressionSyntax access:
                        return access.Name.Identifier.ValueText;
                    case MemberBindingExpressionSyntax binding:
                        return binding.Name.Identifier.ValueText;
                    case QualifiedNameSyntax qualified:
                        return qualified.Right.Identifier.ValueText;
                    case AliasQualifiedNameSyntax alias:
                        return alias.Name.Identifier.ValueText;
                    default:
                        return null;
                }
            }
        }

        ITypeSymbol TypeOf(ExpressionSyntax expression)
        {
            return expression == null ? null : model.GetTypeInfo(expression).Type;
        }

        public override void VisitInvocationExpression(InvocationExpressionSyntax node)
        {
            ExpressionSyntax called = node.Expression;
            string name = LastName(called);
            ExpressionSyntax on = null;
            ITypeSymbol receiver = null;
            bool unsaid = false;
            bool above = false;
            bool plain = true;
            if (called is SimpleNameSyntax)
            {
                unsaid = true;
            }
            else if (called is MemberAccessExpressionSyntax access)
            {
                on = access.Expression;
                receiver = TypeOf(on);
                above = on is BaseExpressionSyntax;
            }
            else if (called is MemberBindingExpressionSyntax)
            {
                // value?.Method(): the value is written before the `?`.
                ConditionalAccessExpressionSyntax condition = null;
                for (SyntaxNode at = node.Parent; at != null && condition == null; at = at.Parent)
                {
                    if (at is ConditionalAccessExpressionSyntax found && found.WhenNotNull.Span.Contains(node.Span))
                    {
                        condition = found;
                    }
                }
                on = condition?.Expression;
                receiver = TypeOf(on);
                if (receiver is INamedTypeSymbol nullable
                    && nullable.OriginalDefinition.SpecialType == SpecialType.System_Nullable_T)
                {
                    receiver = nullable.TypeArguments[0];
                }
            }
            else
            {
                plain = false;
            }
            IMethodSymbol method = plain ? model.GetSymbolInfo(node).Symbol as IMethodSymbol : null;
            if (method == null || method.MethodKind == MethodKind.DelegateInvoke
                || method.MethodKind == MethodKind.FunctionPointerSignature)
            {
                // Not settled, or the call of a value that holds a function.
                Open(name);
            }
            else if (method.MethodKind == MethodKind.LocalFunction)
            {
                // The innermost name: no other function can be meant.
                Place place = checker.PlaceOf(method);
                if (place != null)
                {
                    Add(node, place, "static", 0);
                }
                else
                {
                    Open(name);
                }
            }
            else
            {
                Call(node, name, null, method, receiver, on, unsaid, above, node.ArgumentList.Arguments);
            }
            base.VisitInvocationExpression(node);
        }

        public override void VisitObjectCreationExpression(ObjectCreationExpressionSyntax node)
        {
            string name = LastName(node.Type);
            // The name the type goes by when the file gives it another one.
            string other = null;
            if (node.Type is IdentifierNameSyntax written && model.GetAliasInfo(written) is IAliasSymbol alias)
            {
                foreach (SyntaxReference reference in alias.DeclaringSyntaxReferences)
                {
                    if (reference.GetSyntax() is UsingDirectiveSyntax used && used.Name != null)
                    {
                        other = LastName(used.Name);
                    }
                }
            }
            IMethodSymbol method = model.GetSymbolInfo(node).Symbol as IMethodSymbol;
            if (method == null || method.ContainingType == null || method.ContainingType.TypeKind == TypeKind.Delegate)
            {
                Open(name);
                Open(other);
            }
            else
            {
                var arguments = node.ArgumentList == null ? default(SeparatedSyntaxList<ArgumentSyntax>) : node.ArgumentList.Arguments;
                Call(node, name, other ?? method.ContainingType.Name, method, null, null, false, true, arguments);
            }
            base.VisitObjectCreationExpression(node);
        }

        // new(...), where the type is the one the place asks for.
        public override void VisitImplicitObjectCreationExpression(ImplicitObjectCreationExpressionSyntax node)
        {
            IMethodSymbol method = model.GetSymbolInfo(node).Symbol as IMethodSymbol;
            if (method != null && method.ContainingType != null && method.ContainingType.TypeKind != TypeKind.Delegate)
            {
                Call(node, method.ContainingType.Name, null, method, null, null, false, true, node.ArgumentList.Arguments);
            }
            base.VisitImplicitObjectCreationExpression(node);
        }

        // : base(...) and : this(...) call a constructor.
        public override void VisitConstructorInitializer(ConstructorInitializerSyntax node)
        {
            IMethodSymbol method = model.GetSymbolInfo(node).Symbol as IMethodSymbol;
            if (method != null && method.ContainingType != null)
            {
                Call(node, method.ContainingType.Name, null, method, null, null, false, true, node.ArgumentList.Arguments);
            }
            base.VisitConstructorInitializer(node);
        }

        public override void VisitIdentifierName(IdentifierNameSyntax node)
        {
            Named(node);
            base.VisitIdentifierName(node);
        }

        public override void VisitGenericName(GenericNameSyntax node)
        {
            Named(node);
            base.VisitGenericName(node);
        }

        void Named(SimpleNameSyntax node)
        {
            SyntaxNode parent = node.Parent;
            bool part = (parent is MemberAccessExpressionSyntax access && access.Name == node)
                || parent is MemberBindingExpressionSyntax
                || (parent is QualifiedNameSyntax)
                || (parent is InvocationExpressionSyntax invocation && invocation.Expression == node);
            if (!part)
            {
                Value(node, null);
            }
        }

        public override void VisitMemberAccessExpression(MemberAccessExpressionSyntax node)
        {
            if (!(node.Parent is InvocationExpressionSyntax invocation && invocation.Expression == node))
            {
                Value(node, node.Expression);
            }
            base.VisitMemberAccessExpression(node);
        }

        // A method named and not called: Handle, orders.Save.
        void Value(ExpressionSyntax node, ExpressionSyntax on)
        {
            IMethodSymbol method = model.GetSymbolInfo(node).Symbol as IMethodSymbol;
            if (method == null || WithinNameOf(node))
            {
                return;
            }
            bool local = method.MethodKind == MethodKind.LocalFunction;
            bool extension = method.MethodKind == MethodKind.ReducedExtension;
            if (!local && !extension && method.MethodKind != MethodKind.Ordinary)
            {
                return;
            }
            IMethodSymbol definition = Definition(method);
            Place place = checker.PlaceOf(definition);
            if (place == null || checker.conditionalNames.Contains(Simple(definition.Name)))
            {
                return;
            }
            if (!local)
            {
                INamedTypeSymbol holder = definition.ContainingType;
                if (holder == null || checker.Doubtful(model.GetTypeInfo(node).ConvertedType)
                    || checker.Rivals(holder).Contains(Simple(definition.Name)))
                {
                    return;
                }
                if (on == null)
                {
                    if (InDoubtfulClass(node) || (Starred() && !OwnMember(node, holder)))
                    {
                        return;
                    }
                }
                else if (checker.Doubtful(TypeOf(on)) || DoubtfulWithin(on))
                {
                    return;
                }
                if (extension && (UnknownExtensions() || checker.extensionRivals.Contains(definition.Name)))
                {
                    return;
                }
            }
            Add(node, place, "value", 0);
        }

        // nameof(Handle) names a method and neither calls nor passes it.
        bool WithinNameOf(SyntaxNode node)
        {
            for (SyntaxNode at = node.Parent; at != null && !(at is StatementSyntax) && !(at is MemberDeclarationSyntax); at = at.Parent)
            {
                if (at is InvocationExpressionSyntax invocation && invocation.Expression is IdentifierNameSyntax called
                    && called.Identifier.ValueText == "nameof" && model.GetSymbolInfo(invocation).Symbol == null)
                {
                    return true;
                }
            }
            return false;
        }

        bool Starred()
        {
            return project.Starred || checker.starred.Contains(tree);
        }

        bool UnknownExtensions()
        {
            return project.UnknownExtensions || checker.unknownExtensions.Contains(tree);
        }

        // The types the place being read is written in, innermost first.
        IEnumerable<INamedTypeSymbol> Around(SyntaxNode node)
        {
            for (SyntaxNode at = node.Parent; at != null; at = at.Parent)
            {
                if (at is BaseTypeDeclarationSyntax)
                {
                    yield return model.GetDeclaredSymbol(at) as INamedTypeSymbol;
                }
            }
        }

        // Whether a type the place being read is written in descends from
        // a type that is not known: a name used there without saying on
        // what may be one it inherits.
        bool InDoubtfulClass(SyntaxNode node)
        {
            return Around(node).Any(type => type == null || checker.Doubtful(type));
        }

        // Whether something written in an expression is of a type that is
        // not known. The type the compiler gives the whole of it may then
        // be a guess that does not show: the method a lambda fits, what a
        // call inside it gives back.
        bool DoubtfulWithin(ExpressionSyntax expression)
        {
            foreach (SyntaxNode node in expression.DescendantNodesAndSelf())
            {
                if (node is ExpressionSyntax part)
                {
                    ITypeSymbol type = model.GetTypeInfo(part).Type;
                    if (type != null && checker.Doubtful(type))
                    {
                        return true;
                    }
                }
            }
            return false;
        }

        // Whether a type the place being read is written in has, or
        // inherits, what `declaring` declares: a name used without saying
        // on what is then one of its own, which no `using` hides.
        bool OwnMember(SyntaxNode node, INamedTypeSymbol declaring)
        {
            return Around(node).Any(type => type != null && checker.Ancestors(type).Contains(declaring.OriginalDefinition));
        }

        // Whether a method of the name called, of one of the types the
        // place being read is written in, takes something of a type that
        // is not known.
        bool RivalAround(SyntaxNode node, string name)
        {
            return Around(node).Any(type => type != null && checker.Rivals(type).Contains(name));
        }

        // The type the place being read is written in that has the method
        // called without saying on what.
        INamedTypeSymbol ImplicitReceiver(SyntaxNode node, INamedTypeSymbol declaring)
        {
            foreach (INamedTypeSymbol type in Around(node))
            {
                if (type != null && checker.Ancestors(type).Contains(declaring.OriginalDefinition))
                {
                    return type;
                }
            }
            return declaring;
        }

        // Links one call. `receiver` is the type of what the method is
        // called on and `on` where that is written, both null when the
        // call does not say (`unsaid`) and for a constructor; `above` when
        // no other method can run in place of the one the compiler names.
        // What the compiler does not settle leaves the name open, and
        // `other`, a second name the syntax may know the same call by: the
        // links read from the syntax for them stay.
        void Call(SyntaxNode node, string name, string other, IMethodSymbol bound, ITypeSymbol receiver,
            ExpressionSyntax on, bool unsaid, bool above, SeparatedSyntaxList<ArgumentSyntax> arguments)
        {
            IMethodSymbol method = Definition(bound);
            INamedTypeSymbol declaring = method.ContainingType;
            if (declaring == null)
            {
                Open(name);
                Open(other);
                return;
            }
            bool constructor = method.MethodKind == MethodKind.Constructor;
            // An extension method, or a member of an extension block: a
            // method called on a value whose type does not have it.
            bool extension = bound.MethodKind == MethodKind.ReducedExtension
                || (on != null && !constructor && receiver is INamedTypeSymbol holder
                    && !checker.Ancestors(holder).Contains(declaring.OriginalDefinition));
            // The name the methods that could be meant go by.
            string simple = Simple(method.Name);
            bool doubt;
            if (constructor)
            {
                doubt = checker.Doubtful(declaring)
                    || declaring.InstanceConstructors.Any(rival => checker.DoubtfulParameters(rival));
            }
            else if (unsaid)
            {
                doubt = InDoubtfulClass(node) || (Starred() && !OwnMember(node, declaring))
                    || RivalAround(node, simple) || checker.Rivals(declaring).Contains(simple);
            }
            else
            {
                doubt = checker.Doubtful(receiver) || (on != null && DoubtfulWithin(on));
                INamedTypeSymbol type = receiver as INamedTypeSymbol;
                doubt = doubt || checker.Rivals(type ?? declaring).Contains(simple)
                    || checker.Rivals(declaring).Contains(simple);
            }
            // An extension method: one of a namespace that is not known
            // may be the one meant.
            if (extension)
            {
                doubt = doubt || UnknownExtensions() || checker.extensionRivals.Contains(method.Name);
            }
            doubt = doubt || checker.DoubtfulParameters(method)
                || checker.conditionalNames.Contains(simple) || (other != null && checker.conditionalNames.Contains(other));
            foreach (ArgumentSyntax argument in arguments)
            {
                if (doubt)
                {
                    break;
                }
                TypeInfo given = model.GetTypeInfo(argument.Expression);
                doubt = checker.Doubtful(given.Type ?? given.ConvertedType) || DoubtfulWithin(argument.Expression);
            }
            if (doubt)
            {
                Open(name);
                Open(other);
                return;
            }
            Place place = checker.PlaceOf(method);
            if (place != null)
            {
                Add(node, place, "static", 0);
            }
            else if (checker.classes.Contains(declaring.OriginalDefinition))
            {
                // Of the projects, and not written where a line tells it
                // apart: a constructor nobody wrote, what a record is
                // given, a file that is not read.
                Open(name);
                Open(other);
                return;
            }
            if (constructor || above || extension || method.IsStatic || method.MethodKind != MethodKind.Ordinary
                || method.IsSealed || declaring.IsSealed || declaring.TypeKind == TypeKind.Struct
                || !(method.IsVirtual || method.IsAbstract || method.IsOverride || declaring.TypeKind == TypeKind.Interface))
            {
                return;
            }
            INamedTypeSymbol target = unsaid
                ? ImplicitReceiver(node, declaring)
                : receiver as INamedTypeSymbol ?? (receiver is ITypeParameterSymbol ? declaring : null);
            if (target == null)
            {
                return;
            }
            List<Place> overriders = checker.Overriders(method, target);
            if (checker.incomplete.Contains(simple)
                || checker.unsure.Contains(((ISymbol)method.OriginalDefinition, (ISymbol)target)))
            {
                Open(name);
            }
            foreach (Place overrider in overriders)
            {
                Add(node, overrider, "dispatch", overriders.Count);
            }
        }
    }
}
