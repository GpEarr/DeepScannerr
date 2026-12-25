using System;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using DeepScannerr;

if (args is ["--rules"])
{
    foreach (var text in Language.All.Select(Rules.Text))
        Console.WriteLine(text);
    return 0;
}

var all = args.Contains("--all");
if (args.Where(arg => arg != "--all").ToArray() is not [var folder] || folder.StartsWith('-') || !Directory.Exists(folder))
{
    Console.Error.WriteLine("""
        Lists the lines of a project that call something external.

        deepscannerr <folder>         the calls found
        deepscannerr <folder> --all   also the possible ones: generic names in files that never mention the library
        deepscannerr --rules          the rules it uses
        """);
    return 2;
}

var report = Scanner.Scan(folder);
var shown = report.Calls.Where(call => all || call.Certain).ToList();
foreach (var call in shown)
    Console.WriteLine(Printable($"{call.File}:{call.Line}: [{call.Libraries}]{(call.Certain ? "" : " possible")} {Short(call.Code)}"));

Console.Error.WriteLine($"{shown.Count} calls in {report.Files} files.");
if (shown.Count < report.Calls.Count)
    Console.Error.WriteLine($"{report.Calls.Count - shown.Count} possible calls not shown: add --all to see them.");
if (report.UnknownPackages.Count > 0)
    Console.Error.WriteLine(Printable($"{report.UnknownPackages.Count} packages without rules, whose calls are not reported"
        + (all ? $": {string.Join(", ", report.UnknownPackages)}" : ": add --all to see their names.")));
return 0;

static string Short(string code) => code.Length > 200 ? code[..200] + "..." : code;

// The scanned code is not trusted: no control characters reach the terminal.
static string Printable(string text) => Regex.Replace(text, @"\p{C}", " ");
