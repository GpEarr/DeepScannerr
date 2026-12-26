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

    /// <summary>Words for the object itself: they are in every file and link nothing.</summary>
    static readonly string[] Itself = ["this", "self", "super", "base", "cls", "Self"];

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

        var used = files.SelectMany(file => file.Seen.Select(library => (library, file.Words))).GroupBy(use => use.library, use => use.Words)
            .ToDictionary(uses => uses.Key, uses => uses.SelectMany(words => words).ToHashSet());
        return new(files.Count,
            [.. files.AsParallel().AsOrdered().SelectMany(file => file.Hits.Select(hit => Judge(file, hit, used)).OfType<Call>())],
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
    /// <param name="Objects">What it is called on: _db and Users in _db.Users.Find(. Without an object, the name itself.</param>
    /// <param name="Imported">The library that one of the objects comes from, as far as this file shows.</param>
    sealed record Hit(int Line, string[] Names, string[] Objects, Library? Imported, bool Start, string Code);

    /// <param name="Words">All the words of a file that mentions a library.</param>
    sealed record SourceFile(string Name, Language Language, HashSet<Library> Seen, HashSet<string> Words, List<Hit> Hits);

    static SourceFile Read(string name, Language language, string text)
    {
        var rules = Rules.All[language];
        var code = language.Text.Replace(text, found =>
            found.Groups["comment"].Success ? Regex.Replace(found.Value, @"[^\r\n]", " ") : found.Value);
        var seen = rules.Where(library => library.IsMentionedIn(code)).ToHashSet();
        var words = seen.Any(library => library.Seen != null) ? Regex.Matches(code, @"[A-Za-z_]\w*").Select(word => word.Value).Except(Itself).ToHashSet() : [];
        var imported = Imports.In(language, code, seen);
        var hits = new List<Hit>();
        foreach (Match found in language.Use.Matches(code))
        {
            if (found.Groups["before"] is { Success: true } before && !found.Groups["created"].Success && language.Declaration!.IsMatch(before.Value))
                continue;
            var at = found.Groups["name"];
            if (found.Groups["passed"].Success && !(Regex.IsMatch(code[Math.Max(0, found.Index - 80)..found.Index], @"[(,=]\s*$") && (Imports.Communicates(at.Value) || rules.Any(library => library.Seen != null && library.IsTypical(at.Value)))))
                continue;
            string[] names = [at.Value, found.Groups["on"].Value + "." + at.Value, .. found.Groups["next"].Captures.Select(next => at.Value + " " + next.Value)];
            string[] objects = found.Groups["on"].Success ? [.. found.Groups["on"].Captures.Select(on => on.Value)] : [at.Value];
            var library = objects.Select(name => imported.GetValueOrDefault(name)).FirstOrDefault(library => library != null);
            if (library == null && !rules.Any(library => names.Any(name => library.Has(name, seen.Contains(library)))))
                continue;
            var start = text.LastIndexOf('\n', at.Index) + 1;
            var end = text.IndexOf('\n', at.Index);
            hits.Add(new(text.AsSpan(0, at.Index).Count('\n') + 1, names, objects, library, found.Groups["start"].Success, Short(text.AsSpan()[start..(end < 0 ? text.Length : end)].Trim())));
        }
        return new(name, language, seen, words, hits);
    }

    /// <summary>In a minified file the line is the whole file: keeping it for every call would fill the memory.</summary>
    static string Short(ReadOnlySpan<char> code) => code.Length > 200 ? $"{code[..200]}..." : code.ToString();

    /// <summary>The whole decision: which libraries of the project have this name, and whether that is enough.</summary>
    static Call? Judge(SourceFile file, Hit hit, Dictionary<Library, HashSet<string>> used)
    {
        var candidates = Rules.All[file.Language].Where(library => used.ContainsKey(library) && hit.Names.Any(name => library.Has(name, file.Seen.Contains(library)))).ToList();
        if (candidates.Count == 0)
            return hit.Imported == null ? null : new(file.Name, hit.Line, hit.Imported.Name, Imports.Communicates(hit.Names[0]), hit.Code);
        var typical = candidates.Where(library => hit.Names.Any(library.IsTypical)).ToList();
        var shown = candidates.Where(library => library.Seen == null ? hit.Start || typical.Contains(library) : file.Seen.Contains(library) || hit.Objects.Any(used[library].Contains)).ToList();
        var best = shown.Count > 0 ? shown : typical.Count > 0 ? typical : candidates;
        // The best explanation is a library this file mentions, then one of the project, then a name that is enough on its own.
        best = best.GroupBy(library => library.Seen == null ? 2 : file.Seen.Contains(library) ? 0 : 1).MinBy(rank => rank.Key)!.ToList();
        return new(file.Name, hit.Line, string.Join(", ", best.Select(library => library.Name)), shown.Count + typical.Count > 0 || file.Language.Mention != null && Imports.SaysSo(hit.Names[0]), hit.Code);
    }
}
