using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <summary>What one file of rules/ says about a library.</summary>
/// <param name="Seen">Finds the namespaces and types that show a file uses the library.</param>
/// <param name="New">Types whose construction is reported.</param>
/// <param name="Names">Methods with a name typical of the library: reported in every file of a project that uses it.</param>
/// <param name="Generic">Methods with a name others use too: certain only in a file that mentions the library.</param>
public sealed record Library(string Name, Regex Seen, HashSet<string> New, HashSet<string> Names, HashSet<string> Generic)
{
    public bool Has(string name, bool isNew) => isNew ? New.Contains(name) : Names.Contains(name) || Generic.Contains(name);
}

public static class Rules
{
    /// <summary>The rules are inside the program: nothing in the scanned folder can change them.</summary>
    public static readonly IReadOnlyList<Library> All =
        [.. Texts().Select(Parse)];

    public static IEnumerable<string> Texts()
    {
        var program = typeof(Rules).Assembly;
        foreach (var file in program.GetManifestResourceNames().Order(StringComparer.Ordinal))
        {
            using var reader = new StreamReader(program.GetManifestResourceStream(file)!);
            yield return reader.ReadToEnd();
        }
    }

    /// <summary>Each line is a key and its values; a key can be repeated; # starts a comment line.</summary>
    static Library Parse(string text)
    {
        var values = text.Split('\n')
            .Where(line => line.Trim() != "" && line[0] != '#')
            .Select(line => line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries))
            .ToLookup(words => words[0], words => words.Skip(1));
        IEnumerable<string> Many(string key) => values[key].SelectMany(words => words);

        // *HttpClient stands for every word that ends with HttpClient.
        var seen = string.Join('|', Many("seen").Select(word => Regex.Escape(word).Replace(@"\*", @"\w*")));
        return new(string.Join(' ', values["library"].Single()), new($@"\b(?:{seen})\b", RegexOptions.Compiled),
            [.. Many("new")], [.. Many("names").SelectMany(Expand)], [.. Many("generic").SelectMany(Expand)]);
    }

    /// <summary>Send[Async] stands for Send and SendAsync.</summary>
    static string[] Expand(string name) =>
        name.EndsWith("[Async]") ? [name[..^7], name[..^7] + "Async"] : [name];
}
