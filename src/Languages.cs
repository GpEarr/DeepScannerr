using System.Collections.Generic;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <summary>How a language is written: all that the scanner needs to know about it.</summary>
/// <param name="Name">Also the name of its file in rules/.</param>
/// <param name="Text">Finds the comments (group "comment"), and the strings, so that the // of "http://..." is not taken for one.</param>
/// <param name="Use">Finds the names used (group "name") and what is around them: see <see cref="Call"/> and <see cref="Word"/>.</param>
/// <param name="Mention">How a file mentions a library; {0} is one of the words of its rule. Null for scripts, whose programs need no import.</param>
/// <param name="Declaration">Recognizes, from the word before a name, that the name is declared there and not called.</param>
/// <param name="Import">An import, or any other mention of a library, and the names it gives to the file (group "name").</param>
/// <param name="LastDot">Other ways to write the last separator of a module: "from google.cloud import storage".</param>
public sealed record Language(string Name, string Extensions, Regex Text, Regex Use, string? Mention = null, Regex? Declaration = null, Regex? Import = null, string? LastDot = null)
{
    const RegexOptions Options = RegexOptions.Compiled | RegexOptions.IgnorePatternWhitespace | RegexOptions.Multiline | RegexOptions.CultureInvariant;

    static readonly Regex SlashText = new("""
        (?<comment> (?<![\\:])//[^\r\n]* | /\*(?s:.*?)(?:\*/|\z) )
        | (?<quotes>"{3,})(?s:.*?)(?:\k<quotes>|\z)
        | (?:@\$?|\$@)"(?:[^"]|"")*
        | "(?:\\.|[^"\\\r\n])*"
        | '(?:\\.|[^'\\\r\n])*'
        | `(?:\\.|[^`\\])*(?:`|\z)
        """, Options);

    static readonly Regex HashText = new("""
        (?<comment> (?<![^\s;])\#[^\r\n]* | ^[ \t]*(?<doc>"{3}|'{3})(?s:.*?)(?:\k<doc>|\z) )
        | (?<quotes>"{3}|'{3})(?s:.*?)(?:\k<quotes>|\z)
        | "(?:\\.|[^"\\\r\n])*"
        | '(?:\\.|[^'\\\r\n])*'
        """, Options);

    // In PowerShell the escape character is `, not \.
    static readonly Regex ShellText = new("""
        (?<comment> (?<![^\s;])\#[^\r\n]* | <\#(?s:.*?)(?:\#>|\z) )
        | "(?:`.|""|[^"`])*"
        | '[^']*'
        """, Options);

    /// <summary>name( or name&lt;T&gt;( with the word before it ("before") and the object it is called on ("on").
    /// Or a method given to another function without calling it ("passed"): retry(client.send, x).</summary>
    static Regex Call(string open, string also = "") => new($$"""
        {{also}}
        (?: (?<before> (?<!\w)\w+[?*]? | (?<=[\w>\])?])>\?? | \]\?? | \) ) [ \t]+ )?
        (?: (?<!\w)(?<on>[\w$]+) \s* (?:[?!]?\.|::) \s* )*
        (?<![\w$])(?<name>\$` | [$A-Za-z_]\w*) !? \s* (?: (?:::|\.)?<[^;(){}]{0,80}>\s* | \[[^][(){};]{0,60}\](?=\() )?
        (?: {{open}} | (?<=\.\s*\w+)(?<passed>(?=\s*[,)])) )
        """, Options);

    /// <summary>
    /// A program, without its path, where a command can start ("start") or elsewhere, with the words after it ("next"),
    /// or a method of a .NET object: .DownloadString(
    /// </summary>
    static Regex Word(string start) => new($$"""
        (?<=[\w)\]]\.|::)(?<name>\w+)(?=\()
        | (?<start> (?<= (?:^ | {{start}}) [ \t]* (?:["'](?=[^\s"']+\s))? ) )?
          (?: (?<name>[$&])(?=[ ]?["'$]?[\w{$.\\/-]+[\\/\w}."':]*[ \t]+(?!-(?:eq|ne|[lg][te])\b)["'$@\w/.-])
            | (?<![^\s"'`;|&(){}[\]=,<>@!]) (?:(?:\w:)?[^\s"'`;|&(){}[\]=,<>@!:]*[\\/])?
              (?<name>[\w+-]+(?:\.(?!(?:exe|cmd|bat|com)\b)[\w+-]+)*)(?:\.(?:(?<next>exe)|cmd|bat|com))?(?=[\s"'`;|&)\]]|$)
              (?= ["']?(?:[ \t]+(?:["']?(?<next>[\w-]+))?[^\s;|&]*){0,8} ) )
        """, Options | RegexOptions.IgnoreCase);

    /// <summary>C# and Java: after any word but these, name( is a declaration, as in "Task Send(".</summary>
    static readonly Regex TypeBefore = new("""
        ^(?!(?:and|as|assert|await|by|case|checked|descending|do|else|equals|from|goto|in|into|is|let|new|not|on|or|orderby|out
        |params|ref|return|select|switch|throw|unchecked|when|where|yield|\))$).
        """, Options);

    public static readonly IReadOnlyList<Language> All =
    [
        // "created": in C#, HttpClient client = new();
        new("csharp", ".cs .razor .cshtml .csproj .props", SlashText,
            Call(@"[({] | (?<created>(?<=\s)\w+\s*(?:\{[^{}]*\}\s*)?=\s*new\s*\()"), @"\b(?:{0})\b", TypeBefore,
            new(@"\b(?<name>[A-Z]\w*)\b", Options)),
        new("java", ".java", SlashText, Call(@"\("), @"^[ \t]*import\s+(?:static\s+)?(?:{0})\b", TypeBefore,
            new(@"^[ \t]*import\s+(?:static\s+)?[\w.]+\.(?<name>\w+)\s*;", Options)),
        new("go", ".go", SlashText, Call(@"[({]"), """^[ \t]*(?:import[ \t]+)?(?:[\w.]+[ \t]+)?"(?:{0})(?:/[^"\s]*)?"[ \t\r]*$""", new(@"^(func|\))$"),
            new("""^[ \t]*(?:import[ \t]+)?(?:(?<name>\w+)[ \t]+"[^"\s]+"|"(?:[^"\s]*/)?(?:go-)?(?<name>\w+?)(?:-go)?(?:[./]v\d+)?")[ \t\r]*$""", Options)),
        new("rust", ".rs", SlashText, Call(@"[({] | ::(?=[a-z]\w*\s*(?:::<|\())"), @"(?<!\w)(?:{0})\b",
            new("^(fn|struct|impl|enum|trait|for|mod|union)$"),
            new(@"\buse\s+(?>(?:(?<name>\w+)(?=\s*[,};])|\w+|[^;\w])+); | (?<![\w:])(?<name>[a-z]\w*)(?=::)", Options), @"::(?:\{(?:[^;]*?\b)?)?"),
        // In JavaScript name(...) { declares a method, name`...` and "new Name;" are calls. An assignment to src loads the file, as import(url) does.
        new("javascript", ".js .jsx .mjs .cjs .ts .tsx .mts .cts .vue .svelte", SlashText,
            Call(@"[(`](?<!\((?=(?:[^()]|\([^()]*\)){0,300}\)\s*(?::\s*\w[^;{}()=]{0,80})?\{))(?<!\bimport\((?=\s*[""'`])) | (?<=\$`) | (?<=\bnew\s+\w+\s*)(?=[;,)\r\n])",
                """(?<on>(?<![\w$])[\w$]+)\.(?: (?<name>src)\s*=(?!=) | setAttribute\(\s*["'](?<name>src)["'] ) |"""),
            """(?:\bfrom|\brequire\s*\(|\bimport\s*\(?)\s*["'`](?:node:|npm:)?(?:{0})(?:[/@][^"'`]*)?["'`]""", new(@"^(function\*?|class)$"),
            new("""\b(?:import|const|let|var)\s+(?>(?:(?<name>[\w$]+)(?=\s*(?:[,}]|=|from\b))|[\w$]+|[\s,{}*:])+)(?:=\s*(?:await\s+)?(?:require|import)\s*\(\s*)?["'`][^"'`\n]+["'`]""", Options)),
        new("python", ".py .pyi", HashText, Call(@"\("), @"^[ \t]*(?:from|import)[ \t]+(?:[^#\r\n]*,[ \t]*)?(?:{0})\b",
            new("^(def|class)$"),
            new(@"^[ \t]*(?:from[ \t]+[\w.]+[ \t]+)?import[ \t]+(?>(?:(?:\w+\.)*(?<name>\w+)(?=[ \t]*(?:[,)\r\n]|$))|[\w.]+|[ \t,(]|(?<=[(,][ \t]*)[\r\n]+)+)", Options), @"(?:\.|\s+import\s+(?:[^#;]*?\b)?)"),
        new("bash", ".sh .bash .zsh .ksh", HashText, Word("""
            [;|&(`{!] | \b(?:then|do|else|elif|if|while|until|sudo(?:[ \t]+-\S+)*|exec|time|nohup|env|xargs|command|eval|watch|timeout[ \t]+\S+|-c
            |\w+=(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s"'()`]*)
            |\w*(?:run|retry|try|check|exec|cmd|command|assert|expect|quiet|silent)\w*(?:[ \t]+(?:"[^"\r\n]*"|'[^'\r\n]*'|-\S+|\d+))*)\s
            """)),
        new("powershell", ".ps1 .psm1", ShellText, Word("""[;|&({=`] | \b(?:return|else|if)\s""")),
        new("cmd", ".bat .cmd", new(@"(?:^\s*@?|&)\s*(?<comment>(?:rem\b|::)[^\r\n]*)", Options | RegexOptions.IgnoreCase),
            Word("""[&|(@`] | \b(?:do|call|start|else|exist[ \t]+\S+)\s""")),
        new("cobol", ".cbl .cob .cobol .cpy", new(@"^.{6}(?<comment>[*/][^\r\n]*)|(?<comment>\*>[^\r\n]*)", Options), new("""
            \b(?<start>) (?: CALL\s+["'](?<name>[^"'\s]+)["'] | EXEC[\s\d]+(?<name>SQL|CICS|DLI)[\s\d]+(?<next>[\w-]+) )
            """, Options | RegexOptions.IgnoreCase)),
    ];
}
