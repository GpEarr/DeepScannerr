//! Destinations written in configuration files: URLs, connection strings and
//! host names, with the key each one is set under.
//!
//! The files are read line by line, whatever their format: a destination is
//! recognised by its own shape, and the line gives its position. JSON and
//! .NET `.config` files are also read as a whole, to know the full name of
//! each key (`ConnectionStrings:Default`), which is how code asks for it.

use super::catalog::Category;
use super::destination::embedded;

/// A value of a configuration file that names a destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub line: u32,
    pub category: Category,
    /// `url`, `connection-string`, `host`, `image` or `ansible`.
    pub shape: &'static str,
    pub key: String,
    /// Not yet redacted.
    pub value: String,
    /// True when the value holds a placeholder filled in elsewhere.
    pub partial: bool,
    /// Why the value may not be a destination, when that is not certain.
    pub note: Option<&'static str>,
}

/// A key and its value, kept to resolve what code reads by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Setting {
    pub line: u32,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Default)]
pub(crate) struct Read {
    pub found: Vec<Found>,
    pub settings: Vec<Setting>,
}

/// Hosts that only name a format: an XML namespace is not a destination.
const SCHEMA_HOSTS: [&str; 14] = [
    "www.w3.org",
    "schemas.microsoft.com",
    "schemas.xmlsoap.org",
    "schemas.openxmlformats.org",
    "json-schema.org",
    "json.schemastore.org",
    "xmlns.jcp.org",
    "java.sun.com",
    "maven.apache.org",
    "schemas.android.com",
    "www.springframework.org",
    "purl.org",
    "www.omg.org",
    "tempuri.org",
];

/// Schemes that name something on this machine: none of them has a category.
const LOCAL_SCHEMES: [&str; 4] = ["file", "jar", "classpath", "data"];

/// True when the written destination has a scheme that stays on the machine.
/// `jar:` stays only when the URL it wraps does; an unknown scheme does not.
pub(crate) fn stays_on_machine(text: &str) -> bool {
    let text = text.trim();
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    let written = !scheme.is_empty()
        && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '.' | '-')
        });
    if !written {
        return false;
    }
    if scheme == "jar" {
        let inner = rest.split_once(':').map(|(inner, _)| inner);
        return match inner {
            Some(inner) => category_of_scheme(inner).is_none() && stays_on_machine(rest),
            None => false,
        };
    }
    if scheme == "file" {
        // Backslashes read as slashes on Windows, so they name a host too.
        let rest = rest.replace('\\', "/");
        if let Some(after) = rest.strip_prefix("//") {
            // A file URL with a host reaches out: a UNC share, or FTP in Java.
            let authority = after.split('/').next().unwrap_or("");
            return if authority.is_empty() {
                !after.starts_with("//")
            } else {
                authority.eq_ignore_ascii_case("localhost")
            };
        }
    }
    LOCAL_SCHEMES.contains(&scheme.as_str())
}

/// The category of what a URL scheme reaches, or `None` for schemes that
/// stay on the machine or name no destination.
pub(crate) fn category_of_scheme(scheme: &str) -> Option<Category> {
    let scheme = scheme.to_ascii_lowercase();
    if scheme.starts_with("jdbc:") {
        return Some(Category::Database);
    }
    Some(match scheme.as_str() {
        "http" | "https" => Category::Http,
        "ws" | "wss" | "tcp" | "udp" | "tls" | "ssl" | "unix" => Category::Socket,
        "postgres"
        | "postgresql"
        | "mysql"
        | "mariadb"
        | "mongodb"
        | "mongodb+srv"
        | "redis"
        | "rediss"
        | "sqlserver"
        | "mssql"
        | "oracle"
        | "cassandra"
        | "clickhouse"
        | "couchbase"
        | "neo4j"
        | "bolt"
        | "memcached"
        | "etcd"
        | "influxdb"
        | "cockroachdb"
        | "db2"
        | "odbc"
        | "postgresql+psycopg2"
        | "postgresql+asyncpg"
        | "mysql+pymysql"
        | "mssql+pyodbc"
        | "oracle+cx_oracle"
        | "elasticsearch"
        | "opensearch" => Category::Database,
        "amqp" | "amqps" | "kafka" | "nats" | "mqtt" | "mqtts" | "sb" | "pulsar" | "pulsar+ssl"
        | "activemq" | "stomp" | "sqs" | "failover" | "nsq" | "zmq" => Category::Queue,
        "ftp" | "ftps" | "sftp" | "ssh" | "scp" | "smb" | "cifs" | "nfs" | "git" | "svn"
        | "git+ssh" | "git+https" | "rsync" | "webdav" | "davs" => Category::FileTransfer,
        "smtp" | "smtps" | "imap" | "imaps" | "pop3" | "pop3s" | "mailto" => Category::Mail,
        "grpc" | "grpcs" | "dns" | "ldap" | "ldaps" | "rmi" | "iiop" | "thrift" | "jnp" | "t3"
        | "t3s" | "net.tcp" | "net.pipe" | "soap.tcp" => Category::Rpc,
        "s3" | "s3a" | "s3n" | "gs" | "abfs" | "abfss" | "wasb" | "wasbs" | "adl" | "az"
        | "azure" | "gcs" | "oss" | "docker" | "oci" => Category::Cloud,
        _ => return None,
    })
}

fn ends_url(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '"' | '\'' | '<' | '>' | '`' | '|' | '\\' | '”' | '’' | '»'
        )
}

/// Cuts a value at the first placeholder, and says whether it had one.
pub(crate) fn before_placeholder(value: &str) -> (&str, bool) {
    let cut = ["${", "{{", "$(", "#{", "%(", "{0}", "<"]
        .iter()
        .filter_map(|mark| value.find(mark))
        .min();
    match cut {
        Some(position) => (&value[..position], true),
        None => (value, false),
    }
}

/// The URLs of a line, each with its category and where it starts.
pub(super) fn urls(line: &str) -> Vec<(Category, String, bool, usize)> {
    let mut found = Vec::new();
    let mut searched = 0;
    while let Some(position) = line[searched..].find("://") {
        let separator = searched + position;
        searched = separator + 3;
        let scheme_start = line[..separator]
            .rfind(|character: char| {
                !(character.is_ascii_alphanumeric() || matches!(character, '+' | '.' | '-'))
            })
            // After the character found, whatever its width: `“https://`.
            .map(|position| position + line[position..].chars().next().map_or(1, char::len_utf8))
            .unwrap_or(0);
        let mut start = scheme_start;
        // jdbc:postgresql://host/db
        if line[..scheme_start].ends_with("jdbc:") {
            start -= "jdbc:".len();
        }
        let scheme = &line[start..separator];
        if !scheme.starts_with(|first: char| first.is_ascii_alphabetic()) {
            continue;
        }
        let Some(category) = category_of_scheme(scheme) else {
            continue;
        };
        let end = line[searched..]
            .find(ends_url)
            .map(|end| searched + end)
            .unwrap_or(line.len());
        let url = line[start..end].trim_end_matches(['.', ',', ';', ')', ']', '}']);
        searched = end;
        let (url, partial) = before_placeholder(url);
        let authority = url[separator - start + 3..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        let host = authority.rsplit('@').next().unwrap_or(authority);
        let host = host.split(':').next().unwrap_or(host);
        if SCHEMA_HOSTS.contains(&host.to_ascii_lowercase().as_str()) {
            continue;
        }
        if host.is_empty() && !partial {
            continue;
        }
        found.push((category, url.to_string(), partial, start));
    }
    // jdbc:oracle:thin:@host:1521:sid has no `://`.
    let mut searched = 0;
    while let Some(position) = line[searched..].find("jdbc:") {
        let start = searched + position;
        let end = line[start..]
            .find(ends_url)
            .map(|end| start + end)
            .unwrap_or(line.len());
        searched = end;
        let url = line[start..end].trim_end_matches(['.', ',', ';', ')']);
        if url.contains("://") || url.len() <= "jdbc:".len() {
            continue;
        }
        let (url, partial) = before_placeholder(url);
        found.push((Category::Database, url.to_string(), partial, start));
    }
    found
}

/// True for `Server=db;Database=app;…`: several `key=value` pairs joined by
/// `;`, one of which names where to connect.
fn is_connection_string(value: &str) -> bool {
    let pairs = value
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, _)| key.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    const PLACES: [&str; 14] = [
        "server",
        "data source",
        "datasource",
        "host",
        "hostname",
        "addr",
        "address",
        "endpoint",
        "accountname",
        "network address",
        "dsn",
        "uri",
        "url",
        "provider",
    ];
    pairs.len() >= 2 && pairs.iter().any(|key| PLACES.contains(&key.as_str()))
}

fn category_of_connection_string(value: &str) -> Category {
    let value = value.to_ascii_lowercase();
    if value.contains("sb://")
        || value.contains("sharedaccesskeyname")
        || value.contains("servicebus")
    {
        Category::Queue
    } else if value.contains("accountname=") || value.contains("core.windows.net") {
        Category::Cloud
    } else if value.contains("smtp") {
        Category::Mail
    } else {
        Category::Database
    }
}

/// The category a key gives to a bare host name, or `None` when the key
/// does not name a place.
fn category_of_host_key(key: &str) -> Option<Category> {
    let key = key.to_ascii_lowercase();
    let last = key
        .rsplit(['.', '_', '-', ':'])
        .next()
        .unwrap_or(key.as_str());
    const PLACES: [&str; 14] = [
        "host", "hostname", "server", "servers", "endpoint", "broker", "brokers", "addr",
        "address", "url", "uri", "dsn", "hosts", "nodes",
    ];
    if !PLACES.contains(&last) {
        return None;
    }
    let has = |words: &[&str]| words.iter().any(|word| key.contains(word));
    Some(if has(&["smtp", "mail", "imap", "pop3"]) {
        Category::Mail
    } else if has(&[
        "kafka",
        "amqp",
        "rabbit",
        "broker",
        "bootstrap",
        "mqtt",
        "nats",
        "queue",
        "jms",
    ]) {
        Category::Queue
    } else if has(&["ftp", "ssh", "sftp", "smb"]) {
        Category::FileTransfer
    } else if has(&["ldap", "grpc", "rpc"]) {
        Category::Rpc
    } else if has(&[
        "db",
        "database",
        "sql",
        "postgres",
        "pg",
        "mongo",
        "redis",
        "oracle",
        "jdbc",
        "datasource",
        "elastic",
        "cassandra",
        "cache",
    ]) {
        Category::Database
    } else if has(&["http", "api", "rest", "web", "proxy"]) {
        Category::Http
    } else {
        Category::Socket
    })
}

/// True for a host name or address, with an optional port.
fn is_host(value: &str) -> bool {
    let host = value.rsplit_once(':').map_or(value, |(host, port)| {
        if port.chars().all(|character| character.is_ascii_digit()) {
            host
        } else {
            value
        }
    });
    let plain = !host.is_empty()
        && host.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
        });
    let listens = matches!(host, "0.0.0.0" | "true" | "false" | "null" | "none");
    let named = host.contains('.')
        && host
            .chars()
            .any(|character| character.is_ascii_alphabetic());
    let address =
        host.split('.').count() == 4 && host.split('.').all(|part| part.parse::<u8>().is_ok());
    plain && !listens && (named || address || host == "localhost")
}

pub(super) fn unquote(value: &str) -> &str {
    let value = value.trim().trim_end_matches(',').trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    // A comment after an unquoted YAML or properties value.
    match value.find(" #") {
        Some(position) => value[..position].trim_end(),
        None => value,
    }
}

/// The value of the attribute `name` of an XML tag written on this line.
fn attribute<'l>(line: &'l str, name: &str) -> Option<&'l str> {
    let mut searched = 0;
    while let Some(position) = line[searched..].find(name) {
        let start = searched + position;
        searched = start + name.len();
        let boundary = start == 0
            || line[..start].ends_with(|before: char| before.is_whitespace() || before == '<');
        let rest = line[searched..].trim_start();
        if !boundary || !rest.starts_with('=') {
            continue;
        }
        let rest = rest[1..].trim_start();
        let quote = rest
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))?;
        let inner = &rest[1..];
        return Some(&inner[..inner.find(quote)?]);
    }
    None
}

/// The key and the value a line sets, when it sets one.
pub(super) fn pair(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim();
    if trimmed.starts_with('<') {
        let key = attribute(trimmed, "name").or_else(|| attribute(trimmed, "key"))?;
        let value =
            attribute(trimmed, "connectionString").or_else(|| attribute(trimmed, "value"))?;
        return Some((key.to_string(), value));
    }
    let trimmed = trimmed.strip_prefix("export ").unwrap_or(trimmed);
    let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
    let position = trimmed.find(['=', ':'])?;
    // The `:` of `https://…` separates nothing.
    if trimmed[position..].starts_with("://") {
        return None;
    }
    let key = trimmed[..position].trim().trim_matches(['"', '\'']);
    let valid = !key.is_empty()
        && key.len() <= 120
        && !key.contains(char::is_whitespace)
        && !key.starts_with(['{', '[', '<']);
    valid.then(|| (key.to_string(), unquote(&trimmed[position + 1..])))
}

pub(super) fn is_comment(line: &str) -> bool {
    let line = line.trim_start();
    ["#", "//", ";", "--", "<!--", "REM ", "rem "]
        .iter()
        .any(|mark| line.starts_with(mark))
}

fn line_number(position: usize) -> u32 {
    u32::try_from(position + 1).unwrap_or(u32::MAX)
}

/// Adds the full names of the keys of a JSON document: `A:B:C`.
fn flatten(value: &serde_json::Value, path: &str, text: &str, settings: &mut Vec<Setting>) {
    match value {
        serde_json::Value::Object(members) => {
            for (name, member) in members {
                let path = if path.is_empty() {
                    name.clone()
                } else {
                    format!("{path}:{name}")
                };
                flatten(member, &path, text, settings);
            }
        }
        serde_json::Value::String(value) if path.contains(':') => {
            // The line is that of the first place the member name appears.
            let name = path.rsplit(':').next().unwrap_or(path);
            let quoted = format!("\"{name}\"");
            let line = text
                .lines()
                .position(|line| line.contains(&quoted))
                .map(line_number)
                .unwrap_or(1);
            settings.push(Setting {
                line,
                key: path.to_string(),
                value: value.clone(),
            });
        }
        _ => {}
    }
}

/// Adds the settings of a .NET configuration file under the names code
/// uses for them.
fn dotnet_settings(text: &str, settings: &mut Vec<Setting>) {
    let Ok(document) = roxmltree::Document::parse(text) else {
        return;
    };
    for node in document
        .descendants()
        .filter(|node| node.has_tag_name("add"))
    {
        let section = node
            .parent()
            .map(|parent| parent.tag_name().name().to_string());
        let line = document.text_pos_at(node.range().start).row;
        let setting = match section.as_deref() {
            Some("connectionStrings") => node
                .attribute("name")
                .zip(node.attribute("connectionString"))
                .map(|(name, value)| (format!("ConnectionStrings:{name}"), value)),
            Some("appSettings") => node
                .attribute("key")
                .zip(node.attribute("value"))
                .map(|(key, value)| (key.to_string(), value)),
            _ => None,
        };
        if let Some((key, value)) = setting {
            settings.push(Setting {
                line,
                key,
                value: value.to_string(),
            });
        }
    }
}

/// True for the files that describe or document rather than configure: the
/// documentation folders, issue templates, JSON schemas and the
/// `publiccode.yml` that describes the project to a catalog.
fn is_documentation(lowered: &str) -> bool {
    let name = lowered.rsplit('/').next().unwrap_or(lowered);
    lowered.contains(".github/issue_template/")
        || name.ends_with("schema.json")
        || matches!(name, "publiccode.yml" | "publiccode.yaml")
        || lowered
            .split('/')
            .rev()
            .skip(1)
            .any(|folder| matches!(folder, "doc" | "docs" | "documentation"))
}

/// True for the files of environment variables, whose values are settings
/// whatever their names.
fn is_environment(lowered: &str) -> bool {
    let name = lowered.rsplit('/').next().unwrap_or(lowered);
    name == ".env" || name.starts_with(".env.") || name.ends_with(".env")
}

/// The words of a key, split where `.`, `_`, `-`, `$` or a capital letter
/// separates them: `baseServiceUri` gives `base`, `service`, `uri`.
pub(super) fn words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for character in key.chars() {
        if !character.is_ascii_alphanumeric() {
            words.extend((!word.is_empty()).then(|| std::mem::take(&mut word)));
            previous_lower = false;
            continue;
        }
        if character.is_ascii_uppercase() && previous_lower {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = character.is_ascii_lowercase() || character.is_ascii_digit();
        word.push(character.to_ascii_lowercase());
    }
    words.extend((!word.is_empty()).then_some(word));
    words
}

const DESTINATIONS: [&str; 33] = [
    "url",
    "urls",
    "uri",
    "uris",
    "endpoint",
    "endpoints",
    "host",
    "hosts",
    "hostname",
    "server",
    "servers",
    "base",
    "api",
    "registry",
    "registries",
    "mirror",
    "mirrors",
    "proxy",
    "broker",
    "brokers",
    "address",
    "addr",
    "dsn",
    "origin",
    "remote",
    "upstream",
    "webhook",
    "hook",
    "gateway",
    "connection",
    "source",
    "sources",
    "feed",
];
const COMMANDS: [&str; 13] = [
    "run",
    "script",
    "scripts",
    "command",
    "commands",
    "cmd",
    "args",
    "entrypoint",
    "pwsh",
    "powershell",
    "bash",
    "shell",
    "inline",
];
// What a link for people is called: it is never a destination.
const LINKS: [&str; 31] = [
    "description",
    "title",
    "summary",
    "about",
    "help",
    "doc",
    "docs",
    "documentation",
    "homepage",
    "website",
    "avatar",
    "html",
    "thumb",
    "thumbnail",
    "image",
    "img",
    "icon",
    "logo",
    "picture",
    "photo",
    "license",
    "licence",
    "author",
    "contact",
    "funding",
    "sponsor",
    "profile",
    "body",
    "note",
    "notes",
    "changelog",
];

/// The key shapes that name where the service itself answers. `true` means
/// the words must be the whole key, `false` that they may end a longer one.
const SELF_ADDRESSES: [(&[&str], bool); 10] = [
    (&["virtual", "host"], false),
    (&["letsencrypt", "host"], false),
    (&["application", "url"], false),
    (&["aspnetcore", "urls"], false),
    (&["root", "url"], false),
    (&["external", "url"], true),
    (&["public", "url"], true),
    (&["site", "url"], true),
    (&["client", "url"], true),
    (&["instance", "addr"], true),
];

/// True when the own key names where the service itself answers
/// (`VIRTUAL_HOST`, `applicationUrl`, `GF_SERVER_ROOT_URL`, `site_url`, the
/// `client_url` an alert links back to, the `hostname` of a Compose service): its
/// address is not a place the program connects to. The generic shapes must
/// be the whole key, as `KEYCLOAK_PUBLIC_URL` may name another service.
fn is_self_address(context: &str) -> bool {
    let last = context.rsplit('.').next().unwrap_or(context);
    // The name a Compose service gives its own container.
    if context.starts_with("services.") && matches!(last, "hostname" | "domainname") {
        return true;
    }
    let own = words(last);
    SELF_ADDRESSES.iter().any(|(shape, whole)| {
        if *whole {
            own == *shape
        } else {
            own.len() >= shape.len() && own[own.len() - shape.len()..] == **shape
        }
    })
}

/// True for the key of text for people, which holds links to follow.
pub(super) fn is_link_key(context: &str) -> bool {
    let last = context.rsplit('.').next().unwrap_or(context);
    let own = words(last);
    matches!(last, "$id" | "$ref")
        || own.iter().any(|word| LINKS.contains(&word.as_str()))
        // The text a bot posts: stale-issue-message, commit_message.
        || own.last().is_some_and(|word| word == "message")
}

/// True for a line of a script: no key, or a key that holds a command.
fn is_command_context(context: &str) -> bool {
    context.is_empty()
        || words(context)
            .iter()
            .any(|word| COMMANDS.contains(&word.as_str()))
}

/// True when the URL at `offset` of `command` is printed by echo, printf,
/// Write-Host or Write-Output and goes nowhere else. Any doubt says false.
fn is_printed(command: &str, offset: usize) -> bool {
    let Some(before) = command.get(..offset) else {
        return false;
    };
    let after = &command[offset..];
    if command.contains("::set-output") || command.contains("::set-env") {
        return false;
    }
    let mut start = 0;
    let mut captured = false;
    for mark in [";", "&&", "||", "|", "$(", "`", "("] {
        if let Some(position) = before.rfind(mark)
            && position + mark.len() > start
        {
            start = position + mark.len();
            captured = matches!(mark, "$(" | "`" | "(");
        }
    }
    if captured {
        return false;
    }
    let rest = command.trim_end();
    if rest.ends_with('\\') || rest.ends_with('`') {
        return false;
    }
    let first = before[start..]
        .split_whitespace()
        .next()
        .unwrap_or_default();
    if !["echo", "printf", "write-host", "write-output"]
        .contains(&first.to_ascii_lowercase().as_str())
    {
        return false;
    }
    let bytes = after.as_bytes();
    let piped = bytes.iter().enumerate().any(|(at, byte)| {
        *byte == b'|' && (at == 0 || bytes[at - 1] != b'|') && bytes.get(at + 1) != Some(&b'|')
    });
    !piped && !after.contains('>')
}

/// True when the line at `position` sits in a group of commands whose
/// output goes to a file or a pipe: `{ echo "deb https://…"; } > list`,
/// `( … ) | sh`, `for …; do echo …; done > file`.
fn is_in_redirected_group(lines: &[&str], position: usize) -> bool {
    let mut depth = 0usize;
    for line in lines.iter().skip(position + 1).take(200) {
        let line = line.trim();
        let opens =
            line.ends_with('{') || line == "(" || line.ends_with(" do") || line.ends_with("; do");
        let closes = ["}", ")", "done"]
            .iter()
            .find(|close| line.starts_with(**close));
        if let Some(close) = closes {
            if depth == 0 {
                let rest = &line[close.len()..];
                return rest.contains('>') || rest.trim_start().starts_with('|');
            }
            depth -= 1;
        }
        if opens {
            depth += 1;
        }
    }
    false
}

/// The container image `value` names under the key `key`, whose full name is
/// `context`: `image: postgres:16`, `tags: ghcr.io/a/b`, `registry: ghcr.io`.
/// What runs the file pulls it from its registry, or pushes it there.
fn image<'v>(key: &str, context: &str, value: &'v str) -> Option<&'v str> {
    const PICTURES: [&str; 8] = [
        ".png", ".jpg", ".jpeg", ".svg", ".gif", ".webp", ".ico", ".iso",
    ];
    let value = unquote(value.trim()).trim_end_matches(',');
    let value = unquote(value);
    let written = before_placeholder(value).0;
    let plain = |character: char| character.is_ascii_alphanumeric() || "._-/:@".contains(character);
    let lowered = value.to_ascii_lowercase();
    if !written.starts_with(|first: char| first.is_ascii_alphanumeric())
        || !written.chars().all(plain)
        || PICTURES.iter().any(|ending| lowered.ends_with(ending))
    {
        return None;
    }
    let words = words(key);
    let last = words.last()?.as_str();
    // `ghcr.io/…`, `localhost:5000/…`: the first part is a registry.
    let host = written.split('/').next().unwrap_or(written);
    let registry = host.contains('.') && !host.ends_with('.') && is_host(host);
    let named = match last {
        "image" | "images" | "container" => {
            let nested = config_words(context);
            (registry && written.contains('/'))
                || written.contains(':') && !written.ends_with(':')
                || (written.contains('/') && last != "container")
                || (last == "image"
                    && ["services", "containers", "initcontainers"]
                        .iter()
                        .any(|parent| nested.iter().any(|word| word == parent)))
        }
        "tags" | "tag" | "repository" | "repo" => registry && written.contains('/'),
        "registry" | "registries" => registry,
        _ => false,
    };
    named.then_some(value)
}

/// What a task of Ansible reaches, from the module it names:
/// `openstack.cloud.server:`, `get_url:`. A short name counts only where the
/// file holds tasks.
fn ansible(module: &str, value: &str, tasks: bool) -> Option<Category> {
    const COLLECTIONS: [(&str, Category); 26] = [
        ("openstack.cloud.", Category::Cloud),
        ("amazon.aws.", Category::Cloud),
        ("community.aws.", Category::Cloud),
        ("azure.azcollection.", Category::Cloud),
        ("google.cloud.", Category::Cloud),
        ("kubernetes.core.", Category::Cloud),
        ("community.okd.", Category::Cloud),
        ("community.digitalocean.", Category::Cloud),
        ("hetzner.hcloud.", Category::Cloud),
        ("vultr.cloud.", Category::Cloud),
        ("linode.cloud.", Category::Cloud),
        ("ngine_io.", Category::Cloud),
        ("community.vmware.", Category::Cloud),
        ("vmware.", Category::Cloud),
        ("community.hashi_vault.", Category::Http),
        ("community.grafana.", Category::Http),
        ("community.zabbix.", Category::Http),
        ("community.docker.", Category::Rpc),
        ("containers.podman.", Category::Rpc),
        ("community.libvirt.", Category::Rpc),
        ("community.mysql.", Category::Database),
        ("community.postgresql.", Category::Database),
        ("community.mongodb.", Category::Database),
        ("community.proxysql.", Category::Database),
        ("community.rabbitmq.", Category::Queue),
        ("community.windows.win_domain", Category::Rpc),
    ];
    if let Some((_, category)) = COLLECTIONS
        .iter()
        .find(|(collection, _)| module.starts_with(collection))
    {
        return Some(*category);
    }
    let short = module
        .strip_prefix("ansible.builtin.")
        .or_else(|| module.strip_prefix("ansible.windows."))
        .or_else(|| module.strip_prefix("ansible.posix."))
        .or_else(|| module.strip_prefix("community.general."))
        .or_else(|| module.strip_prefix("community.windows."));
    if short.is_none() && !tasks {
        return None;
    }
    let name = short.unwrap_or(module);
    // `package: nginx` is also a plain setting: a task gives the module its
    // options below it, or as `name=…`.
    if short.is_none() && !value.is_empty() && !value.contains('=') {
        return None;
    }
    Some(match name {
        "get_url" | "uri" | "win_get_url" | "win_uri" | "apt" | "apt_key" | "apt_repository"
        | "apt_rpm" | "yum" | "yum_repository" | "dnf" | "dnf5" | "package" | "pip" | "npm"
        | "yarn" | "gem" | "bundler" | "composer" | "homebrew" | "homebrew_cask"
        | "homebrew_tap" | "pacman" | "zypper" | "zypper_repository" | "apk" | "portage"
        | "pkgng" | "snap" | "flatpak" | "flatpak_remote" | "cargo" | "win_chocolatey"
        | "win_updates" | "maven_artifact" | "github_release" | "slack" | "telegram" | "jira"
        | "keycloak_client" | "grafana_dashboard" | "rpm_key" | "cloudflare_dns"
        | "unarchive_url" => Category::Http,
        "git" | "subversion" | "hg" | "synchronize" | "git_config_remote" | "mount" => {
            Category::FileTransfer
        }
        "docker_container" | "docker_image" | "docker_login" | "docker_compose"
        | "docker_compose_v2" | "docker_network" | "docker_volume" | "podman_container"
        | "podman_image" => Category::Rpc,
        "k8s"
        | "k8s_info"
        | "k8s_exec"
        | "helm"
        | "helm_repository"
        | "terraform"
        | "ec2"
        | "ec2_instance"
        | "ec2_ami"
        | "ec2_group"
        | "s3"
        | "s3_bucket"
        | "aws_s3"
        | "cloudformation"
        | "route53"
        | "iam_role"
        | "azure_rm_virtualmachine"
        | "azure_rm_resourcegroup"
        | "azure_rm_deployment"
        | "gcp_compute_instance"
        | "gcp_compute_address"
        | "gcp_compute_network"
        | "os_server"
        | "hcloud_server"
        | "digital_ocean_droplet"
        | "scaleway_compute"
        | "lightsail" => Category::Cloud,
        "mysql_db"
        | "mysql_user"
        | "mysql_query"
        | "mysql_replication"
        | "postgresql_db"
        | "postgresql_user"
        | "postgresql_query"
        | "postgresql_privs"
        | "postgresql_ext"
        | "mongodb_user"
        | "redis"
        | "influxdb_database"
        | "elasticsearch_plugin" => Category::Database,
        "rabbitmq_user" | "rabbitmq_vhost" | "rabbitmq_queue" => Category::Queue,
        "mail" => Category::Mail,
        "wait_for" | "wait_for_connection" | "ping" | "win_ping" => Category::Socket,
        "ldap_entry" | "ldap_attrs" | "win_domain_membership" => Category::Rpc,
        _ => return None,
    })
}

/// The keys of a full name, without their case.
fn config_words(context: &str) -> Vec<String> {
    context
        .split(['.', ':'])
        .map(|key| key.trim_start_matches("- ").to_ascii_lowercase())
        .collect()
}

/// True for the value that opens a YAML block scalar: `|`, `>-`, `|2`.
pub(super) fn is_block_indicator(value: &str) -> bool {
    value.starts_with(['|', '>'])
        && value[1..]
            .chars()
            .all(|character| character.is_ascii_digit() || matches!(character, '+' | '-'))
}

/// True when the full name of a key says that its web address is a place
/// the program connects to: a URL, an endpoint, a registry, a command line.
/// A line that sets no key is a line of a script or of a list.
fn is_destination_context(context: &str) -> bool {
    if context.is_empty() {
        return true;
    }
    if is_link_key(context) {
        return false;
    }
    words(context)
        .iter()
        .any(|word| DESTINATIONS.contains(&word.as_str()) || COMMANDS.contains(&word.as_str()))
}

/// Reads the destinations and the settings of one configuration file.
pub(crate) fn read(path: &str, text: &str) -> Read {
    let lowered = path.to_ascii_lowercase();
    let yaml = lowered.ends_with(".yml") || lowered.ends_with(".yaml");
    let json = lowered.ends_with(".json");
    let documentation = is_documentation(&lowered);
    let environment = is_environment(&lowered);
    // The keys a YAML or JSON line is nested under, each with its indentation.
    let mut parents: Vec<(usize, String)> = Vec::new();
    // The indentation of the key of an open block of text for people.
    let mut block: Option<usize> = None;
    // The key a YAML block or list belongs to, with its indentation.
    let mut holder: Option<(usize, String, String)> = None;
    let mut read = Read::default();
    let all = text.lines().collect::<Vec<_>>();
    let tasks = ["tasks/", "handlers/", "playbooks/"]
        .iter()
        .any(|folder| lowered.starts_with(folder) || lowered.contains(&format!("/{folder}")))
        || (all.iter().any(|line| {
            line.trim_start_matches("- ")
                .trim_start()
                .starts_with("hosts:")
        }) && all.iter().any(|line| line.trim() == "tasks:"));
    for (position, line) in text.lines().enumerate() {
        if is_comment(line) {
            continue;
        }
        let line_number = line_number(position);
        let line_indent = line.len() - line.trim_start().len();
        let mut in_block = false;
        if let Some(depth) = block {
            if line.trim().is_empty() || line_indent > depth {
                in_block = true;
            } else {
                block = None;
            }
        }
        let mut set = pair(line);
        if yaml
            && let Some((module, value)) = &set
            && let Some(category) = ansible(module, value, tasks)
        {
            read.found.push(Found {
                line: line_number,
                category,
                shape: "ansible",
                key: module.clone(),
                value: String::new(),
                partial: false,
                note: None,
            });
        }
        // The full name of the key, to tell a destination from a link.
        let mut context = String::new();
        if let Some((key, value)) = &mut set {
            context.clone_from(key);
            if yaml || json {
                let indent = line.len() - line.trim_start().len();
                parents.retain(|(depth, _)| *depth < indent);
                let own = key.clone();
                let path = parents.iter().map(|(_, parent)| parent.as_str());
                context = path.chain([own.as_str()]).collect::<Vec<_>>().join(".");
                if yaml {
                    key.clone_from(&context);
                }
                if value.is_empty() || (json && matches!(*value, "{" | "[")) {
                    parents.push((indent, own));
                }
            }
        }
        if yaml && !line.trim().is_empty() {
            match &set {
                Some((_, value)) => {
                    let own = context.rsplit('.').next().unwrap_or_default().to_string();
                    holder = (value.is_empty() || is_block_indicator(value))
                        .then(|| (line_indent, own, context.clone()));
                }
                None if holder.as_ref().is_some_and(|(depth, ..)| {
                    line_indent < *depth
                        || (line_indent == *depth && !line.trim_start().starts_with("- "))
                }) =>
                {
                    holder = None;
                }
                None => {}
            }
        }
        let key = set
            .as_ref()
            .map(|(key, _)| key.as_str())
            .unwrap_or_default();
        if yaml
            && !in_block
            && let Some((_, value)) = &set
            // A block of text, or plain text that may go on over the lines
            // indented under its key.
            && (is_block_indicator(value) || !value.is_empty())
            && is_link_key(&context)
        {
            let mut own = line.trim_start();
            while let Some(inner) = own.strip_prefix("- ") {
                own = inner.trim_start();
            }
            block = Some(line.len() - own.len());
        }
        let lowered = key.to_ascii_lowercase();
        let last = lowered.rsplit(['.', ':']).next().unwrap_or(&lowered);
        if lowered.starts_with("xmlns")
            || matches!(last, "$schema" | "schema" | "schemalocation" | "doctype")
        {
            continue;
        }
        let mut add =
            |category: Category, shape: &'static str, value: &str, partial: bool, printed: bool| {
                // The address where the service itself answers is not reached.
                if matches!(category, Category::Http | Category::Socket)
                    && matches!(shape, "url" | "host")
                    && is_self_address(&context)
                {
                    return;
                }
                // A web address under a key for people, in their text or
                // printed for them is a link to follow, not a destination.
                let web = category == Category::Http && shape == "url" && !environment;
                let link = web && (in_block || printed || is_link_key(&context));
                // A database that runs inside the program is not a destination.
                let inside = category == Category::Database && embedded(value);
                if documentation || link || inside {
                    return;
                }
                // Under a key that names no destination it may still be one.
                let note = (web && !is_destination_context(&context)).then_some(
                    "a web address under a key that names no destination: it may be a link",
                );
                read.found.push(Found {
                    line: line_number,
                    category,
                    shape,
                    key: key.to_string(),
                    value: value.to_string(),
                    partial,
                    note,
                });
            };
        match &set {
            Some((_, value)) if is_connection_string(value) => {
                let (value, partial) = before_placeholder(value);
                add(
                    category_of_connection_string(value),
                    "connection-string",
                    value,
                    partial,
                    false,
                );
            }
            _ => {
                let urls = urls(line);
                // The text of the command, to see what prints a URL.
                let (text_start, text) = match &set {
                    Some((_, value)) => {
                        let start = (value.as_ptr() as usize).wrapping_sub(line.as_ptr() as usize);
                        if start <= line.len() && start + value.len() <= line.len() {
                            (start, *value)
                        } else {
                            (0, "")
                        }
                    }
                    None => (line_indent, line.trim()),
                };
                let command = is_command_context(&context);
                for (category, url, partial, offset) in &urls {
                    // The target of a Markdown link: [contact us](https://..).
                    if line[..*offset].ends_with("](") {
                        continue;
                    }
                    let printed = command
                        && *category == Category::Http
                        && offset
                            .checked_sub(text_start)
                            .is_some_and(|at| is_printed(text, at))
                        && !is_in_redirected_group(&all, position);
                    add(*category, "url", url, *partial, printed);
                }
                let pulled = match (&set, &holder) {
                    _ if !urls.is_empty() => None,
                    (Some((key, value)), _) => {
                        let own = key.rsplit('.').next().unwrap_or(key);
                        image(own, &context, value)
                    }
                    (None, Some((_, own, context))) => {
                        let item = line.trim().trim_start_matches("- ");
                        image(own, context, item)
                    }
                    (None, None) => None,
                };
                if let Some(pulled) = pulled {
                    let (value, partial) = before_placeholder(pulled);
                    add(Category::FileTransfer, "image", value, partial, false);
                }
                if let Some((key, value)) = &set
                    && urls.is_empty()
                    && pulled.is_none()
                    && let Some(category) = category_of_host_key(key)
                {
                    // A list of brokers or nodes names several hosts.
                    for host in value
                        .split(',')
                        .map(|host| unquote(host).trim_matches(['[', ']', ' ']))
                    {
                        if is_host(host) {
                            add(category, "host", host, false, false);
                        }
                    }
                }
            }
        }
        if let Some((key, value)) = set
            && !value.is_empty()
        {
            read.settings.push(Setting {
                line: line_number,
                key,
                value: value.to_string(),
            });
        }
    }

    if lowered.ends_with(".json") {
        if let Ok(document) = serde_json::from_str::<serde_json::Value>(text) {
            flatten(&document, "", text, &mut read.settings);
        }
    } else if lowered.ends_with(".config") {
        dotnet_settings(text, &mut read.settings);
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_scheme_stays_on_the_machine() {
        for stays in [
            "file:///tmp/a.jar",
            "FILE:/x",
            "classpath:app.xml",
            "data:text/plain,x",
            "jar:file:/x.jar!/a",
            "file://localhost/tmp/a",
        ] {
            assert!(stays_on_machine(stays), "{stays}");
        }
        for reaches in [
            "jar:https://h/x.jar!/a",
            "https://api.x",
            "myapp://x",
            "urn:isbn:1",
            "jar:x",
            "file://fileserver/share/a.jar",
            "file:////fileserver/share/a.jar",
            "jar:file://h/x.jar!/a",
            "file:\\\\fileserver\\share\\a.jar",
            "file:/\\fileserver/share",
            "jar:file:\\\\h\\x.jar!/a",
            "db.internal",
            "",
        ] {
            assert!(!stays_on_machine(reaches), "{reaches}");
        }
        for scheme in LOCAL_SCHEMES {
            assert_eq!(category_of_scheme(scheme), None, "{scheme}");
        }
    }

    fn found(path: &str, text: &str) -> Vec<String> {
        read(path, text)
            .found
            .iter()
            .map(|found| {
                let partial = if found.partial { "…" } else { "" };
                format!(
                    "{} {} {} {}={}{partial}",
                    found.line,
                    found.category.name(),
                    found.shape,
                    found.key,
                    found.value
                )
            })
            .collect()
    }

    #[test]
    fn a_database_inside_the_program_is_not_a_destination_but_its_setting_is_kept() {
        let text = "spring.datasource.url=jdbc:h2:mem:testdb;DB_CLOSE_DELAY=-1\n\
                    other.url=jdbc:postgresql://db.example.com/app\n";
        assert_eq!(
            found("application-test.properties", text),
            ["2 database url other.url=jdbc:postgresql://db.example.com/app"]
        );
        let kept = read("application-test.properties", text)
            .settings
            .iter()
            .map(|setting| setting.key.clone())
            .collect::<Vec<_>>();
        assert_eq!(kept, ["spring.datasource.url", "other.url"]);
    }

    #[test]
    fn a_url_after_a_wide_character_is_found() {
        let found = urls("see “postgres://db.example.com/app” here");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "postgres://db.example.com/app");
    }

    #[test]
    fn urls_are_found_with_their_key_and_category() {
        assert_eq!(
            found(
                ".env",
                "# API_URL=https://old.example.com\n\
                 API_URL=https://api.example.com/v1\n\
                 export DATABASE_URL=\"postgres://app:secret@db.internal:5432/orders\"\n\
                 BROKER=amqps://mq.internal:5671/vhost\n\
                 DEBUG=true\n"
            ),
            [
                "2 http url API_URL=https://api.example.com/v1",
                "3 database url DATABASE_URL=postgres://app:secret@db.internal:5432/orders",
                "4 queue url BROKER=amqps://mq.internal:5671/vhost",
            ]
        );
    }

    #[test]
    fn jdbc_urls_are_databases_with_or_without_slashes() {
        assert_eq!(
            found(
                "application.properties",
                "spring.datasource.url=jdbc:postgresql://db.internal:5432/app\n\
                 legacy.url = jdbc:oracle:thin:@ora.internal:1521:ORCL\n"
            ),
            [
                "1 database url spring.datasource.url=jdbc:postgresql://db.internal:5432/app",
                "2 database url legacy.url=jdbc:oracle:thin:@ora.internal:1521:ORCL",
            ]
        );
    }

    #[test]
    fn yaml_and_json_values_are_read_without_their_quotes() {
        assert_eq!(
            found(
                "application.yml",
                "spring:\n  mail:\n    host: smtp.internal\n  kafka:\n    bootstrap-servers: \"k1.internal:9092, k2.internal:9092\"\n\
                 service:\n  url: 'https://billing.internal/api'  \n  port: 8080\n  name: billing.core\n"
            ),
            [
                "3 mail host spring.mail.host=smtp.internal",
                "5 queue host spring.kafka.bootstrap-servers=k1.internal:9092",
                "5 queue host spring.kafka.bootstrap-servers=k2.internal:9092",
                "7 http url service.url=https://billing.internal/api",
            ]
        );
        assert_eq!(
            found(
                "appsettings.json",
                "{\n  \"ConnectionStrings\": {\n    \"Default\": \"Server=db.internal;Database=app;User Id=sa;Password=secret;\"\n  },\n  \"Smtp\": { \"Host\": \"mail.internal\" },\n  \"AllowedHosts\": \"*\"\n}\n"
            ),
            [
                "3 database connection-string Default=Server=db.internal;Database=app;User Id=sa;Password=secret;"
            ]
        );
    }

    #[test]
    fn a_host_is_reported_only_under_a_key_that_names_a_place() {
        assert_eq!(
            found(
                "app.ini",
                "[mail]\nsmtp_host = mail.internal\n[db]\ndb.host=10.0.0.12:5432\nversion = 1.2.3\nserver.address=0.0.0.0\nREDIS_HOST=localhost\nmodule = app.core.main\n"
            ),
            [
                "2 mail host smtp_host=mail.internal",
                "4 database host db.host=10.0.0.12:5432",
                "7 database host REDIS_HOST=localhost",
            ]
        );
    }

    #[test]
    fn dotnet_configuration_files_are_read_tag_by_tag() {
        let text = "<?xml version=\"1.0\"?>\n<configuration xmlns:xdt=\"http://schemas.microsoft.com/XML-Document-Transform\">\n  <connectionStrings>\n    <add name=\"Main\" connectionString=\"Data Source=sql.internal;Initial Catalog=app;Integrated Security=True\" />\n  </connectionStrings>\n  <appSettings>\n    <add key=\"ApiBase\" value=\"https://api.internal/\" />\n  </appSettings>\n</configuration>\n";
        assert_eq!(
            found("web.config", text),
            [
                "4 database connection-string Main=Data Source=sql.internal;Initial Catalog=app;Integrated Security=True",
                "7 http url ApiBase=https://api.internal/",
            ]
        );
        let settings = read("web.config", text).settings;
        assert!(settings.contains(&Setting {
            line: 4,
            key: "ConnectionStrings:Main".to_string(),
            value:
                "Data Source=sql.internal;Initial Catalog=app;Integrated Security=True".to_string(),
        }));
        assert!(
            settings
                .iter()
                .any(|setting| setting.key == "ApiBase" && setting.line == 7)
        );
    }

    #[test]
    fn json_keys_are_also_known_by_their_full_name() {
        let settings = read(
            "appsettings.json",
            "{\n  \"ConnectionStrings\": {\n    \"Default\": \"Server=db;Database=app;\"\n  }\n}\n",
        )
        .settings;
        assert!(settings.contains(&Setting {
            line: 3,
            key: "ConnectionStrings:Default".to_string(),
            value: "Server=db;Database=app;".to_string(),
        }));
    }

    #[test]
    fn placeholders_make_a_destination_partial() {
        assert_eq!(
            found(
                "docker-compose.yml",
                "      API: https://${API_HOST}/v1\n      DB: postgres://db.internal/${NAME}\n"
            ),
            [
                "1 http url API=https://…",
                "2 database url DB=postgres://db.internal/…",
            ]
        );
    }

    #[test]
    fn schemas_and_local_schemes_are_not_destinations() {
        assert!(
            found(
                "settings.yaml",
                "$schema: https://json-schema.org/draft/2020-12/schema\nxmlns: http://www.w3.org/2001/XMLSchema\nlog: file:///var/log/app.log\nicon: classpath://icons/app.png\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn keys_naming_where_the_service_answers_are_self_addresses() {
        for key in [
            "VIRTUAL_HOST",
            "LETSENCRYPT_HOST",
            "applicationUrl",
            "ASPNETCORE_URLS",
            "GF_SERVER_ROOT_URL",
            "site_url",
            "profiles.web.applicationUrl",
            "receivers.pagerduty_configs.client_url",
            "services.orders.hostname",
            "services.orders.domainname",
            "common.ring.instance_addr",
        ] {
            assert!(is_self_address(key), "{key}");
        }
        for key in [
            "APP_PUBLIC_URL",
            "upstream_url",
            "api_url",
            "KEYCLOAK_PUBLIC_URL",
            "auth_client_url",
            "database.hostname",
            "ingester.join_addr",
        ] {
            assert!(!is_self_address(key), "{key}");
        }
    }

    #[test]
    fn a_web_address_under_a_key_that_names_no_destination_is_kept_with_a_note() {
        let read = read(
            "app.yml",
            "auth:\n  issuer: https://accounts.example.com\n  homepage: https://www.example.com\nkafka:\n  schema_registry_url: http://registry.example.com:8081\n  endpoint: https://api.example.com\n",
        );
        let found = read
            .found
            .iter()
            .map(|found| (found.line, found.value.as_str(), found.note.is_some()))
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                (2, "https://accounts.example.com", true),
                (5, "http://registry.example.com:8081", false),
                (6, "https://api.example.com", false),
            ]
        );
    }

    #[test]
    fn a_publiccode_file_describes_the_project() {
        assert!(is_documentation("tauri/publiccode.yml"));
        assert!(is_documentation("publiccode.yaml"));
        assert!(!is_documentation("deploy/code.yml"));
    }

    #[test]
    fn a_url_is_printed_only_by_a_command_that_prints_it() {
        let printed = |command: &str| {
            let offset = command.find("https://").unwrap();
            is_printed(command, offset)
        };
        assert!(printed("echo https://x"));
        let lines = [
            "{",
            "  echo \"deb https://x main\"",
            "} > /etc/apt/sources.list",
        ];
        assert!(is_in_redirected_group(&lines, 1));
        let lines = ["f() {", "  echo https://x", "}", "f > out"];
        assert!(!is_in_redirected_group(&lines, 1));
        assert!(printed("printf '%s' https://x"));
        assert!(printed("Write-Host \"See https://x\""));
        assert!(printed("curl -s y | echo https://x"));
        assert!(!printed("curl https://x"));
        assert!(!printed("echo https://x | xargs curl"));
        assert!(!printed("echo \"r=https://x\" >> .npmrc"));
        assert!(!printed("echo ok && curl https://x"));
        assert!(!printed("echo \"::set-output name=u::https://x\""));
        assert!(!printed("echo $(curl https://x)"));
        assert!(!printed("curl \"$(echo https://x)\""));
        assert!(!printed("Invoke-WebRequest (Write-Output https://x)"));
        assert!(!printed("echo https://x \\"));
        assert!(!printed("Write-Output https://x `"));
    }

    #[test]
    fn a_block_under_a_link_key_is_text_for_people() {
        let text = "steps:\n  - with:\n      body: |\n        Full changelog: https://github.com/o/r/compare/v1...v2\n\n        Download from https://dl.example.com/v2\n        cache redis://cache.internal:6379\n      url: https://deploy.example.com/hook\n";
        assert_eq!(
            found("release.yml", text),
            [
                "7 database url =redis://cache.internal:6379",
                "8 http url steps.with.url=https://deploy.example.com/hook",
            ]
        );
        let script =
            "steps:\n  - run: |\n      echo see\n      curl https://v.example.com/health\n";
        assert_eq!(found("ci.yml", script).len(), 1);
        let map = "data:\n  nginx.conf: |\n    proxy_pass http://backend.internal:8080;\n";
        assert_eq!(found("map.yml", map).len(), 1);
        let dash = "releases:\n  - body: |\n      See https://dl.example.com/v2\n    url: https://deploy.example.com/hook\n";
        assert_eq!(
            found("releases.yml", dash),
            ["4 http url releases.url=https://deploy.example.com/hook"]
        );
    }

    #[test]
    fn a_message_a_description_and_a_markdown_link_are_text_for_people() {
        let message = "jobs:\n  stale:\n    with:\n      stale-issue-message: |-\n        Ask on the [forum](https://forum.example.com/c/help).\n      close-issue-message: See https://forum.example.com/rules\n    url: https://deploy.example.com/hook\n";
        assert_eq!(
            found("stale.yml", message),
            ["7 http url jobs.stale.url=https://deploy.example.com/hook"]
        );
        // Plain text goes on over the lines indented under its key, also
        // inside a schema, whose keys are otherwise not read.
        let crd = "spec:\n  openAPIV3Schema:\n    kind:\n      description: 'Kind is a string. Cannot\n        be updated. More info: https://docs.example.com/conventions'\n      type: string\n  server:\n    url: https://api.example.com/v1\n";
        assert_eq!(
            found("crd.yaml", crd),
            ["8 http url spec.server.url=https://api.example.com/v1"]
        );
        // A Markdown link in a script is printed text too; a fetched URL is not.
        let script = "steps:\n  - run: |\n      echo \"[run](https://ci.example.com/run/1)\" >> $GITHUB_STEP_SUMMARY\n      curl https://v.example.com/health\n";
        assert_eq!(
            found("ci.yml", script),
            ["4 http url =https://v.example.com/health"]
        );
        // A key whose last word is not message stays a destination.
        let hook = "alert:\n  message_url: https://hooks.example.com/send\n";
        assert_eq!(found("hook.yml", hook).len(), 1);
    }
}
