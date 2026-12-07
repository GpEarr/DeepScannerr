//! Where a recognised call goes: which of its arguments names the
//! destination, and how much of it the file tells.

use serde::{Deserialize, Serialize};

use super::catalog::{CallRule, Find};
use super::redact::redact;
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
    text.contains(":memory:") || text.contains("mode=memory")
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

    // `Get-Process` reaches another machine only with `-ComputerName`.
    let given = |keyword: &String| {
        call.arguments.iter().any(|argument| {
            argument
                .name
                .as_deref()
                .is_some_and(|name| same(name, keyword))
        })
    };
    if rule.require_keyword && !rule.keyword.iter().any(given) {
        return None;
    }

    for keyword in &rule.keyword {
        let named = call
            .arguments
            .iter()
            .filter(|argument| {
                argument
                    .name
                    .as_deref()
                    .is_some_and(|name| same(name, keyword))
            })
            .find(known);
        if let Some(argument) = named {
            return found(argument);
        }
    }

    let skipped = usize::from(skip_first);
    if let Some(position) = rule.argument {
        let positional = call
            .arguments
            .iter()
            .filter(|argument| argument.name.is_none())
            .nth(position + skipped)
            .filter(known);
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
            unless_imports: Vec::new(),
            in_process: false,
        }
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
