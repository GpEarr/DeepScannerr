using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <param name="Certain">False for a generic name (Read, send...) where nothing shows that it is the library's.</param>
public sealed record Call(string File, int Line, string Libraries, bool Certain, string Code);

public sealed record Report(int Files, IReadOnlyList<Call> Calls, IReadOnlyList<string> UnknownPackages);

public static class Scanner
{
    static readonly string[] SkippedFolders = ["obj", "node_modules", "vendor", ".git"];

    /// <summary>A script without an extension says its language in the first line: #!/usr/bin/env bash.</summary>
    static readonly Regex FirstLine = new(@"^#!.*\b(bash|zsh|ksh|dash|sh|python|node|pwsh)", RegexOptions.Compiled);

    public static Report Scan(string folder)
    {
        // An unreadable file stops the scan: a silent gap would look like "no calls here". Links are not followed.
        var options = new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = false, AttributesToSkip = FileAttributes.ReparsePoint };
        var names = Directory.EnumerateFiles(folder, "*", options)
            .Select(file => Path.GetRelativePath(folder, file).Replace('\\', '/'))
            .Where(file => !file.Split('/').Intersect(SkippedFolders).Any())
            .Order(StringComparer.Ordinal).ToList();
        var files = names.AsParallel().AsOrdered()
            .Select(file => (Name: file, Language: LanguageOf(Path.Combine(folder, file))))
            .Where(file => file.Language != null)
            .Select(file => Read(file.Name, file.Language!, File.ReadAllText(Path.Combine(folder, file.Name))))
            .ToList();

        var used = files.SelectMany(file => file.Seen).ToHashSet();
        return new(files.Count,
            [.. files.SelectMany(file => file.Hits.Select(hit => Judge(file, hit, used)).OfType<Call>())],
            [.. names.SelectMany(file => Packages.WithoutRules(folder, file)).Distinct().Order(StringComparer.Ordinal)]);
    }

    static Language? LanguageOf(string file)
    {
        var extension = Path.GetExtension(file).ToLowerInvariant();
        if (extension == "")
            extension = FirstLine.Match(File.ReadLines(file).FirstOrDefault() ?? "").Groups[1].Value switch { "" => "", "python" => ".py", "node" => ".js", "pwsh" => ".ps1", _ => ".sh" };
        return Language.All.FirstOrDefault(language => language.Extensions.Split(' ').Contains(extension));
    }

    /// <param name="Names">The forms of the name to look for: SendAsync, client.SendAsync, git, git clone.</param>
    sealed record Hit(int Line, string[] Names, bool Start, string Code);

    sealed record SourceFile(string Name, Language Language, HashSet<Library> Seen, List<Hit> Hits);

    static SourceFile Read(string name, Language language, string text)
    {
        var rules = Rules.All[language];
        var code = language.Text.Replace(text, found =>
            found.Groups["comment"].Success ? Regex.Replace(found.Value, @"[^\r\n]", " ") : found.Value);
        var seen = rules.Where(library => library.IsMentionedIn(code)).ToHashSet();
        var hits = new List<Hit>();
        foreach (Match found in language.Use.Matches(code))
        {
            if (found.Groups["before"] is { Success: true } before && !found.Groups["created"].Success && language.Declaration!.IsMatch(before.Value))
                continue;
            var at = found.Groups["name"];
            string[] names = [at.Value, found.Groups["on"].Value + "." + at.Value, .. found.Groups["next"].Captures.Select(next => at.Value + " " + next.Value)];
            if (!rules.Any(library => names.Any(name => library.Has(name, seen.Contains(library)))))
                continue;
            var start = text.LastIndexOf('\n', at.Index) + 1;
            var end = text.IndexOf('\n', at.Index);
            hits.Add(new(text.AsSpan(0, at.Index).Count('\n') + 1, names, found.Groups["start"].Success, text[start..(end < 0 ? text.Length : end)].Trim()));
        }
        return new(name, language, seen, hits);
    }

    /// <summary>The whole decision: which libraries of the project have this name, and whether that is enough.</summary>
    static Call? Judge(SourceFile file, Hit hit, HashSet<Library> used)
    {
        var candidates = Rules.All[file.Language].Where(library => used.Contains(library) && hit.Names.Any(name => library.Has(name, file.Seen.Contains(library)))).ToList();
        if (candidates.Count == 0)
            return null;
        var typical = candidates.Where(library => hit.Names.Any(library.Typical.Contains)).ToList();
        var shown = candidates.Where(library => library.Seen == null ? hit.Start || typical.Contains(library) : file.Seen.Contains(library)).ToList();
        var best = shown.Count > 0 ? shown : typical.Count > 0 ? typical : candidates;
        // A library the project mentions explains the call better than a name that is enough on its own.
        if (best.Any(library => library.Seen != null))
            best = [.. best.Where(library => library.Seen != null)];
        return new(file.Name, hit.Line, string.Join(", ", best.Select(library => library.Name)), shown.Count + typical.Count > 0, hit.Code);
    }
}
