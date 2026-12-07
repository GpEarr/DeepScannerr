//! The rule catalog: which calls leave the program, and where each one says
//! where it goes.
//!
//! A rule names a library, the modules it is imported as and the calls that
//! matter. The default catalog is compiled into the executable as text, the
//! same text `deepscannerr rules` prints; a file of the same form adds rules
//! or replaces the ones whose `id` it repeats. Nothing is read from the
//! scanned directory: what an audit looks for is never chosen by the code
//! under audit.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::discovery::Format;
use crate::syntax::{Call, Imported, Value};

const HEADER: &str = r#"# DeepScannerr rule catalog
#
# Each [[rule]] describes one library:
#
#   id         unique name; a rule in your own file with the same id replaces this one
#   languages  rust, go, typescript, javascript, csharp, java, python, sql, bash, powershell,
#              cobol, jcl
#   category   http, database, queue, rpc, socket, file_transfer, process, mail, cloud
#   library    the name shown in reports
#   modules    what the library is imported as; a trailing * matches any ending
#   call       the calls to report, each with:
#     names         names inside the module ("." is the module itself, called
#                   directly); with no modules, the full name of the call
#     argument      position of the argument that holds the destination, from 0,
#                   counting only arguments without a name
#     keyword       names of arguments that hold the destination, tried first
#     find          for commands: "url", "host" or "remote" (host:path) looks
#                   for the destination among all the words
#     options       for commands: the options that take a value
#     any_receiver  true to match the name on any object, in files that import
#                   one of the modules
#     construction  true when the call builds a request, an address or a
#                   connection string without sending it; it is reported with
#                   the evidence "construction", weaker than "call"
#     require_keyword  true to report the call only when one of the keyword
#                   arguments is given (Get-Process -ComputerName)
#     except        commands with their first word that are not reported,
#                   such as "gh auth"
#     unless_imports  modules whose import in the file means the entry is not
#                   reported, such as net/http/httptest, where requests are
#                   served inside the test itself; a trailing * is a prefix
#   values     value types among the modules (URI, InetAddress): importing one
#              of them is not evidence by itself
#
# A file that imports a module of a rule without making any of its calls is
# reported once, as an import. Set import_is_evidence = false on a rule whose
# modules are too general for that.
#
# Use your own file with: deepscannerr scan <PATH> --rules my-rules.toml
"#;

const BUILTIN: [&str; 11] = [
    include_str!("../../rules/python.toml"),
    include_str!("../../rules/javascript.toml"),
    include_str!("../../rules/go.toml"),
    include_str!("../../rules/java.toml"),
    include_str!("../../rules/csharp.toml"),
    include_str!("../../rules/rust.toml"),
    include_str!("../../rules/shell.toml"),
    include_str!("../../rules/powershell.toml"),
    include_str!("../../rules/sql.toml"),
    include_str!("../../rules/cobol.toml"),
    include_str!("../../rules/jcl.toml"),
];

/// How a program reaches outside itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Http,
    Database,
    Queue,
    Rpc,
    Socket,
    FileTransfer,
    Process,
    Mail,
    Cloud,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Http,
        Category::Database,
        Category::Queue,
        Category::Rpc,
        Category::Socket,
        Category::FileTransfer,
        Category::Process,
        Category::Mail,
        Category::Cloud,
    ];

    /// The name used in data: the graph, JSON and rule files.
    pub fn name(self) -> &'static str {
        match self {
            Category::Http => "http",
            Category::Database => "database",
            Category::Queue => "queue",
            Category::Rpc => "rpc",
            Category::Socket => "socket",
            Category::FileTransfer => "file_transfer",
            Category::Process => "process",
            Category::Mail => "mail",
            Category::Cloud => "cloud",
        }
    }

    /// The name shown to people.
    pub fn label(self) -> &'static str {
        match self {
            Category::Http => "HTTP",
            Category::Database => "database",
            Category::Queue => "message queue",
            Category::Rpc => "RPC",
            Category::Socket => "socket",
            Category::FileTransfer => "file transfer and remote shell",
            Category::Process => "process execution",
            Category::Mail => "mail",
            Category::Cloud => "cloud SDK",
        }
    }
}

/// How to look for the destination among the words of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Find {
    /// The first word with `://`, or failing that the first word.
    Url,
    /// The first word with `@`, or failing that the first word.
    Host,
    /// The first word of the form `host:path`.
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallRule {
    pub names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyword: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<Find>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any_receiver: bool,
    /// The call builds a request, an address or a connection string
    /// without sending it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub construction: bool,
    /// The call is reported only when one of its `keyword` arguments is
    /// given: without it, the command works on the machine itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_keyword: bool,
    /// Commands, with their first word, that the entry does not report:
    /// `gh auth` reads a token kept on the machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<String>,
    /// Modules whose import in the file means the entry is not reported:
    /// the requests of a test are served inside the process.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_imports: Vec<String>,
}

impl CallRule {
    /// True when the file imports one of the modules of `unless_imports`.
    pub(crate) fn silenced_by(&self, format: Format, imports: &[Imported]) -> bool {
        self.unless_imports.iter().any(|listed| {
            let listed = fold(format, listed);
            imports.iter().any(|import| {
                let module = fold(format, &import.module);
                match listed.strip_suffix('*') {
                    Some(prefix) => module.starts_with(prefix),
                    None => module == listed,
                }
            })
        })
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub languages: Vec<Format>,
    pub category: Category,
    pub library: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    #[serde(default = "yes")]
    pub import_is_evidence: bool,
    /// Value types of the modules: importing one of them shows nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    #[serde(default, rename = "call", skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<CallRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    #[serde(default)]
    rule: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogError(String);

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CatalogError {}

/// Position of a rule in the catalog and of a call entry in the rule.
type Entry = (usize, usize);

struct Prefixed {
    format: Format,
    /// What the module must start with.
    prefix: String,
    /// What the name must end with, separator included; empty for ".".
    suffix: String,
    entry: Entry,
}

/// A call that a rule recognises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Match {
    pub rule: usize,
    pub call: usize,
    /// True when the match rests on a guess: a namespace opened as a whole,
    /// or a method name on an object of unknown type.
    pub inferred: bool,
}

pub struct Catalog {
    rules: Vec<Rule>,
    exact: HashMap<(Format, String), Vec<Entry>>,
    prefixed: Vec<Prefixed>,
    any_receiver: HashMap<(Format, String), Vec<Entry>>,
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Catalog of {} rules", self.rules.len())
    }
}

/// What joins a module and a name in the language.
pub(crate) fn separator(format: Format) -> &'static str {
    match format {
        Format::Rust => "::",
        _ => ".",
    }
}

/// True when `import` is one of the value types of a module of `rule`:
/// `java.net.URI` for the rule of `java.net`.
fn is_value(rule: &Rule, format: Format, import: &str) -> bool {
    let join = separator(format);
    let import = fold(format, import);
    rule.modules.iter().any(|module| {
        rule.values
            .iter()
            .any(|value| import == fold(format, &format!("{module}{join}{value}")))
    })
}

/// Names are compared as written, except where the language ignores case.
pub(crate) fn fold(format: Format, name: &str) -> String {
    match format {
        Format::PowerShell | Format::Sql | Format::Cobol | Format::Jcl | Format::Csd => {
            name.to_lowercase()
        }
        _ => name.to_string(),
    }
}

fn parse(text: &str) -> Result<Vec<Rule>, CatalogError> {
    let file: RuleFile =
        toml::from_str(text).map_err(|error| CatalogError(error.message().to_string()))?;
    let mut seen = BTreeMap::new();
    for rule in &file.rule {
        let fail = |problem: &str| Err(CatalogError(format!("rule \"{}\": {problem}", rule.id)));
        if rule.id.trim().is_empty() {
            return Err(CatalogError("a rule has an empty id".to_string()));
        }
        if seen.insert(rule.id.as_str(), ()).is_some() {
            return fail("the id is used twice");
        }
        if rule.languages.is_empty() {
            return fail("languages is empty");
        }
        if rule.library.trim().is_empty() {
            return fail("library is empty");
        }
        if rule
            .modules
            .iter()
            .any(|module| module.trim_end_matches('*').is_empty())
        {
            return fail("a module is empty");
        }
        for call in &rule.calls {
            if call.names.is_empty() || call.names.iter().any(|name| name.trim().is_empty()) {
                return fail("a call has no names");
            }
            if call
                .unless_imports
                .iter()
                .any(|module| module.trim_end_matches('*').is_empty())
            {
                return fail("an unless_imports module is empty");
            }
            if call.any_receiver && rule.modules.is_empty() {
                return fail("any_receiver needs modules");
            }
        }
    }
    Ok(file.rule)
}

impl Catalog {
    /// The text of the default catalog, as compiled into the executable.
    pub fn builtin_text() -> String {
        let mut text = HEADER.to_string();
        for part in BUILTIN {
            text.push('\n');
            text.push_str(part);
        }
        text
    }

    /// The default catalog.
    pub fn builtin() -> Catalog {
        let rules = parse(&Catalog::builtin_text()).expect("the default catalog is valid");
        Catalog::of(rules)
    }

    /// A catalog holding only the rules of `text`.
    pub fn from_text(text: &str) -> Result<Catalog, CatalogError> {
        Ok(Catalog::of(parse(text)?))
    }

    /// This catalog with the rules of `text` added. A rule of `text` whose
    /// `id` is already in the catalog takes the place of the old one.
    pub fn extended_with(&self, text: &str) -> Result<Catalog, CatalogError> {
        let mut rules = self.rules.clone();
        for rule in parse(text)? {
            match rules.iter_mut().find(|known| known.id == rule.id) {
                Some(known) => *known = rule,
                None => rules.push(rule),
            }
        }
        Ok(Catalog::of(rules))
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    fn of(rules: Vec<Rule>) -> Catalog {
        let mut catalog = Catalog {
            rules,
            exact: HashMap::new(),
            prefixed: Vec::new(),
            any_receiver: HashMap::new(),
        };
        for (rule_position, rule) in catalog.rules.iter().enumerate() {
            for (call_position, call) in rule.calls.iter().enumerate() {
                let entry = (rule_position, call_position);
                for &format in &rule.languages {
                    let join = separator(format);
                    for name in &call.names {
                        let name = fold(format, name);
                        if call.any_receiver {
                            catalog
                                .any_receiver
                                .entry((format, name))
                                .or_default()
                                .push(entry);
                            continue;
                        }
                        if rule.modules.is_empty() {
                            catalog.exact.entry((format, name)).or_default().push(entry);
                            continue;
                        }
                        for module in &rule.modules {
                            let module = fold(format, module);
                            let suffix = match name.as_str() {
                                "." => String::new(),
                                name => format!("{join}{name}"),
                            };
                            match module.strip_suffix('*') {
                                Some(prefix) => catalog.prefixed.push(Prefixed {
                                    format,
                                    prefix: prefix.to_string(),
                                    suffix,
                                    entry,
                                }),
                                None => catalog
                                    .exact
                                    .entry((format, format!("{module}{suffix}")))
                                    .or_default()
                                    .push(entry),
                            }
                        }
                    }
                }
            }
        }
        catalog
    }

    /// The keyword sequences the SQL rules name, upper-case.
    pub(crate) fn sql_patterns(&self) -> Vec<String> {
        let mut patterns = self
            .rules
            .iter()
            .filter(|rule| rule.languages.contains(&Format::Sql))
            .flat_map(|rule| &rule.calls)
            .flat_map(|call| &call.names)
            .map(|name| name.to_uppercase())
            .collect::<Vec<_>>();
        patterns.sort();
        patterns.dedup();
        patterns
    }

    /// True when `import` brings in `rule`, wholly or in a part the rule names.
    fn brings(&self, rule: &Rule, format: Format, import: &str, any_part: bool) -> bool {
        let join = separator(format);
        let import = fold(format, import);
        // The fakes and doubles a library ships for tests reach nothing.
        if import
            .split(['/', '.'])
            .any(|part| matches!(part, "fake" | "fakes" | "testing"))
        {
            return false;
        }
        rule.modules.iter().any(|module| {
            let module = fold(format, module);
            if let Some(prefix) = module.strip_suffix('*') {
                return import.starts_with(prefix);
            }
            if import == module {
                return true;
            }
            let Some(rest) = import
                .strip_prefix(module.as_str())
                .and_then(|rest| rest.strip_prefix(join))
            else {
                return false;
            };
            if any_part || rule.calls.is_empty() {
                return true;
            }
            // `import java.net.URI` is not evidence of a rule about
            // `java.net.Socket`: the part imported must be one the rule names.
            let part = rest.split(join).next().unwrap_or(rest);
            rule.calls.iter().flat_map(|call| &call.names).any(|name| {
                let name = fold(format, name);
                name.split(join).next() == Some(part)
            })
        })
    }

    /// The rules a file brings in without a call to show for it: for each,
    /// the first import that does so. `matched` lists the rules whose calls
    /// were found in the file.
    pub(crate) fn imported<'f>(
        &self,
        format: Format,
        imports: &'f [Imported],
        matched: &[usize],
    ) -> Vec<(usize, &'f Imported)> {
        if imports.is_empty() {
            return Vec::new();
        }
        self.rules
            .iter()
            .enumerate()
            .filter(|(position, rule)| {
                rule.import_is_evidence
                    && !rule.modules.is_empty()
                    && rule.languages.contains(&format)
                    && !matched.contains(position)
            })
            .filter_map(|(position, rule)| {
                let import = imports.iter().find(|import| {
                    self.brings(rule, format, &import.module, false)
                        && !is_value(rule, format, &import.module)
                })?;
                Some((position, import))
            })
            .collect()
    }

    /// The rules that recognise `call`.
    pub(crate) fn matches(
        &self,
        format: Format,
        call: &Call,
        wildcards: &[String],
        imports: &[Imported],
    ) -> Vec<Match> {
        let join = separator(format);
        let callee = fold(format, &call.callee);
        let mut found = Vec::new();
        let take = |entries: Option<&Vec<Entry>>, inferred: bool, found: &mut Vec<Match>| {
            for &(rule, call) in entries.into_iter().flatten() {
                found.push(Match {
                    rule,
                    call,
                    inferred,
                });
            }
        };

        take(self.exact.get(&(format, callee.clone())), false, &mut found);
        // `git clone`: a command and its first word.
        if matches!(format, Format::Bash | Format::PowerShell)
            && let Some(first) =
                call.arguments
                    .iter()
                    .find_map(|argument| match (&argument.name, &argument.value) {
                        (None, Value::Text(text)) => Some(text),
                        _ => None,
                    })
        {
            let key = fold(format, &format!("{callee} {first}"));
            take(self.exact.get(&(format, key)), false, &mut found);
        }
        for prefixed in &self.prefixed {
            if prefixed.format != format || !callee.starts_with(&prefixed.prefix) {
                continue;
            }
            let Some(module) = callee.strip_suffix(prefixed.suffix.as_str()) else {
                continue;
            };
            // The module must be all that comes before the name: no call in
            // between, and for "." nothing after the module's own name.
            let plain = !module.contains("()")
                && (!prefixed.suffix.is_empty() || !module[prefixed.prefix.len()..].contains(join));
            if plain {
                let (rule, call) = prefixed.entry;
                found.push(Match {
                    rule,
                    call,
                    inferred: false,
                });
            }
        }
        // Where a module can only be reached through an import, a name that
        // merely looks like one is something else: a local `request(…)` is
        // not the `request` package.
        if matches!(
            format,
            Format::Python | Format::JavaScript | Format::TypeScript | Format::Go
        ) {
            // `from acme import bus` imports `acme` and reaches `acme.bus`.
            let parent = |rule: &Rule, import: &str| {
                rule.modules.iter().any(|module| {
                    module
                        .strip_prefix(import)
                        .is_some_and(|rest| rest.starts_with(join))
                })
            };
            found.retain(|found| {
                let rule = &self.rules[found.rule];
                rule.modules.is_empty()
                    || imports.iter().any(|import| {
                        self.brings(rule, format, &import.module, true)
                            || parent(rule, &import.module)
                    })
            });
        }
        if found.is_empty() {
            // `HttpClient` after `using System.Net.Http;` may be
            // `System.Net.Http.HttpClient`.
            for namespace in wildcards {
                let key = format!("{}{join}{callee}", fold(format, namespace));
                take(self.exact.get(&(format, key)), true, &mut found);
            }
        }
        if found.is_empty() {
            let last = callee.rsplit(join).next().unwrap_or(&callee);
            for &(rule, call) in self
                .any_receiver
                .get(&(format, last.to_string()))
                .into_iter()
                .flatten()
            {
                let brought = imports
                    .iter()
                    .any(|import| self.brings(&self.rules[rule], format, &import.module, true));
                if brought {
                    found.push(Match {
                        rule,
                        call,
                        inferred: true,
                    });
                }
            }
        }
        found.sort();
        found.dedup_by_key(|found| found.rule);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::Argument;

    fn call(callee: &str) -> Call {
        Call {
            line: 1,
            callee: callee.to_string(),
            inferred: false,
            arguments: Vec::new(),
        }
    }

    fn import(module: &str) -> Imported {
        Imported {
            line: 1,
            module: module.to_string(),
        }
    }

    fn ids(
        catalog: &Catalog,
        format: Format,
        callee: &str,
        wildcards: &[&str],
        imports: &[&str],
    ) -> Vec<String> {
        let wildcards = wildcards
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>();
        let imports = imports
            .iter()
            .map(|module| import(module))
            .collect::<Vec<_>>();
        catalog
            .matches(format, &call(callee), &wildcards, &imports)
            .into_iter()
            .map(|found| {
                let inferred = if found.inferred { "~" } else { "" };
                format!("{inferred}{}", catalog.rules[found.rule].id)
            })
            .collect()
    }

    #[test]
    fn the_default_catalog_is_valid_and_covers_every_format_and_category() {
        let catalog = Catalog::builtin();
        for format in [
            Format::Rust,
            Format::Go,
            Format::TypeScript,
            Format::JavaScript,
            Format::CSharp,
            Format::Java,
            Format::Python,
            Format::Sql,
            Format::Bash,
            Format::PowerShell,
        ] {
            assert!(
                catalog
                    .rules()
                    .iter()
                    .any(|rule| rule.languages.contains(&format)),
                "no rule for {format:?}"
            );
        }
        for category in Category::ALL {
            assert!(
                catalog.rules().iter().any(|rule| rule.category == category),
                "no rule for {category:?}"
            );
        }
    }

    #[test]
    fn a_call_matches_by_module_and_name() {
        let catalog = Catalog::builtin();
        assert_eq!(
            ids(&catalog, Format::Python, "requests.get", &[], &["requests"]),
            ["python-requests"]
        );
        assert_eq!(
            ids(&catalog, Format::Go, "net/http.Get", &[], &["net/http"]),
            ["go-net-http"]
        );
        assert_eq!(
            ids(&catalog, Format::Rust, "reqwest::Client::get", &[], &[]),
            ["rust-reqwest"]
        );
        assert_eq!(
            ids(&catalog, Format::TypeScript, "axios", &[], &["axios"]),
            ["js-axios"]
        );
        assert_eq!(
            ids(&catalog, Format::JavaScript, "fetch", &[], &[]),
            ["js-fetch"]
        );
        assert_eq!(
            ids(&catalog, Format::Bash, "curl", &[], &[]),
            ["shell-http"]
        );
        // Something else of the module, a longer name, a call in between.
        assert!(
            ids(
                &catalog,
                Format::Python,
                "requests.codes",
                &[],
                &["requests"]
            )
            .is_empty()
        );
        assert!(
            ids(
                &catalog,
                Format::Python,
                "myrequests.get",
                &[],
                &["requests"]
            )
            .is_empty()
        );
        assert!(
            ids(
                &catalog,
                Format::Python,
                "requests.get().json",
                &[],
                &["requests"]
            )
            .is_empty()
        );
        assert!(
            ids(
                &catalog,
                Format::Rust,
                "reqwest::Client::get()::send",
                &[],
                &[]
            )
            .is_empty()
        );
        // A rule of another language.
        assert!(ids(&catalog, Format::Go, "requests.get", &[], &["requests"]).is_empty());
        // A local name that looks like a module, in a file that imports none.
        assert!(ids(&catalog, Format::Python, "requests.get", &[], &[]).is_empty());
        assert!(ids(&catalog, Format::JavaScript, "request", &[], &["./request"]).is_empty());
        assert_eq!(
            ids(&catalog, Format::JavaScript, "request", &[], &["request"]),
            ["js-http-clients"]
        );
    }

    #[test]
    fn languages_that_ignore_case_match_without_it() {
        let catalog = Catalog::builtin();
        assert_eq!(
            ids(&catalog, Format::PowerShell, "invoke-restmethod", &[], &[]),
            ["powershell-web"]
        );
        assert_eq!(
            ids(&catalog, Format::Sql, "XP_CMDSHELL", &[], &[]),
            ["sql-process"]
        );
        assert!(
            catalog
                .sql_patterns()
                .contains(&"CREATE DATABASE LINK".to_string())
        );
    }

    #[test]
    fn a_module_ending_in_a_star_matches_any_ending() {
        let catalog = Catalog::builtin();
        assert_eq!(
            ids(
                &catalog,
                Format::Go,
                "github.com/jackc/pgx/v5.Connect",
                &[],
                &["github.com/jackc/pgx/v5"]
            ),
            ["go-postgresql"]
        );
        assert_eq!(
            ids(
                &catalog,
                Format::Go,
                "github.com/jackc/pgx/v5/pgxpool.New",
                &[],
                &["github.com/jackc/pgx/v5/pgxpool"]
            ),
            ["go-postgresql"]
        );
        assert!(
            ids(
                &catalog,
                Format::Go,
                "github.com/jackc/pgx/v5.Connect().Close",
                &[],
                &["github.com/jackc/pgx/v5"]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_namespace_opened_as_a_whole_is_tried_and_marked_inferred() {
        let catalog = Catalog::builtin();
        assert_eq!(
            ids(
                &catalog,
                Format::Java,
                "DriverManager.getConnection",
                &["java.lang", "java.sql"],
                &[]
            ),
            ["~java-jdbc"]
        );
        assert_eq!(
            ids(
                &catalog,
                Format::CSharp,
                "SqlConnection",
                &["System", "Microsoft.Data.SqlClient"],
                &[]
            ),
            ["~csharp-sqlserver"]
        );
        assert!(
            ids(
                &catalog,
                Format::Java,
                "DriverManager.getConnection",
                &["java.lang"],
                &[]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_method_on_any_object_matches_only_where_the_module_is_imported() {
        let catalog = Catalog::builtin();
        assert_eq!(
            ids(
                &catalog,
                Format::CSharp,
                "options.UseSqlServer",
                &[],
                &["Microsoft.EntityFrameworkCore"]
            ),
            ["~csharp-entity-framework"]
        );
        assert!(
            ids(
                &catalog,
                Format::CSharp,
                "options.UseSqlServer",
                &[],
                &["System"]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_command_can_be_named_with_its_first_word() {
        let catalog = Catalog::builtin();
        let mut clone = call("git");
        clone.arguments.push(Argument {
            name: None,
            value: Value::Text("clone".to_string()),
            inferred: false,
        });
        let found = catalog.matches(Format::Bash, &clone, &[], &[]);
        assert_eq!(catalog.rules[found[0].rule].id, "shell-remote");
        assert!(
            catalog
                .matches(Format::Bash, &call("git"), &[], &[])
                .is_empty()
        );
    }

    #[test]
    fn an_import_is_evidence_when_it_brings_in_what_the_rule_names() {
        let catalog = Catalog::builtin();
        let brought = |format: Format, module: &str| {
            catalog
                .imported(format, &[import(module)], &[])
                .into_iter()
                .map(|(rule, _)| catalog.rules[rule].id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(brought(Format::Python, "requests"), ["python-requests"]);
        assert_eq!(brought(Format::Python, "boto3"), ["python-aws"]);
        assert_eq!(
            brought(Format::Java, "java.sql.DriverManager"),
            ["java-jdbc"]
        );
        assert_eq!(
            brought(Format::TypeScript, "@aws-sdk/client-s3"),
            ["js-aws"]
        );
        assert_eq!(brought(Format::Rust, "tokio::net::TcpStream"), ["rust-net"]);
        // A part of the module the rule says nothing about.
        assert!(brought(Format::Java, "java.sql.SQLException").is_empty());
        // A module too general to be evidence on its own.
        assert!(brought(Format::Python, "os").is_empty());
        // Already shown by a call.
        let requests = catalog
            .rules
            .iter()
            .position(|rule| rule.id == "python-requests")
            .unwrap();
        assert!(
            catalog
                .imported(Format::Python, &[import("requests")], &[requests])
                .is_empty()
        );
    }

    #[test]
    fn rules_of_the_user_are_added_and_replace_by_id() {
        let catalog = Catalog::builtin();
        let extended = catalog
            .extended_with(
                r#"
                [[rule]]
                id = "python-requests"
                languages = ["python"]
                category = "http"
                library = "requests, as we use it"
                modules = ["requests"]
                call = [{ names = ["fetch_all"], argument = 0 }]

                [[rule]]
                id = "acme-bus"
                languages = ["python"]
                category = "queue"
                library = "Acme bus"
                modules = ["acme.bus"]
                call = [{ names = ["publish"], keyword = ["topic"] }]
                "#,
            )
            .unwrap();
        assert_eq!(extended.rules().len(), catalog.rules().len() + 1);
        assert!(
            ids(
                &extended,
                Format::Python,
                "requests.get",
                &[],
                &["requests"]
            )
            .is_empty()
        );
        assert_eq!(
            ids(
                &extended,
                Format::Python,
                "requests.fetch_all",
                &[],
                &["requests"]
            ),
            ["python-requests"]
        );
        assert_eq!(
            ids(
                &extended,
                Format::Python,
                "acme.bus.publish",
                &[],
                &["acme"]
            ),
            ["acme-bus"]
        );
    }

    #[test]
    fn a_rule_file_with_a_mistake_is_refused_with_its_reason() {
        let catalog = Catalog::builtin();
        let error = |text: &str| catalog.extended_with(text).unwrap_err().to_string();
        assert!(error("[[rule]]\nid = \"x\"").contains("missing field"));
        assert!(
            error("[[rule]]\nid = \"x\"\nlanguages = [\"fortran\"]\ncategory = \"http\"\nlibrary = \"l\"")
                .contains("unknown variant")
        );
        assert!(
            error("[[rule]]\nid = \"x\"\nlanguages = [\"go\"]\ncategory = \"http\"\nlibrary = \"l\"\ncolour = 1")
                .contains("unknown field")
        );
        let twice =
            "[[rule]]\nid = \"x\"\nlanguages = [\"go\"]\ncategory = \"http\"\nlibrary = \"l\"\n";
        assert_eq!(
            error(&format!("{twice}{twice}")),
            "rule \"x\": the id is used twice"
        );
    }
}
