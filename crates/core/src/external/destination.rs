//! Where a recognised call goes: which of its arguments names the
//! destination, and how much of it the file tells.

use serde::{Deserialize, Serialize};

use super::catalog::{CallRule, Find};
use crate::shared::redact::redact;
use crate::syntax::{Argument, Call, Value};

/// A destination longer than this is cut: a whole script passed to a shell
/// is not a destination anyone reads.
const MAX_LENGTH: usize = 300;

/// How much of a destination is known without running the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestinationState {
    /// Written in full.
    Resolved,
    /// Only its beginning is written; the rest is computed at run time.
    Partial,
    /// Computed at run time, or not given where the rule looks for it.
    Unresolved,
}

impl DestinationState {
    pub fn name(self) -> &'static str {
        match self {
            DestinationState::Resolved => "resolved",
            DestinationState::Partial => "partial",
            DestinationState::Unresolved => "unresolved",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Destination {
    /// Already redacted.
    pub text: Option<String>,
    pub state: DestinationState,
    /// True when a constant of the file was followed to get the text.
    pub inferred: bool,
    /// The environment variable or configuration key the value is read from.
    pub key: Option<String>,
}

impl Destination {
    fn unresolved() -> Destination {
        Destination {
            text: None,
            state: DestinationState::Unresolved,
            inferred: false,
            key: None,
        }
    }
}

/// Redacts and cuts a destination text.
pub(crate) fn tidy(text: &str) -> String {
    let text = redact(text.trim());
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= MAX_LENGTH {
        return text;
    }
    let mut cut = text.chars().take(MAX_LENGTH).collect::<String>();
    cut.push('…');
    cut
}

/// True when a connection string names an engine that runs inside the
/// program: SQLite, or H2, HSQLDB and Derby in memory or on a file. Their
/// URLs have no `//` before the options, which is how a server shows.
/// Case is ignored.
pub(crate) fn embedded(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    if text.starts_with("jdbc:sqlite:")
        || text.starts_with("sqlite:")
        || text.starts_with("sqlite+")
    {
        return true;
    }
    if let Some(rest) = ["jdbc:h2:", "jdbc:hsqldb:", "jdbc:derby:"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
    {
        // What follows the first `;` is options, and an option may hold a URL.
        let options = rest.split(';').next().unwrap_or_default();
        if !options.is_empty() && !options.contains("//") {
            return true;
        }
    }
    // A URI file name of SQLite or DuckDB: a file of this machine.
    text.starts_with("file:") || text.contains(":memory:") || text.contains("mode=memory")
}

/// What a value tells about the destination.
pub(crate) fn of_value(value: &Value, inferred: bool) -> Destination {
    match value {
        Value::Text(text) if !text.trim().is_empty() => Destination {
            text: Some(tidy(text)),
            state: DestinationState::Resolved,
            inferred,
            key: None,
        },
        Value::Prefix(text) if !text.trim().is_empty() => Destination {
            text: Some(tidy(text)),
            state: DestinationState::Partial,
            inferred,
            key: None,
        },
        Value::Environment(key) => Destination {
            key: Some(key.clone()),
            ..Destination::unresolved()
        },
        _ => Destination::unresolved(),
    }
}

fn written(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) | Value::Prefix(text) => Some(text),
        _ => None,
    }
}

/// True for `host:path`, `user@host:path`, a URL or a `\\server\share`.
fn is_remote(word: &str) -> bool {
    if word.contains("://") || word.starts_with("\\\\") || word.starts_with("//") {
        return true;
    }
    match word.split_once(':') {
        // `C:\path` is a drive, not a host.
        Some((host, _)) => host.len() > 1 && !host.contains(['/', '\\']),
        None => false,
    }
}

/// True for a value that names the machine itself: `localhost`, `.`,
/// `127.0.0.1`, `::1` and `$env:COMPUTERNAME`, in any case. A start of a
/// text, a variable or a value the file does not tell is not this machine.
fn this_machine(value: &Value) -> bool {
    match value {
        Value::Text(text) => {
            let text = text.trim();
            [".", "localhost", "127.0.0.1", "::1"]
                .iter()
                .any(|name| text.eq_ignore_ascii_case(name))
        }
        Value::Environment(key) => key == "COMPUTERNAME",
        _ => false,
    }
}

/// True for a path written on this machine: a drive (`C:`, `TestDrive:`,
/// `HKLM:`), a relative or rooted path. A UNC path, `//host`, a URL, a
/// `host:path` or an empty text is not. A provider path is told by what
/// follows its `::`.
pub(crate) fn local(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.contains("://") || text.starts_with("\\\\") || text.starts_with("//")
    {
        return false;
    }
    if let Some((_, path)) = text.split_once("::") {
        return local(path);
    }
    match text.split_once(':') {
        Some((drive, _)) => has_name(drive),
        None => true,
    }
}

/// True for a path written from a root or from the current folder: `/x`,
/// `./x`, `../x`, `.\x`, `..\x` or `C:/x`. It is narrower than `local()`,
/// which accepts any text without a colon and `host:port`, and so would drop
/// host names; here `//host`, a UNC path, `api.x` and `db:5432` are not paths.
pub(crate) fn bare_path(text: &str) -> bool {
    let text = text.trim();
    if text.starts_with("//") || text.starts_with("\\\\") || !local(text) {
        return false;
    }
    let mut characters = text.chars();
    match (characters.next(), characters.next(), characters.next()) {
        (Some('/'), _, _) => true,
        (Some('.'), Some('/' | '\\'), _) => true,
        (Some('.'), Some('.'), Some('/' | '\\')) => true,
        (Some(drive), Some(':'), Some('/' | '\\')) => drive.is_ascii_alphabetic(),
        _ => false,
    }
}

/// The IP address written as the whole destination, brackets allowed. It is
/// only parsed: nothing is resolved or connected.
fn address(text: &str) -> Option<std::net::IpAddr> {
    let text = text.trim();
    let text = text
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(text);
    text.parse().ok()
}

/// True when the destination is written in full as an IP literal.
pub(crate) fn is_address(destination: &Destination) -> bool {
    destination.state == DestinationState::Resolved
        && destination.text.as_deref().and_then(address).is_some()
}

/// True when the destination is written in full as the wildcard address
/// (0.0.0.0 or ::): a listening address, not a peer.
pub(crate) fn is_wildcard(destination: &Destination) -> bool {
    destination.state == DestinationState::Resolved
        && destination
            .text
            .as_deref()
            .and_then(address)
            .is_some_and(|address| address.is_unspecified())
}

/// True for the `Name` of `Name:`: letters, digits and `_` only.
fn has_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// True when the destination is a local path that is written. A start of a
/// path counts only when it already has a drive: the rest could still make
/// a UNC path or a host.
pub(crate) fn is_local_root(destination: &Destination) -> bool {
    let Some(text) = destination.text.as_deref() else {
        return false;
    };
    match destination.state {
        DestinationState::Resolved => local(text),
        DestinationState::Partial => {
            text.split_once(':')
                .is_some_and(|(drive, _)| has_name(drive))
                && local(text)
        }
        DestinationState::Unresolved => false,
    }
}

/// The destination of `call` according to `rule`, or `None` when the rule
/// looks for a remote path and the command names only local ones.
///
/// `ignore_case` is set for the languages whose argument names ignore it.
/// `skip_first` is set when the rule matched on the command and its first
/// word, which is then not an argument.
pub(crate) fn of_call(
    call: &Call,
    rule: &CallRule,
    ignore_case: bool,
    skip_first: bool,
) -> Option<Destination> {
    let same = |left: &str, right: &str| {
        if ignore_case {
            left.eq_ignore_ascii_case(right)
        } else {
            left == right
        }
    };
    let known = |argument: &&Argument| argument.value != Value::Unknown;
    let found = |argument: &Argument| Some(of_value(&argument.value, argument.inferred));
    // `Get-Process -ComputerName localhost` works on the machine itself, so
    // for such an entry a value that names this machine is not given.
    let given = |argument: &&Argument| !rule.require_keyword || !this_machine(&argument.value);
    let skipped = usize::from(skip_first);
    let named = |keyword: &String| {
        call.arguments
            .iter()
            .filter(|argument| {
                argument
                    .name
                    .as_deref()
                    .is_some_and(|name| same(name, keyword))
            })
            .filter(given)
            .collect::<Vec<_>>()
    };
    let positional = |position: usize| {
        call.arguments
            .iter()
            .filter(|argument| argument.name.is_none())
            .nth(position + skipped)
            .filter(given)
    };

    // `Get-Process` reaches another machine only with `-ComputerName`.
    if rule.require_keyword
        && !rule
            .keyword
            .iter()
            .any(|keyword| !named(keyword).is_empty())
        && !rule
            .argument
            .is_some_and(|position| positional(position).is_some())
    {
        return None;
    }

    for keyword in &rule.keyword {
        if let Some(argument) = named(keyword).into_iter().find(known) {
            return found(argument);
        }
    }

    if let Some(position) = rule.argument {
        let positional = positional(position).filter(known);
        if let Some(argument) = positional {
            return found(argument);
        }
    }

    let Some(find) = rule.find else {
        return Some(Destination::unresolved());
    };
    // The words that are not the value of an option.
    let takes_value = |name: &str| rule.options.iter().any(|option| option == name);
    let words = call
        .arguments
        .iter()
        .filter(|argument| {
            argument
                .name
                .as_deref()
                .is_none_or(|name| !takes_value(name))
        })
        .skip(skipped)
        .filter(known)
        .collect::<Vec<_>>();
    let first_with = |test: &dyn Fn(&str) -> bool| {
        words
            .iter()
            .find(|argument| written(&argument.value).is_some_and(test))
            .copied()
    };
    let chosen = match find {
        Find::Url => first_with(&|word| word.contains("://")).or(words.first().copied()),
        Find::Address => first_with(&|word| word.contains("://")),
        Find::Host => first_with(&|word| word.contains('@')).or(words.first().copied()),
        Find::Remote => {
            let remote = first_with(&is_remote);
            let all_written = call
                .arguments
                .iter()
                .all(|argument| matches!(argument.value, Value::Text(_)));
            if remote.is_none() && all_written {
                return None;
            }
            remote
        }
    };
    Some(
        chosen
            .and_then(found)
            .unwrap_or_else(Destination::unresolved),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_engines_are_told_by_the_connection_string() {
        for text in [
            "jdbc:h2:mem:test",
            "jdbc:h2:file:./db",
            "jdbc:h2:~/db",
            "JDBC:H2:MEM:test",
            "jdbc:hsqldb:mem:x",
            "jdbc:derby:memory:db;create=true",
            "jdbc:sqlite:app.db",
            "sqlite:///app.db",
            "sqlite+aiosqlite:///x",
            ":memory:",
            "file::memory:?cache=shared",
            "Data Source=:memory:",
            "jdbc:h2:mem:x;INIT=RUNSCRIPT FROM 'http://s/x.sql'",
        ] {
            assert!(embedded(text), "{text}");
        }
        for text in [
            "jdbc:h2:tcp://h/db",
            "jdbc:h2:ssl://h/db",
            "jdbc:hsqldb:hsql://h/db",
            "jdbc:derby://h:1527/db",
            "jdbc:h2:",
            "jdbc:hsqldb:",
            "jdbc:derby:",
            "jdbc:postgresql://h/db",
            "sqlitecloud://h",
            "libsql://h",
        ] {
            assert!(!embedded(text), "{text}");
        }
    }

    fn text(name: Option<&str>, value: &str) -> Argument {
        Argument {
            name: name.map(str::to_string),
            value: Value::Text(value.to_string()),
            inferred: false,
        }
    }

    fn call(arguments: Vec<Argument>) -> Call {
        Call {
            line: 1,
            callee: "x".to_string(),
            inferred: false,
            from: None,
            enclosed_by: Vec::new(),
            arguments,
        }
    }

    fn rule(
        argument: Option<usize>,
        keyword: &[&str],
        find: Option<Find>,
        options: &[&str],
    ) -> CallRule {
        CallRule {
            names: vec!["x".to_string()],
            argument,
            keyword: keyword.iter().map(|name| name.to_string()).collect(),
            find,
            options: options.iter().map(|name| name.to_string()).collect(),
            any_receiver: false,
            construction: false,
            require_keyword: false,
            except: Vec::new(),
            maybe_local_if_imports: Vec::new(),
            unless_argument: Vec::new(),
            unless_set: Vec::new(),
            in_process: false,
            unless_local: false,
            min_arguments: None,
            unless_wildcard: false,
            construction_if_address: false,
        }
    }

    fn valued(name: Option<&str>, value: Value) -> Argument {
        Argument {
            name: name.map(str::to_string),
            value,
            inferred: false,
        }
    }

    #[test]
    fn this_machine_is_told_by_its_names() {
        for name in [
            "localhost",
            "LocalHost",
            " LOCALHOST ",
            ".",
            "127.0.0.1",
            "::1",
        ] {
            assert!(this_machine(&Value::Text(name.to_string())), "{name}");
        }
        assert!(this_machine(&Value::Environment(
            "COMPUTERNAME".to_string()
        )));
        for value in [
            Value::Environment("computername".to_string()),
            Value::Environment("HOSTNAME".to_string()),
            Value::Text("srv01".to_string()),
            Value::Text("localhost.example.com".to_string()),
            Value::Prefix("localhost".to_string()),
            Value::Unknown,
        ] {
            assert!(!this_machine(&value), "{value:?}");
        }
    }

    #[test]
    fn a_path_written_on_this_machine_is_local() {
        for path in [
            "C:/x",
            "C:\\x",
            "TestDrive:",
            "TestDrive:\\data",
            "HKLM:/x",
            "Env:",
            "data/x",
            "data\\archive",
            "/mnt/data",
            "~",
            ".",
            "Registry::HKEY_USERS",
        ] {
            assert!(local(path), "{path}");
        }
        for path in [
            "\\\\srv\\share",
            "//host/share",
            "https://h/x",
            "user@host:path",
            "host.example.com:path",
            "FileSystem::\\\\srv\\share",
            "Microsoft.PowerShell.Core\\FileSystem::\\\\srv\\share",
            "",
            "  ",
        ] {
            assert!(!local(path), "{path}");
        }
    }

    #[test]
    fn a_start_of_a_path_is_local_only_with_its_drive() {
        let partial = |text: &str| Destination {
            text: Some(text.to_string()),
            state: DestinationState::Partial,
            inferred: false,
            key: None,
        };
        assert!(is_local_root(&partial("C:\\data\\")));
        assert!(!is_local_root(&partial("data/")));
        assert!(!is_local_root(&partial("\\\\")));
        assert!(!is_local_root(&Destination::unresolved()));
    }

    fn written(text: &str) -> Destination {
        Destination {
            text: Some(text.to_string()),
            state: DestinationState::Resolved,
            inferred: false,
            key: None,
        }
    }

    #[test]
    fn a_bare_path_is_not_a_host() {
        for path in [
            "/nested/path",
            "./a",
            "../a",
            ".\\a",
            "C:/x",
            "C:\\x",
            "d:\\y",
        ] {
            assert!(bare_path(path), "{path}");
        }
        for other in [
            "//host/x",
            "\\\\host\\share",
            "api.x",
            "db:5432",
            "localhost:8080",
            "https://x",
            "C:x",
            "",
        ] {
            assert!(!bare_path(other), "{other}");
        }
    }

    #[test]
    fn an_ip_literal_and_the_wildcard_are_told_apart() {
        for text in ["10.0.0.5", "::1", "[::1]", "0.0.0.0"] {
            assert!(is_address(&written(text)), "{text}");
        }
        assert!(!is_address(&written("db.internal")));
        for text in ["0.0.0.0", "::", "[::]"] {
            assert!(is_wildcard(&written(text)), "{text}");
        }
        assert!(!is_wildcard(&written("10.0.0.5")));
        let mut partial = written("0.0.0.0");
        partial.state = DestinationState::Partial;
        assert!(!is_wildcard(&partial) && !is_address(&partial));
    }

    fn remote_only(argument: Option<usize>) -> CallRule {
        CallRule {
            require_keyword: true,
            ..rule(argument, &["computername"], None, &[])
        }
    }

    #[test]
    fn a_keyword_naming_this_machine_is_not_given() {
        let rule = remote_only(None);
        let named = |value: Value| call(vec![valued(Some("computername"), value)]);
        assert_eq!(
            of_call(&named(Value::Text("localhost".into())), &rule, true, false),
            None
        );
        assert_eq!(of_call(&call(Vec::new()), &rule, true, false), None);
        assert_eq!(
            resolved(&named(Value::Text("srv01".into())), &rule).as_deref(),
            Some("srv01")
        );
        // What the file does not tell, and a variable, may be another machine.
        for value in [Value::Unknown, Value::Environment("computername".into())] {
            let destination = of_call(&named(value), &rule, true, false).unwrap();
            assert_eq!(destination.state, DestinationState::Unresolved);
        }
        assert_eq!(
            of_call(
                &named(Value::Environment("COMPUTERNAME".into())),
                &rule,
                true,
                false
            ),
            None
        );
        // The first value that counts.
        let list = call(vec![
            valued(Some("computername"), Value::Text("localhost".into())),
            valued(Some("computername"), Value::Text("srv01".into())),
        ]);
        assert_eq!(resolved(&list, &rule).as_deref(), Some("srv01"));
    }

    #[test]
    fn a_positional_name_counts_when_the_rule_gives_its_place() {
        let rule = remote_only(Some(0));
        let positional = |value: &str| call(vec![valued(None, Value::Text(value.into()))]);
        assert_eq!(
            resolved(&positional("srv02"), &rule).as_deref(),
            Some("srv02")
        );
        assert_eq!(of_call(&positional("localhost"), &rule, true, false), None);
        // The first word belongs to the name: the argument is the second.
        let shifted = call(vec![
            valued(None, Value::Text("first".into())),
            valued(None, Value::Text("srv03".into())),
        ]);
        assert_eq!(
            of_call(&shifted, &rule, true, true)
                .and_then(|found| found.text)
                .as_deref(),
            Some("srv03")
        );
        assert_eq!(of_call(&shifted, &remote_only(None), true, true), None);
    }

    fn resolved(call: &Call, rule: &CallRule) -> Option<String> {
        of_call(call, rule, false, false).and_then(|destination| destination.text)
    }

    #[test]
    fn a_named_argument_wins_over_a_position() {
        let call = call(vec![
            text(None, "GET"),
            text(Some("url"), "https://a.example/"),
        ]);
        assert_eq!(
            resolved(&call, &rule(Some(0), &["url"], None, &[])).as_deref(),
            Some("https://a.example/")
        );
        assert_eq!(
            resolved(&call, &rule(Some(0), &[], None, &[])).as_deref(),
            Some("GET")
        );
    }

    #[test]
    fn what_the_file_does_not_tell_is_unresolved() {
        let unknown = Argument {
            name: None,
            value: Value::Unknown,
            inferred: false,
        };
        let destination = of_call(
            &call(vec![unknown]),
            &rule(Some(0), &[], None, &[]),
            false,
            false,
        )
        .unwrap();
        assert_eq!(destination.state, DestinationState::Unresolved);
        assert_eq!(destination.text, None);

        let prefix = Argument {
            name: None,
            value: Value::Prefix("https://a.example/items/".to_string()),
            inferred: true,
        };
        let destination = of_call(
            &call(vec![prefix]),
            &rule(Some(0), &[], None, &[]),
            false,
            false,
        )
        .unwrap();
        assert_eq!(destination.state, DestinationState::Partial);
        assert_eq!(
            destination.text.as_deref(),
            Some("https://a.example/items/")
        );
        assert!(destination.inferred);

        let variable = Argument {
            name: None,
            value: Value::Environment("API_URL".to_string()),
            inferred: false,
        };
        let destination = of_call(
            &call(vec![variable]),
            &rule(Some(0), &[], None, &[]),
            false,
            false,
        )
        .unwrap();
        assert_eq!(destination.state, DestinationState::Unresolved);
        assert_eq!(destination.key.as_deref(), Some("API_URL"));
    }

    #[test]
    fn secrets_never_reach_a_destination() {
        let call = call(vec![text(
            None,
            "postgres://app:hunter2@db.internal/orders",
        )]);
        assert_eq!(
            resolved(&call, &rule(Some(0), &[], None, &[])).as_deref(),
            Some("postgres://app:***@db.internal/orders")
        );
    }

    #[test]
    fn the_destination_of_a_command_is_found_among_its_words() {
        // curl -s -X POST https://a.example/ : -s takes no value, -X does.
        let curl = call(vec![
            text(Some("X"), "POST"),
            text(Some("s"), "https://a.example/"),
        ]);
        assert_eq!(
            resolved(&curl, &rule(None, &[], Some(Find::Url), &["X"])).as_deref(),
            Some("https://a.example/")
        );
        // ssh -i key -p 22 host uptime
        let ssh = call(vec![
            text(Some("i"), "key"),
            text(Some("p"), "22"),
            text(None, "host.internal"),
            text(None, "uptime"),
        ]);
        assert_eq!(
            resolved(&ssh, &rule(None, &[], Some(Find::Host), &["i", "p"])).as_deref(),
            Some("host.internal")
        );
        // git clone <url>: "clone" is part of the name.
        let git = call(vec![
            text(None, "clone"),
            text(None, "git@host:org/repo.git"),
        ]);
        let destination =
            of_call(&git, &rule(None, &[], Some(Find::Url), &[]), false, true).unwrap();
        assert_eq!(destination.text.as_deref(), Some("git@host:org/repo.git"));
    }

    #[test]
    fn a_copy_between_local_paths_is_not_a_transfer() {
        let remote = rule(None, &[], Some(Find::Remote), &[]);
        let local = call(vec![text(Some("a"), "src/"), text(None, "C:\\backup")]);
        assert_eq!(of_call(&local, &remote, false, false), None);

        let away = call(vec![
            text(None, "build/"),
            text(None, "deploy@host.internal:/srv/app"),
        ]);
        assert_eq!(
            resolved(&away, &remote).as_deref(),
            Some("deploy@host.internal:/srv/app")
        );

        // A path held in a variable may be remote: reported, unresolved.
        let variable = Argument {
            name: None,
            value: Value::Environment("TARGET".to_string()),
            inferred: false,
        };
        let unknown = call(vec![text(None, "build/"), variable]);
        let destination = of_call(&unknown, &remote, false, false).unwrap();
        assert_eq!(destination.state, DestinationState::Unresolved);
    }

    #[test]
    fn a_long_destination_is_cut() {
        let long = "x".repeat(1000);
        let call = call(vec![text(None, &long)]);
        let cut = resolved(&call, &rule(Some(0), &[], None, &[])).unwrap();
        assert_eq!(cut.chars().count(), MAX_LENGTH + 1);
        assert!(cut.ends_with('…'));
    }
}
