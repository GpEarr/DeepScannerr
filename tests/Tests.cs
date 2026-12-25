// Run with: dotnet run --project tests
// Each folder of cases/ is a small project. The comment at the end of a line says what must be reported there:
//   // call: Dapper       a certain call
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
        .Select((line, index) => (Line: index + 1, Mark: Regex.Match(line, @"// (call|possible): (.+)$")))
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
foreach (var library in Rules.All)
{
    var folder = Directory.CreateTempSubdirectory("deepscannerr-");
    var uses = library.New.Select(type => $"x = new {type}();").Concat(library.Names.Concat(library.Generic).Select(name => $"x.{name}(y);")).ToList();
    var mention = Regex.Match(library.Seen.ToString(), @"\(\?:(?:\\w\*)?([^|)]+)").Groups[1].Value.Replace(@"\.", ".");
    File.WriteAllLines(Path.Combine(folder.FullName, "All.cs"), [$"using {mention};", .. uses]);
    var lines = Scanner.Scan(folder.FullName).Calls.Where(call => call.Certain && call.Libraries.Split(", ").Contains(library.Name)).Select(call => call.Line).ToHashSet();
    for (var i = 0; i < uses.Count; i++) Check(lines.Contains(i + 2), $"{library.Name}: {uses[i]}");
    Check(!library.Names.Overlaps(library.Generic), $"{library.Name}: a name is both typical and generic");
    names += uses.Count;
    folder.Delete(recursive: true);
}

// Offline: the program is not even linked to the parts of .NET that open connections, start processes or load native code.
var references = typeof(Scanner).Assembly.GetReferencedAssemblies().Select(reference => reference.Name!).ToList();
foreach (var reference in references)
    Check(!Regex.IsMatch(reference, @"^System\.(Net|Diagnostics\.Process|IO\.Pipes|Runtime\.InteropServices|Data)|^Microsoft"), $"the program must not use {reference}");

Console.WriteLine($"{folders.Length} case folders, {names} names in {Rules.All.Count} libraries, program linked to: {string.Join(", ", references)}");
Console.WriteLine(failures == 0 ? "All tests passed." : $"{failures} tests failed.");
return failures == 0 ? 0 : 1;

static string Here([CallerFilePath] string path = "") => Path.GetDirectoryName(path)!;
