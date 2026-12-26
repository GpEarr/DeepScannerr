// Run with: dotnet run --project tests
// Each folder of cases/ is a small project. The comment at the end of a line says what must be reported there:
//   // call: Dapper       a certain call         (# call: in the languages that write comments so, *> in COBOL)
//   // possible: Dapper   a call shown only with --all
// A line without the comment must not be reported.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;
using DeepScannerr;

var failures = 0;
void Check(bool ok, string what)
{
    if (ok) return;
    failures++;
    Console.WriteLine($"FAILED  {what}");
}

var folders = Directory.GetDirectories(Path.Combine(Here(), "cases"));
foreach (var folder in folders)
{
    var expected = Directory.GetFiles(folder).SelectMany(file => File.ReadLines(file)
        .Select((line, index) => (Line: index + 1, Mark: Regex.Match(line, @"(?://|#|\*>|rem) (call|possible): (.+)$")))
        .Where(line => line.Mark.Success)
        .Select(line => $"{Path.GetFileName(file)}:{line.Line} {line.Mark.Groups[1]}: {line.Mark.Groups[2]}")).ToHashSet();
    var found = Scanner.Scan(folder).Calls
        .Select(call => $"{call.File}:{call.Line} {(call.Certain ? "call" : "possible")}: {call.Libraries}").ToHashSet();
    foreach (var line in expected.Except(found)) Check(false, $"{Path.GetFileName(folder)}: missing  {line}");
    foreach (var line in found.Except(expected)) Check(false, $"{Path.GetFileName(folder)}: extra    {line}");
}

Check(string.Join(",", Scanner.Scan(Path.Combine(Here(), "cases", "context")).UnknownPackages) == "AWSSDK.S3", "packages without rules are named");

// Every name of every rule is found in a file that mentions its library.
var names = 0;
foreach (var (language, libraries) in Rules.All)
{
    Check(libraries.Select(library => library.Name).Distinct().Count() == libraries.Count, $"{language.Name}: a library appears twice");
    var script = language.Mention == null;
    var folder = Directory.CreateTempSubdirectory("deepscannerr-");
    foreach (var (library, number) in libraries.Select((library, number) => (library, number)))
    {
        var word = library.Words.FirstOrDefault(word => !word.StartsWith('*'))?.Replace("*", "X");
        var mention = language.Name switch
        {
            "java" => $"import {word}.X;",
            "go" => $"import \"{word}\"",
            "python" => $"import {word}",
            "javascript" => $"import x from \"{word}\";",
            _ => $"use {word};",
        };
        var uses = Names(library).Select(name =>
            language.Name == "cobol" ? name.Contains(' ') ? $"EXEC {name} X END-EXEC" : $"CALL '{name}' USING X"
            : script && name is ("&" or "$") ? $"{name} $tool file"
            : script ? $"{name} x\n$x.{name}(y)"
            : name.Contains('.') ? $"{name}(y);" : $"x.{name}(y);").ToList();
        var file = $"{number}{language.Extensions.Split(' ')[0]}";
        names += uses.Count;
        File.WriteAllLines(Path.Combine(folder.FullName, file), [word == null ? "" : mention, .. uses.Select(use => use.Replace("\n", "; "))]);
        Check(!library.Typical.Overlaps(library.Generic), $"{library.Name}: a name is both typical and generic");
        Check(uses.Count > 0, $"{library.Name}: no names");
    }
    var found = Scanner.Scan(folder.FullName).Calls.Where(call => call.Certain).ToLookup(call => call.File);
    foreach (var (library, number) in libraries.Select((library, number) => (library, number)))
    {
        var lines = found[$"{number}{language.Extensions.Split(' ')[0]}"]
            .Where(call => library.Seen == null || call.Libraries.Split(", ").Contains(library.Name)).Select(call => call.Line).ToHashSet();
        foreach (var (name, index) in Names(library).Select((name, index) => (name, index)))
            Check(lines.Contains(index + 2), $"{language.Name}, {library.Name}: {name}");
    }
    folder.Delete(recursive: true);
}

// Offline: the program is not even linked to the parts of .NET that open connections, start processes or load native code.
var references = typeof(Scanner).Assembly.GetReferencedAssemblies().Select(reference => reference.Name!).ToList();
foreach (var reference in references)
    Check(!Regex.IsMatch(reference, @"^System\.(Net|Diagnostics\.Process|IO\.Pipes|Runtime\.InteropServices|Data)|^Microsoft"), $"the program must not use {reference}");

Console.WriteLine($"{folders.Length} case folders, {names} names in {Rules.All.Values.Sum(libraries => libraries.Count)} libraries of {Rules.All.Count} languages, program linked to: {string.Join(", ", references)}");
Console.WriteLine(failures == 0 ? "All tests passed." : $"{failures} tests failed.");
return failures == 0 ? 0 : 1;

static IEnumerable<string> Names(Library library) =>
    library.Typical.Concat(library.Generic).Concat(library.Families.Concat(library.Endings).Select(name => name.Replace("*", "X")));

static string Here([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;
