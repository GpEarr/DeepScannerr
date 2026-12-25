using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <param name="Certain">False for a generic name (Read, Send...) in a file that never mentions the library.</param>
public sealed record Call(string File, int Line, string Name, string Libraries, bool Certain, string Code);

public sealed record Report(int Files, IReadOnlyList<Call> Calls, IReadOnlyList<string> UnknownPackages);

public static class Scanner
{
    static readonly string[] Extensions = [".cs", ".razor", ".cshtml", ".csproj", ".props"];
    static readonly string[] SkippedFolders = ["bin", "obj", "node_modules", ".git"];

    /// <summary>Strings are matched too, so that the // of "http://..." is not taken for a comment.</summary>
    static readonly Regex CommentOrString = new("""
        (?<comment> //[^\r\n]* | /\*.*?(?:\*/|\z) )
        | (?<quotes>"{3,}).*?(?:\k<quotes>|\z)
        | (?:@\$?|\$@)"(?:[^"]|"")*
        | "(?:\\.|[^"\\\r\n])*"
        | '(?:\\[^\r\n]{1,9}?|[^'\\\r\n])'
        """, RegexOptions.Compiled | RegexOptions.Singleline | RegexOptions.IgnorePatternWhitespace);

    /// <summary>Name( or Name&lt;T&gt;( or new Name{, with the word before it.</summary>
    static readonly Regex Use = new("""
        (?: (?<before> (?<!\w)\w+\?? | (?<=[\w>\])?])>\?? | \]\?? ) \s+ (?:\w+(?:\.|::))* )?
        (?<!\w)(?<name>[A-Z]\w*) \s* (?:<[^;(){}]{0,80}>)? \s* (?<open>[({])
        """, RegexOptions.Compiled | RegexOptions.IgnorePatternWhitespace);

    /// <summary>HttpClient client = new(</summary>
    static readonly Regex ShortNew = new(@"\b(?<name>[A-Z]\w*)\??\s+\w+\s*=\s*new\s*\(", RegexOptions.Compiled);

    static readonly Regex Package = new(@"<PackageReference\s[^>]*?Include=""([^""]+)""", RegexOptions.Compiled);

    /// <summary>Words that can come before a call. After any other word, Name( is a declaration: "Task Send(".</summary>
    static readonly HashSet<string> BeforeCall = [.. """
        and as await by case checked descending do else equals from goto in into is let not on or orderby out
        params ref return select switch throw unchecked when where yield
        """.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries)];

    public static Report Scan(string folder)
    {
        // An unreadable file stops the scan: a silent gap would look like "no calls here". Links are not followed.
        var options = new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = false, AttributesToSkip = FileAttributes.ReparsePoint };
        var files = Directory.EnumerateFiles(folder, "*", options)
            .Where(file => Extensions.Contains(Path.GetExtension(file).ToLowerInvariant()))
            .Select(file => Path.GetRelativePath(folder, file).Replace('\\', '/'))
            .Where(file => !file.Split('/').Intersect(SkippedFolders).Any())
            .Order(StringComparer.Ordinal)
            .AsParallel().AsOrdered()
            .Select(file => Read(file, File.ReadAllText(Path.Combine(folder, file))))
            .ToList();

        var used = files.SelectMany(file => file.Seen).ToHashSet();
        return new(files.Count,
            [.. files.SelectMany(file => file.Hits.Select(hit => Judge(file, hit, used)).OfType<Call>())],
            [.. files.SelectMany(file => file.Packages).Distinct().Where(id => !Rules.All.Any(library => library.Seen.IsMatch(id))).Order(StringComparer.Ordinal)]);
    }

    sealed record Hit(int Line, string Name, bool IsNew, string Code);

    sealed record SourceFile(string Name, HashSet<Library> Seen, List<Hit> Hits, List<string> Packages);

    static SourceFile Read(string name, string text)
    {
        var code = CommentOrString.Replace(text, found =>
            found.Groups["comment"].Success ? Regex.Replace(found.Value, @"[^\r\n]", " ") : found.Value);
        var hits = new List<Hit>();
        void Add(Match found, bool isNew)
        {
            var at = found.Groups["name"];
            if (!Rules.All.Any(library => library.Has(at.Value, isNew)))
                return;
            var start = text.LastIndexOf('\n', at.Index) + 1;
            var end = text.IndexOf('\n', at.Index);
            hits.Add(new(text.AsSpan(0, at.Index).Count('\n') + 1, at.Value, isNew, text[start..(end < 0 ? text.Length : end)].Trim()));
        }

        foreach (Match found in Use.Matches(code))
        {
            var before = found.Groups["before"].Value;
            if (before == "new")
                Add(found, isNew: true);
            else if (found.Groups["open"].Value == "(" && (before == "" || BeforeCall.Contains(before)))
                Add(found, isNew: false);
        }
        foreach (Match found in ShortNew.Matches(code))
            Add(found, isNew: true);

        return new(name, [.. Rules.All.Where(library => library.Seen.IsMatch(code))],
            [.. hits.OrderBy(hit => hit.Line)], [.. Package.Matches(code).Select(found => found.Groups[1].Value)]);
    }

    /// <summary>The whole decision: which libraries of the project have this name, and whether that is enough.</summary>
    static Call? Judge(SourceFile file, Hit hit, HashSet<Library> used)
    {
        var candidates = Rules.All.Where(library => used.Contains(library) && library.Has(hit.Name, hit.IsNew)).ToList();
        if (candidates.Count == 0)
            return null;
        var mentioned = candidates.Where(file.Seen.Contains).ToList();
        var typical = candidates.Where(library => hit.IsNew || library.Names.Contains(hit.Name)).ToList();
        var best = mentioned.Count > 0 ? mentioned : typical.Count > 0 ? typical : candidates;
        return new(file.Name, hit.Line, hit.Name, string.Join(", ", best.Select(library => library.Name)),
            mentioned.Count + typical.Count > 0, hit.Code);
    }
}
