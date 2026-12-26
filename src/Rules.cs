using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <summary>What the rules say about a library.</summary>
/// <param name="Words">The words that mention it, as they are in the rules.</param>
/// <param name="Seen">Finds the mention that shows a file uses the library. Null when it needs none: programs, functions of the language.</param>
/// <param name="Typical">Names only this library has: certain in every file of a project that uses it.</param>
/// <param name="Generic">Names others have too: certain only in a file that mentions the library or, in a script, where a command starts.</param>
/// <param name="Complete">Its names are all the functions that communicate: other calls on its objects are not reported.</param>
/// <param name="Families">Generic names with a *, as they are in the rules: List* is every name that starts with List.</param>
/// <param name="Endings">Typical names that start with a *: *Client is every name that ends with Client.</param>
public sealed record Library(string Name, string[] Words, Regex? Seen, HashSet<string> Typical, HashSet<string> Generic, string[] Families, string[] Endings, bool Complete)
{
    /// <summary>In a script a * is anything. Elsewhere it starts a new word: Get* is GetObject and not Getenv.</summary>
    readonly Regex family = new($"^(?:{string.Join('|', Families.Select(name =>
        Regex.Escape(name).Replace(@"\*", Seen == null ? @"[\w-]*" : @"(?:(?<![a-z])|(?![a-z]))\w*")))})$", Seen == null ? RegexOptions.IgnoreCase : RegexOptions.None);

    readonly string[] lastParts = [.. Words.Select(word => Regex.Match(word, @"\w+$").Value)];

    /// <summary>Looking first for the last part of the words is much faster than the whole expression alone.</summary>
    public bool IsMentionedIn(string code) =>
        Seen == null || lastParts.Any(part => code.Contains(part, StringComparison.Ordinal)) && Seen.IsMatch(code);

    /// <summary>Whether a package is this library or a part of it.</summary>
    public bool Covers(string package) =>
        Words.Append(Name).Any(word => Regex.IsMatch(package.Replace('_', '-'), "^" + Regex.Escape(word.Replace('_', '-')).Replace(@"\*", @"[\w-]*") + "(?![\\w-])", RegexOptions.IgnoreCase));

    public bool IsTypical(string name) =>
        Typical.Contains(name) || Endings.Any(ending => name.EndsWith(ending[1..], StringComparison.Ordinal));

    /// <summary>The families are too wide for the files that do not mention the library.</summary>
    public bool Has(string name, bool mentioned) =>
        IsTypical(name) || Generic.Contains(name) || mentioned && Families.Length > 0 && family.IsMatch(name);

    // A library is only equal to itself: comparing all its names would be slow.
    public bool Equals(Library? other) => ReferenceEquals(this, other);
    public override int GetHashCode() => Name.GetHashCode();
}

public static class Rules
{
    /// <summary>The rules are inside the program: nothing in the scanned folder can change them.</summary>
    public static readonly IReadOnlyDictionary<Language, IReadOnlyList<Library>> All =
        Language.All.ToDictionary(language => language, language => Parse(language, Text(language)));

    public static string Text(Language language)
    {
        using var reader = new StreamReader(typeof(Rules).Assembly.GetManifestResourceStream(language.Name + ".rules")!);
        return reader.ReadToEnd();
    }

    /// <summary>A "library" line starts a library; "seen", "names", "generic" and "complete" lines add to it; # starts a comment.</summary>
    static IReadOnlyList<Library> Parse(Language language, string text) =>
        [.. text.Split("\nlibrary ").Skip(1).Select(block =>
        {
            var lines = block.Split('\n');
            // The names of scripts can have more than one word and any case.
            var script = language.Mention == null;
            IEnumerable<string> Words(string key) => lines.Where(line => line.StartsWith(key + " "))
                .SelectMany(line => line[key.Length..].Split(script ? ',' : ' ', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries));
            HashSet<string> Names(string key) => Words(key).SelectMany(Expand).ToHashSet(script ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal);
            var generic = Names("generic");
            string[] families = [.. generic.Where(name => name.Contains('*'))];
            generic.ExceptWith(families);
            var typical = Names("names");
            string[] endings = [.. typical.Where(name => name.StartsWith('*'))];
            typical.ExceptWith(endings);
            var seen = string.Join('|', Words("seen").Select(word => Pattern(language, word)));
            return new Library(lines[0].Split('#')[0].Trim(), [.. Words("seen")], seen == "" ? null : new(language.Mention!.Replace("{0}", seen), RegexOptions.Compiled | RegexOptions.Multiline),
                typical, generic, families, endings, lines.Contains("complete"));
        })];

    /// <summary>In "seen", *HttpClient stands for every word that ends with HttpClient.</summary>
    static string Pattern(Language language, string word)
    {
        var pattern = Regex.Escape(word).Replace(@"\*", @"\w*");
        var dot = Math.Max(pattern.LastIndexOf(@"\."), pattern.LastIndexOf("::"));
        return language.LastDot == null || dot < 0 ? pattern : pattern[..dot] + language.LastDot + pattern[(dot + 2)..];
    }

    /// <summary>Send[Async] stands for Send and SendAsync.</summary>
    static string[] Expand(string name) =>
        name.EndsWith("[Async]") ? [name[..^7], name[..^7] + "Async"] : [name];
}
