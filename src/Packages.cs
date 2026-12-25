using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <summary>The packages a project declares and no rule knows: calls made through them are not reported.</summary>
public static class Packages
{
    /// <summary>The files that declare packages, the language of their rules and how a package is written there.</summary>
    static readonly (Regex File, string Language, Regex Package)[] Manifests =
    [
        (new(@"\.csproj$|^Directory\.Packages\.props$"), "csharp", new("""<Package(?:Reference|Version)\s[^>]*?Include="([^"]+)["]""")),
        (new(@"^package\.json$"), "javascript", new("""["]((?:@[\w.-]+/)?[\w.-]+)"\s*:\s*"(?:[\^~<>=]*\d|\*|latest|workspace:|catalog:)""")),
        (new(@"^go\.mod$"), "go", new(@"^\s*(?:require\s+)?([\w-]+\.[\w./-]+)\s+v\d(?!.*// indirect)", RegexOptions.Multiline)),
        (new(@"^Cargo\.toml$"), "rust", new("""^(?!(?:edition|version|rust-version|resolver)\b)([\w-]+)(?:\.workspace)?\s*=\s*(?:["{][^\n]*\b(?:version|workspace|git|path)\b|"[\^~=]?\d|true)""", RegexOptions.Multiline)),
        (new(@"^requirements.*\.txt$"), "python", new(@"^([\w.-]+)", RegexOptions.Multiline)),
        (new(@"^pyproject\.toml$"), "python", new("""^\s+["']([\w.-]+)[^"'\n]*["'],?\s*$""", RegexOptions.Multiline)),
        (new(@"^pom\.xml$"), "java", new(@"<dependency>\s*<groupId>[^<]*</groupId>\s*<artifactId>([^<$]+)<")),
        (new(@"\.gradle(\.kts)?$"), "java", new("""["'][\w.-]+:([\w.-]+):[\w.$-]+["']""")),
    ];

    public static IEnumerable<string> WithoutRules(string folder, string file) =>
        from manifest in Manifests
        where manifest.File.IsMatch(Path.GetFileName(file))
        let libraries = Rules.All[Language.All.First(language => language.Name == manifest.Language)]
        from Match found in manifest.Package.Matches(File.ReadAllText(Path.Combine(folder, file)))
        let package = found.Groups[1].Value
        where !libraries.Any(library => library.Covers(package))
        select package;
}
