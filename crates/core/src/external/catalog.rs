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

use super::libraries::{Libraries, Library};
use crate::discovery::Format;
use crate::syntax::{Call, Imported, Value};

const HEADER: &str = r#"# DeepScannerr rule catalog
#
# Each [[rule]] describes one library:
#
#   id         unique name; a rule in your own file with the same id replaces this one
#   languages  rust, go, typescript, javascript, csharp, java, python, sql, bash, powershell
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
#                   "address" takes the first argument with ://, for calls too
#     options       for commands: the options that take a value
#     any_receiver  true to match the name on any object, in files that import
#                   one of the modules
#     construction  true when the call builds a request, an address or a
#                   connection string without sending it; it is reported with
#                   the evidence "construction", weaker than "call". One whose
#                   written destination has a scheme that stays on the machine
#                   (file:, jar: around a local URL, classpath:, data:) or is a
#                   bare path (/, ./, ../, a drive) is not reported; a partial
#                   or computed one is
#     require_keyword  true to report the call only when one of the keyword
#                   arguments, or the argument at `argument`, is given with a
#                   value that does not name this machine: localhost, ., 127.0.0.1,
#                   ::1 and $env:COMPUTERNAME count as not given. The destination
#                   is the first such value (Get-Process -ComputerName srv01)
#     except        commands with their first word that are not reported,
#                   such as "git status"
#     unless_argument  calls that, written among the arguments, keep the
#                   connection inside the process: natsclient.InProcessServer,
#                   httpx.ASGITransport; the entry is not reported
#     unless_set    options, written name=value, that keep the call from
#                   connecting: CREATE SUBSCRIPTION .. WITH (connect = false);
#                   a name alone stands for the option given with any value:
#                   Update-Help -SourcePath reads a folder; the entry is not
#                   reported
#     maybe_local_if_imports  modules whose import in the file means the
#                   request may be served inside the process, such as
#                   net/http/httptest: the entry is still reported, with a note
#                   saying so; a trailing * is a prefix
#     in_process    true when the engine runs inside the program (SQLite, an
#                   in-memory database): the entry is not reported, its import
#                   is not reported in its place, and its names are not evidence
#                   for an import
#     unless_local  true when the entry is not reported if the destination is
#                   a path written on this machine: a drive (C:, TestDrive:,
#                   HKLM:, Env:), a relative or rooted path, or a provider path
#                   such as Registry::HKEY_USERS. A UNC path, //host, a URL, a
#                   host:path or a value computed at run time is still
#                   reported (New-PSDrive -Root)
#     min_arguments  the entry is reported only when the call has at least that
#                   many arguments, literals included: new InetSocketAddress(8080)
#                   only names a port to listen on
#     unless_wildcard  true when the entry is not reported if the destination
#                   is written as the wildcard address 0.0.0.0 or ::, brackets
#                   allowed: it is an address to listen on
#     construction_if_address  true when the entry is reported as a
#                   construction if the destination is written as an IP literal,
#                   because nothing is looked up (InetAddress.getByName("10.0.0.5"));
#                   with a name or a computed value it stays a call
#   not_in     endings of the file names where an import of the rule is not
#              evidence: the generated migrations of Entity Framework
#              (.Designer.cs, ModelSnapshot.cs) describe the model and never
#              connect; an ending with a final / names a directory, as the
#              listers/ that client-go generates to read a local cache
#   values     parts of a library that only reach an engine inside the
#              program (sqlx::sqlite): importing one is not evidence
#
# A [[stub]] says which calls only stub or verify what they enclose, so that a
# call written among their arguments never runs (Mockito's when and verify):
#
#   id         unique name; a stub in your own file with the same id replaces this one
#   languages  as for a rule
#   modules    importing one of them, or something under it, turns the stub on; a
#              module may also qualify a name, as in org.mockito.Mockito.when
#   names      the calls that stub. A name without () means the call is one of its
#              arguments: "when" for when(client.get(x)). A name ending in ()
#              means the call is an argument of a method called on its result:
#              "verify()" for verify(mock).get(x)
#
# A call written among the arguments of one of them, in a file that turns the
# stub on, is not reported, and its import is not reported in its place.
#
# A file that imports a module of a rule without making any of its calls is
# reported once, as an import. Set import_is_evidence = false on a rule whose
# modules are too general for that.
#
# Use your own file with: deepscannerr scan <PATH> --rules my-rules.toml
"#;

const BUILTIN: [&str; 9] = [
    include_str!("../../rules/python.toml"),
    include_str!("../../rules/javascript.toml"),
    include_str!("../../rules/go.toml"),
    include_str!("../../rules/java.toml"),
    include_str!("../../rules/csharp.toml"),
    include_str!("../../rules/rust.toml"),
    include_str!("../../rules/shell.toml"),
    include_str!("../../rules/powershell.toml"),
    include_str!("../../rules/sql.toml"),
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

    /// The name used in data: JSON and rule files.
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
    /// The first argument with `://`, or nothing.
    Address,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The call is reported only when one of its `keyword` arguments, or the
    /// argument at `argument`, is given with a value that does not name this
    /// machine (localhost, `.`, 127.0.0.1, `::1`, `$env:COMPUTERNAME`):
    /// without it, the command works on the machine itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_keyword: bool,
    /// Commands, with their first word, that the entry does not report:
    /// `git status` reads only the working tree.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<String>,
    /// Modules whose import in the file means the requests may be served
    /// inside the process: the entry is reported with a note saying so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maybe_local_if_imports: Vec<String>,
    /// Calls that, written among the arguments, keep the connection inside
    /// the process (`InProcessServer`, `ASGITransport`): the entry is not
    /// reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_argument: Vec<String>,
    /// Options, written `name=value`, that keep the call from connecting
    /// (`connect=false`): the entry is not reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_set: Vec<String>,
    /// The engine runs inside the program (SQLite, an in-memory database):
    /// the entry is not reported, nor its import in its place, and its
    /// names are not evidence for an import. Its SQL is still read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_process: bool,
    /// The entry is not reported when its destination is a path written on
    /// this machine (a drive, a relative path): a mapped drive on a local
    /// folder reaches nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unless_local: bool,
    /// The entry is reported only when the call has at least this many
    /// arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_arguments: Option<usize>,
    /// The entry is not reported when the destination is written as the
    /// wildcard address (0.0.0.0, `::`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unless_wildcard: bool,
    /// The entry is a construction when the destination is written as an IP
    /// literal: nothing is looked up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub construction_if_address: bool,
}

impl CallRule {
    /// The first module of `maybe_local_if_imports` that the file imports.
    pub(crate) fn maybe_local<'i>(
        &self,
        format: Format,
        imports: &'i [Imported],
    ) -> Option<&'i str> {
        self.maybe_local_if_imports.iter().find_map(|listed| {
            let listed = fold(format, listed);
            imports
                .iter()
                .find(|import| {
                    let module = fold(format, &import.module);
                    match listed.strip_suffix('*') {
                        Some(prefix) => module.starts_with(prefix),
                        None => module == listed,
                    }
                })
                .map(|import| import.module.as_str())
        })
    }
}

/// The rule that reports what the register says of `library`. Its names are
/// in the register, too many to be written in the rule.
fn library_rule(library: &Library) -> Rule {
    let language = match library.languages[0] {
        Format::JavaScript => "npm",
        Format::CSharp => "csharp",
        language => language.label(),
    }
    .to_lowercase();
    Rule {
        id: format!("library-{language}-{}", library.package),
        languages: library.languages.to_vec(),
        category: library.category,
        library: library.package.to_string(),
        modules: library
            .modules
            .iter()
            .map(|name| name.to_string())
            .collect(),
        import_is_evidence: false,
        not_in: Vec::new(),
        values: Vec::new(),
        calls: vec![CallRule {
            keyword: ["url", "uri", "host", "endpoint", "base_url", "baseURL"]
                .map(str::to_string)
                .to_vec(),
            find: Some(Find::Address),
            ..CallRule::default()
        }],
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
    /// Endings of the file names where an import of the rule shows nothing;
    /// one with a final `/` names a directory (`listers/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_in: Vec<String>,
    /// Value types of the modules: importing one of them shows nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    #[serde(default, rename = "call", skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<CallRule>,
}

/// Calls that only stub or verify what they enclose: a call written among
/// their arguments never runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stub {
    pub id: String,
    pub languages: Vec<Format>,
    /// Importing one of them, or something under it, turns the stub on.
    pub modules: Vec<String>,
    /// `when`: the call is one of the arguments. `verify()`: the call is an
    /// argument of a method called on the result.
    pub names: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    #[serde(default)]
    rule: Vec<Rule>,
    #[serde(default)]
    stub: Vec<Stub>,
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
    stubs: Vec<Stub>,
    exact: HashMap<(Format, String), Vec<Entry>>,
    prefixed: Vec<Prefixed>,
    any_receiver: HashMap<(Format, String), Vec<Entry>>,
    /// For commands named with their first word (`apt-get install`), the
    /// first entry of each command alone: the one taken when that word is
    /// computed at run time.
    heads: HashMap<(Format, String), Entry>,
    /// Full names that end with `.*`: any call under that name, such as
    /// `github.rest.*` for the client `actions/github-script` gives.
    under: Vec<(Format, String, Entry)>,
    /// The register of the libraries covered, each with a rule of its own:
    /// that of library `n` is at `first_library + n`.
    libraries: Libraries,
    first_library: usize,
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
        Format::PowerShell | Format::Sql => name.to_lowercase(),
        _ => name.to_string(),
    }
}

fn parse(text: &str) -> Result<(Vec<Rule>, Vec<Stub>), CatalogError> {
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
                .maybe_local_if_imports
                .iter()
                .any(|module| module.trim_end_matches('*').is_empty())
            {
                return fail("a maybe_local_if_imports module is empty");
            }
            if call.unless_argument.iter().any(|name| name.is_empty()) {
                return fail("an unless_argument name is empty");
            }
            if call
                .unless_set
                .iter()
                .any(|option| match option.split_once('=') {
                    Some((name, value)) => name.trim().is_empty() || value.trim().is_empty(),
                    None => option.trim().is_empty(),
                })
            {
                return fail("an unless_set option is not a name or name=value");
            }
        }
    }
    let mut seen = BTreeMap::new();
    for stub in &file.stub {
        let fail = |problem: &str| Err(CatalogError(format!("stub \"{}\": {problem}", stub.id)));
        if stub.id.trim().is_empty() {
            return Err(CatalogError("a stub has an empty id".to_string()));
        }
        if seen.insert(stub.id.as_str(), ()).is_some() {
            return fail("the id is used twice");
        }
        if stub.languages.is_empty() {
            return fail("languages is empty");
        }
        if stub.modules.is_empty()
            || stub
                .modules
                .iter()
                .any(|module| module.trim_end_matches('*').is_empty())
        {
            return fail("modules is empty");
        }
        if stub.names.is_empty() || stub.names.iter().any(|name| name.trim().is_empty()) {
            return fail("names is empty");
        }
    }
    Ok((file.rule, file.stub))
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
        let (rules, stubs) = parse(&Catalog::builtin_text()).expect("the default catalog is valid");
        Catalog::of(rules, stubs).with(Libraries::builtin())
    }

    /// This catalog with a rule for each library of the register.
    fn with(mut self, libraries: Libraries) -> Catalog {
        self.first_library = self.rules.len();
        self.rules.extend(libraries.list().iter().map(library_rule));
        self.libraries = libraries;
        self
    }

    /// The libraries whose published package was read, to report all that
    /// communicates in them.
    pub fn libraries(&self) -> &[Library] {
        self.libraries.list()
    }

    /// True when `module` belongs to a library whose rule in the register is
    /// one of `matched`.
    pub(crate) fn shown_by_library(&self, format: Format, module: &str, matched: &[usize]) -> bool {
        matched
            .iter()
            .filter_map(|rule| rule.checked_sub(self.first_library))
            .any(|library| self.libraries.brings(format, module, library))
    }

    /// A catalog holding only the rules of `text`.
    pub fn from_text(text: &str) -> Result<Catalog, CatalogError> {
        let (rules, stubs) = parse(text)?;
        Ok(Catalog::of(rules, stubs))
    }

    /// This catalog with the rules of `text` added. A rule of `text` whose
    /// `id` is already in the catalog takes the place of the old one, and of
    /// what the register says of the same modules.
    pub fn extended_with(&self, text: &str) -> Result<Catalog, CatalogError> {
        let mut rules = self.rules[..self.first_library].to_vec();
        let mut stubs = self.stubs.clone();
        let (added, added_stubs) = parse(text)?;
        let mut libraries = self.libraries.clone();
        for rule in added {
            let replaced = self.rules.iter().find(|known| known.id == rule.id);
            libraries.drop_modules(
                &rule.languages,
                replaced.map_or(&[], |known| &known.modules),
            );
            match rules.iter_mut().find(|known| known.id == rule.id) {
                Some(known) => *known = rule,
                None => rules.push(rule),
            }
        }
        for stub in added_stubs {
            match stubs.iter_mut().find(|known| known.id == stub.id) {
                Some(known) => *known = stub,
                None => stubs.push(stub),
            }
        }
        Ok(Catalog::of(rules, stubs).with(libraries))
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn stubs(&self) -> &[Stub] {
        &self.stubs
    }

    fn of(rules: Vec<Rule>, stubs: Vec<Stub>) -> Catalog {
        let mut catalog = Catalog {
            libraries: Libraries::none(),
            first_library: rules.len(),
            rules,
            stubs,
            exact: HashMap::new(),
            prefixed: Vec::new(),
            any_receiver: HashMap::new(),
            heads: HashMap::new(),
            under: Vec::new(),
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
                        if rule.modules.is_empty()
                            && let Some(prefix) = name.strip_suffix('*')
                        {
                            catalog.under.push((format, prefix.to_string(), entry));
                            continue;
                        }
                        if rule.modules.is_empty() {
                            if matches!(format, Format::Bash | Format::PowerShell)
                                && let Some((head, _)) = name.split_once(' ')
                            {
                                catalog
                                    .heads
                                    .entry((format, head.to_string()))
                                    .or_insert(entry);
                            }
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
    /// Whether `name` starts a command of the catalog in `format`
    /// (`git`, `docker`, `curl`): a program, whatever the project names so.
    pub(crate) fn knows_command(&self, format: Format, name: &str) -> bool {
        let name = fold(format, name);
        self.heads.contains_key(&(format, name.clone())) || self.exact.contains_key(&(format, name))
    }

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
        // The fakes and doubles a library ships for tests, the apply
        // configurations of client-go (builders of request bodies) and its
        // listers (readers of a local cache) reach nothing.
        if import.split(['/', '.']).any(|part| {
            matches!(
                part,
                "fake" | "fakes" | "testing" | "applyconfigurations" | "listers"
            )
        }) {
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
            rule.calls
                .iter()
                .filter(|call| !call.in_process)
                .flat_map(|call| &call.names)
                .any(|name| {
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
                    !import.type_only
                        && self.brings(rule, format, &import.module, false)
                        && !is_value(rule, format, &import.module)
                })?;
                Some((position, import))
            })
            .collect()
    }

    /// True when `call` is written among the arguments of a call that only
    /// stubs or verifies, in a file whose imports turn that stub on: it is
    /// never run.
    pub(crate) fn stubbed(&self, format: Format, call: &Call, imports: &[Imported]) -> bool {
        let join = separator(format);
        // A qualifier is nothing, or a module of the stub or a member of one.
        let qualifies = |qualifier: &str, modules: &[String]| {
            let Some(qualifier) = qualifier.strip_suffix(join) else {
                return qualifier.is_empty();
            };
            modules.iter().any(|module| {
                qualifier == module
                    || qualifier
                        .strip_prefix(module.as_str())
                        .is_some_and(|rest| rest.starts_with(join))
            })
        };
        self.stubs
            .iter()
            .filter(|stub| stub.languages.contains(&format))
            .any(|stub| {
                let modules = stub
                    .modules
                    .iter()
                    .map(|module| fold(format, module.trim_end_matches('*')))
                    .collect::<Vec<_>>();
                let on = imports.iter().any(|import| {
                    let import = fold(format, &import.module);
                    modules.iter().any(|module| {
                        import == *module
                            || import
                                .strip_prefix(module.as_str())
                                .is_some_and(|rest| rest.starts_with(join))
                    })
                });
                // `verify(mock).get(x)`: the call itself is made on the
                // result of a stub, so it reaches the mock only.
                let callee = fold(format, &call.callee);
                let on_result = stub.names.iter().any(|name| {
                    let name = fold(format, name);
                    name.ends_with("()") && {
                        let wanted = format!("{name}{join}");
                        callee
                            .match_indices(&wanted)
                            .any(|(start, _)| qualifies(&callee[..start], &modules))
                    }
                });
                on && (on_result
                    || call.enclosed_by.iter().any(|enclosing| {
                        let enclosing = fold(format, enclosing);
                        stub.names.iter().any(|name| {
                            let name = fold(format, name);
                            match name.strip_suffix("()") {
                                // The rest of the name is a call on the result.
                                Some(_) => {
                                    let wanted = format!("{name}{join}");
                                    enclosing
                                        .match_indices(&wanted)
                                        .any(|(start, _)| qualifies(&enclosing[..start], &modules))
                                }
                                None => enclosing
                                    .strip_suffix(name.as_str())
                                    .is_some_and(|qualifier| qualifies(qualifier, &modules)),
                            }
                        })
                    }))
            })
    }

    /// The libraries the calls of a file name in full, as if imported, in
    /// the languages where a full name needs no import.
    pub(crate) fn named_in_full(&self, format: Format, calls: &[Call]) -> Vec<Imported> {
        if !matches!(format, Format::Rust | Format::Java | Format::CSharp) {
            return Vec::new();
        }
        let join = separator(format);
        calls
            .iter()
            .filter(|call| {
                self.exact
                    .get(&(format, fold(format, &call.callee)))
                    .into_iter()
                    .flatten()
                    .any(|&(rule, _)| !self.rules[rule].modules.is_empty())
                    || self.libraries.of_call(format, &call.callee, &[]).is_some()
            })
            .filter_map(|call| {
                Some(Imported {
                    line: call.line,
                    module: call.callee.rsplit_once(join)?.0.to_string(),
                    type_only: false,
                })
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
        // `apt-get -y install`, `gpg --keyserver k --recv-keys`: the word
        // that says what the command does comes after options. A plain word
        // passed over may be the value of an option (`git -C dir push`) or
        // not: then the entry is inferred.
        if found.is_empty() && matches!(format, Format::Bash | Format::PowerShell) {
            let mut passed_plain = false;
            'words: for argument in call.arguments.iter().take(6) {
                let mut words = Vec::new();
                if let Some(name) = &argument.name {
                    words.push((format!("-{name}"), false));
                    words.push((format!("--{name}"), false));
                }
                if let Value::Text(text) = &argument.value {
                    words.push((text.clone(), !text.starts_with('-')));
                }
                for (word, plain) in words {
                    let key = fold(format, &format!("{callee} {word}"));
                    if let Some(entries) = self.exact.get(&(format, key)) {
                        take(Some(entries), passed_plain, &mut found);
                        break 'words;
                    }
                    passed_plain |= plain;
                }
            }
        }
        // `apt-get "${options[@]}" update` with options from elsewhere, or
        // `apt-get $action`: the word that says what the command does is
        // computed, so the command alone is taken.
        if found.is_empty()
            && matches!(format, Format::Bash | Format::PowerShell)
            && call.arguments.iter().any(|argument| {
                argument.name.is_none() && !matches!(argument.value, Value::Text(_))
            })
            && let Some(&(rule, call)) = self.heads.get(&(format, callee.clone()))
        {
            found.push(Match {
                rule,
                call,
                inferred: true,
            });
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
            for (under, prefix, &(rule, call)) in self
                .under
                .iter()
                .map(|(under, prefix, entry)| (under, prefix, entry))
            {
                if *under == format && callee.starts_with(prefix.as_str()) {
                    found.push(Match {
                        rule,
                        call,
                        inferred: false,
                    });
                }
            }
        }
        // `t.Run` of a Go test is a subtest, whatever the file imports.
        let test_framework = format == Format::Go && callee.starts_with("testing.");
        if found.is_empty() && !test_framework {
            let last = callee.rsplit(join).next().unwrap_or(&callee);
            for &(rule, call) in self
                .any_receiver
                .get(&(format, last.to_string()))
                .into_iter()
                .flatten()
            {
                // With no module, the name alone tells the library.
                let brought = self.rules[rule].modules.is_empty()
                    || imports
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
            // The name alone counts where no imported library has it.
            let imported = |found: &Match| !self.rules[found.rule].modules.is_empty();
            if found.iter().any(imported) {
                found.retain(imported);
            }
        }
        // What no rule names of a library of the register.
        if found.is_empty() {
            let sure = self.libraries.of_call(format, &callee, imports);
            let library = sure.or_else(|| {
                wildcards
                    .iter()
                    .find_map(|namespace| self.libraries.of_star(format, namespace, &callee))
                    .or_else(|| self.libraries.of_method(format, &callee, imports))
            });
            found.extend(library.map(|library| Match {
                rule: self.first_library + library,
                call: 0,
                inferred: sure.is_none(),
            }));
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
            from: None,
            enclosed_by: Vec::new(),
            arguments: Vec::new(),
        }
    }

    fn import(module: &str) -> Imported {
        Imported {
            line: 1,
            module: module.to_string(),
            type_only: false,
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
                "requests.ConnectionError",
                &[],
                &["requests"]
            )
            .is_empty()
        );
        // The use of a client made elsewhere, by its name alone.
        assert_eq!(
            ids(
                &catalog,
                Format::Python,
                "myrequests.get",
                &[],
                &["requests"]
            ),
            ["~python-requests"]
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
        // What the rules do not name, the register of the libraries does.
        assert_eq!(
            ids(
                &catalog,
                Format::Rust,
                "reqwest::Client::get()::send",
                &[],
                &[]
            ),
            ["library-rust-reqwest"]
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
                "github.com/jackc/pgx/v5.Connect().IsClosed",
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
        // One rule more, and one library of the register less.
        assert_eq!(extended.rules().len(), catalog.rules().len());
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

    /// Whether a call that is written among the arguments of `enclosed_by`
    /// is a stubbed one, in a file with these imports.
    fn stubbed(catalog: &Catalog, format: Format, enclosed_by: &[&str], imports: &[&str]) -> bool {
        let mut inner = call("client.get");
        inner.enclosed_by = enclosed_by.iter().map(|name| name.to_string()).collect();
        let imports = imports
            .iter()
            .map(|module| import(module))
            .collect::<Vec<_>>();
        catalog.stubbed(format, &inner, &imports)
    }

    #[test]
    fn a_call_among_the_arguments_of_a_mockito_stub_is_stubbed() {
        let catalog = Catalog::builtin();
        assert!(catalog.stubs().iter().any(|stub| stub.id == "java-mockito"));
        let yes = |enclosed_by: &[&str], imports: &[&str]| {
            stubbed(&catalog, Format::Java, enclosed_by, imports)
        };
        let mockito = ["org.mockito.Mockito"];
        assert!(yes(&["when"], &mockito));
        assert!(yes(&["client.get", "when"], &mockito));
        assert!(yes(&["given"], &mockito));
        assert!(yes(&["lenient().when"], &mockito));
        assert!(yes(&["verify().get"], &mockito));
        assert!(yes(&["then().should().get"], &mockito));
        assert!(yes(&["doReturn().when().get"], &mockito));
        assert!(yes(&["org.mockito.Mockito.when"], &mockito));
        assert!(yes(&["org.mockito.Mockito.verify().get"], &mockito));
        assert!(yes(
            &["org.mockito.InOrder.verify().get"],
            &["org.mockito.InOrder"]
        ));
        // Any import under the module turns the stub on.
        assert!(yes(&["when"], &["org.mockito.Mock"]));
        // The arguments of a stub's answer run for real.
        assert!(!yes(&["when().thenAnswer"], &mockito));
        assert!(!yes(&["when().thenReturn"], &mockito));
        assert!(!yes(&["then"], &mockito));
        assert!(!yes(&["then().isEqualTo"], &mockito));
        assert!(!yes(&["verify"], &mockito));
        // RestAssured is not Mockito.
        assert!(!yes(&["given().when().get"], &mockito));
        assert!(!yes(
            &["io.restassured.RestAssured.given().when().get"],
            &mockito
        ));
        assert!(!yes(&["io.restassured.RestAssured.when"], &mockito));
        // Nothing enclosing, or a file that does not import Mockito.
        assert!(!yes(&[], &mockito));
        assert!(!yes(&["when"], &["java.net.URI"]));
        assert!(!stubbed(
            &catalog,
            Format::Python,
            &["when"],
            &["org.mockito"]
        ));
    }

    #[test]
    fn a_stub_of_the_user_silences_the_calls_it_encloses() {
        let catalog = Catalog::builtin()
            .extended_with(
                r#"
                [[stub]]
                id = "acme-testing"
                languages = ["python"]
                modules = ["acme.testing"]
                names = ["stubbed"]
                "#,
            )
            .unwrap();
        assert_eq!(catalog.stubs().len(), Catalog::builtin().stubs().len() + 1);
        assert!(stubbed(
            &catalog,
            Format::Python,
            &["stubbed"],
            &["acme.testing"]
        ));
        assert!(!stubbed(&catalog, Format::Python, &["stubbed"], &["acme"]));
        // Apply configurations, like fakes, bring in nothing.
        let ids = Catalog::builtin();
        let rule = ids.rules.iter().find(|rule| rule.id == "go-saas").unwrap();
        assert!(ids.brings(rule, Format::Go, "k8s.io/client-go/kubernetes", false));
        assert!(!ids.brings(
            rule,
            Format::Go,
            "k8s.io/client-go/applyconfigurations/core/v1",
            false
        ));
        assert!(!stubbed(
            &catalog,
            Format::Python,
            &["other"],
            &["acme.testing"]
        ));
        // The same id takes the place of the old stub.
        let replaced = catalog
            .extended_with(
                "[[stub]]\nid = \"java-mockito\"\nlanguages = [\"java\"]\nmodules = [\"org.mockito\"]\nnames = [\"only\"]\n",
            )
            .unwrap();
        assert_eq!(replaced.stubs().len(), catalog.stubs().len());
        assert!(!stubbed(
            &replaced,
            Format::Java,
            &["when"],
            &["org.mockito"]
        ));
        assert!(stubbed(
            &replaced,
            Format::Java,
            &["only"],
            &["org.mockito"]
        ));
    }

    #[test]
    fn the_fields_about_addresses_parse_and_survive_printing() {
        let catalog = Catalog::builtin();
        let rule = |field: &str| {
            format!(
                "[[rule]]\nid = \"x-y\"\nlanguages = [\"java\"]\ncategory = \"socket\"\nlibrary = \"y\"\nmodules = [\"m\"]\ncall = [{{ names = [\"A\"], argument = 0, {field} }}]\n"
            )
        };
        let used = catalog
            .extended_with(&rule(
                "min_arguments = 2, unless_wildcard = true, construction_if_address = true",
            ))
            .unwrap();
        let call = &used.rules().iter().find(|r| r.id == "x-y").unwrap().calls[0];
        assert_eq!(call.min_arguments, Some(2));
        assert!(call.unless_wildcard && call.construction_if_address);
        assert!(catalog.extended_with(&rule("min_argument = 2")).is_err());
        let used = catalog
            .extended_with(&rule(
                "unless_set = [\"connect=false\", \"sourcepath\"], unless_argument = [\"Inner\"]",
            ))
            .unwrap();
        let call = &used.rules().iter().find(|r| r.id == "x-y").unwrap().calls[0];
        assert_eq!(call.unless_set, ["connect=false", "sourcepath"]);
        assert_eq!(call.unless_argument, ["Inner"]);
        for wrong in [
            "unless_set = [\" \"]",
            "unless_set = [\"=false\"]",
            "unless_set = [\"connect=\"]",
            "unless_argument = [\"\"]",
        ] {
            assert!(catalog.extended_with(&rule(wrong)).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_stub_with_a_mistake_is_refused() {
        let catalog = Catalog::builtin();
        let error = |text: &str| catalog.extended_with(text).unwrap_err().to_string();
        let stub = |id: &str, modules: &str, names: &str| {
            format!(
                "[[stub]]\nid = \"{id}\"\nlanguages = [\"java\"]\nmodules = {modules}\nnames = {names}\n"
            )
        };
        assert_eq!(
            error(&stub("x", "[\"m\"]", "[]")),
            "stub \"x\": names is empty"
        );
        assert_eq!(
            error(&stub("x", "[]", "[\"n\"]")),
            "stub \"x\": modules is empty"
        );
        assert_eq!(
            error(&stub(" ", "[\"m\"]", "[\"n\"]")),
            "a stub has an empty id"
        );
        let one = stub("x", "[\"m\"]", "[\"n\"]");
        assert_eq!(
            error(&format!("{one}\n{one}")),
            "stub \"x\": the id is used twice"
        );
    }

    #[test]
    fn an_import_naming_only_an_in_process_name_is_not_evidence() {
        let catalog = Catalog::builtin();
        let brought = |format: Format, module: &str| {
            catalog
                .imported(format, &[import(module)], &[])
                .into_iter()
                .map(|(rule, _)| catalog.rules[rule].id.clone())
                .collect::<Vec<_>>()
        };
        assert!(brought(Format::Rust, "sqlx::SqlitePool").is_empty());
        assert_eq!(brought(Format::Rust, "sqlx::PgPool"), ["rust-sqlx"]);
        assert_eq!(
            brought(Format::CSharp, "Microsoft.EntityFrameworkCore"),
            ["csharp-entity-framework"]
        );
        assert!(brought(Format::Python, "sqlite3").is_empty());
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
