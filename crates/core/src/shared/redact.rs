//! Removes passwords, tokens and keys from a destination before it is kept
//! anywhere. A secret that is never stored cannot reach a report.

const MASK: &str = "***";

/// Characters that end a URL or a `key=value` pair inside a longer text.
fn ends_value(character: char) -> bool {
    character.is_whitespace() || matches!(character, ';' | '&' | '"' | '\'' | '<' | '>' | '`' | ',')
}

/// True when `key` names something that must not be shown.
pub(crate) fn is_secret_key(key: &str) -> bool {
    let key = key
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    const ANYWHERE: [&str; 14] = [
        "password",
        "passwd",
        "pwd",
        "secret",
        "token",
        "apikey",
        "accesskey",
        "accountkey",
        "sharedaccesskey",
        "privatekey",
        "signature",
        "credential",
        "passphrase",
        "authorization",
    ];
    const WHOLE: [&str; 6] = ["sig", "key", "pass", "auth", "code", "sas"];
    ANYWHERE.iter().any(|word| key.contains(word)) || WHOLE.contains(&key.as_str())
}

/// Hides the password in `scheme://user:password@host` and a token used in
/// place of the user name, as in `https://token@host`.
fn mask_user_info(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(position) = rest.find("://") {
        let (before, after) = rest.split_at(position + 3);
        output.push_str(before);
        let authority_end = after
            .find(|character: char| ends_value(character) || matches!(character, '/' | '?' | '#'))
            .unwrap_or(after.len());
        let authority = &after[..authority_end];
        match authority.rfind('@') {
            Some(at) => {
                match authority[..at].split_once(':') {
                    Some((user, _)) => {
                        output.push_str(user);
                        output.push(':');
                        output.push_str(MASK);
                    }
                    None => output.push_str(MASK),
                }
                output.push_str(&authority[at..]);
            }
            None => output.push_str(authority),
        }
        rest = &after[authority_end..];
    }
    output.push_str(rest);
    output
}

/// Where the value of a secret ends. A password may hold spaces and `=`, so
/// the value runs to the next separator, or to the next ` key=` when the
/// pairs are separated by spaces.
fn secret_end(after: &str) -> usize {
    let hard = after
        .find(|character: char| ends_value(character) && !character.is_whitespace())
        .unwrap_or(after.len());
    let value = &after[..hard];
    for (equals, _) in value.match_indices('=') {
        let Some((space, blank)) = value[..equals]
            .char_indices()
            .rfind(|(_, character)| character.is_whitespace())
        else {
            continue;
        };
        let key = &value[space + blank.len_utf8()..equals];
        let is_key = !key.is_empty()
            && key.chars().all(|character| {
                character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
            });
        if is_key {
            return value[..space].trim_end().len();
        }
    }
    hard
}

/// Hides the value of every `key=value` pair whose key names a secret.
fn mask_pairs(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(equals) = rest.find('=') {
        let (before, after) = rest.split_at(equals);
        let after = &after[1..];
        let key_start = before
            .char_indices()
            .rfind(|&(_, character)| ends_value(character) && character != ' ' || character == '?')
            .map(|(position, character)| position + character.len_utf8())
            .unwrap_or(0);
        output.push_str(before);
        output.push('=');
        let secret = is_secret_key(&before[key_start..]);
        let value_end = if secret {
            secret_end(after)
        } else {
            after.find(ends_value).unwrap_or(after.len())
        };
        if secret && value_end > 0 {
            output.push_str(MASK);
        } else {
            output.push_str(&after[..value_end]);
        }
        rest = &after[value_end..];
    }
    output.push_str(rest);
    output
}

/// Hides the password in `user/password@host`, the form Oracle tools use.
fn mask_slash_password(text: &str) -> String {
    if text.contains("://") {
        return text.to_string();
    }
    text.split(' ')
        .map(|word| match (word.find('/'), word.rfind('@')) {
            (Some(slash), Some(at)) if slash > 0 && slash < at => {
                format!("{}/{MASK}{}", &word[..slash], &word[at..])
            }
            _ => word.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Hides what follows `Bearer` or `Basic`.
fn mask_authorization(text: &str) -> String {
    let mut output = text.to_string();
    for scheme in ["Bearer ", "Basic "] {
        let mut searched = 0;
        while let Some(found) = output[searched..].find(scheme) {
            let start = searched + found + scheme.len();
            let end = output[start..]
                .find(ends_value)
                .map(|end| start + end)
                .unwrap_or(output.len());
            output.replace_range(start..end, MASK);
            searched = start + MASK.len();
        }
    }
    output
}

/// The value of a header or setting written `Name: value` whose name names
/// a secret. For `Authorization`, whatever its scheme, the scheme is kept and
/// the credential after it hidden: `Authorization: token ***`.
fn mask_headers(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(colon) = rest.find(": ") {
        let (before, after) = rest.split_at(colon);
        let after = &after[2..];
        output.push_str(before);
        output.push_str(": ");
        let name_start = before
            .char_indices()
            .rfind(|&(_, character)| {
                !(character.is_alphanumeric() || matches!(character, '-' | '_'))
            })
            .map_or(0, |(position, character)| position + character.len_utf8());
        let name = &before[name_start..];
        if name.is_empty() || !is_secret_key(name) {
            rest = after;
            continue;
        }
        let value = after.trim_start_matches(' ');
        output.push_str(&after[..after.len() - value.len()]);
        let scheme = value
            .split_once(' ')
            .map(|(scheme, _)| scheme)
            .filter(|scheme| {
                name.to_ascii_lowercase().ends_with("authorization")
                    && !scheme.is_empty()
                    && scheme
                        .chars()
                        .all(|character| character.is_ascii_alphanumeric() || character == '-')
            });
        let secret = match scheme {
            Some(scheme) => {
                output.push_str(scheme);
                output.push(' ');
                &value[scheme.len() + 1..]
            }
            None => value,
        };
        let end = secret.find(ends_value).unwrap_or(secret.len());
        if end > 0 {
            output.push_str(MASK);
        }
        rest = &secret[end..];
    }
    output.push_str(rest);
    output
}

/// The clients of MySQL and MariaDB, which take the password as `-pPASSWORD`.
const MYSQL_CLIENTS: [&str; 7] = [
    "mysql",
    "mysqldump",
    "mysqladmin",
    "mysqlimport",
    "mysqlsh",
    "mariadb",
    "mariadb-dump",
];

/// Credentials given on a command line: the value after an option that
/// names a secret (`--password x`, `--token x`), the password of
/// `-u user:password` and `--user user:password` (curl, wget), and the
/// `-pPASSWORD` of the MySQL and MariaDB clients.
fn mask_options(text: &str) -> String {
    let quotes = |character: char| matches!(character, '"' | '\'' | '`');
    let words = text.split(' ').collect::<Vec<_>>();
    let mysql = words.iter().any(|word| {
        let program = word.trim_matches(quotes);
        let program = program.rsplit('/').next().unwrap_or(program);
        MYSQL_CLIENTS.contains(&program)
    });
    let mut output = Vec::with_capacity(words.len());
    for (index, word) in words.iter().enumerate() {
        let core = word.trim_matches(quotes);
        let start = word.len() - word.trim_start_matches(quotes).len();
        let (opening, closing) = (&word[..start], &word[start + core.len()..]);
        let previous = index
            .checked_sub(1)
            .map(|before| words[before].trim_matches(quotes))
            .unwrap_or("");
        let masked = if previous.starts_with('-')
            && is_secret_key(previous.trim_start_matches('-'))
            && !core.is_empty()
            && !core.starts_with('-')
        {
            Some(MASK.to_string())
        } else if matches!(previous, "-u" | "--user" | "--proxy-user" | "-U") {
            core.split_once(':')
                .map(|(user, _)| format!("{user}:{MASK}"))
        } else if let Some(user) = core.strip_prefix("-u").filter(|user| user.contains(':')) {
            user.split_once(':')
                .map(|(user, _)| format!("-u{user}:{MASK}"))
        } else if mysql && core.len() > 2 && core.starts_with("-p") && !core.starts_with("-p=") {
            // `-p'secret'`: the quotes are the password's, and go with it.
            output.push(format!("{opening}-p{MASK}"));
            continue;
        } else {
            None
        };
        output.push(match masked {
            Some(masked) => format!("{opening}{masked}{closing}"),
            None => (*word).to_string(),
        });
    }
    output.join(" ")
}

/// Prefixes of tokens recognisable by their shape alone, with the least
/// number of token characters that must follow.
const TOKEN_PREFIXES: [(&str, usize); 22] = [
    ("ghp_", 20),
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("github_pat_", 20),
    ("glpat-", 20),
    ("xoxb-", 10),
    ("xoxp-", 10),
    ("xoxa-", 10),
    ("xoxr-", 10),
    ("xoxs-", 10),
    ("xapp-", 10),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("npm_", 30),
    ("sk_live_", 16),
    ("SG.", 20),
    ("sk-ant-", 20),
    ("sk-", 20),
    ("hf_", 30),
];

/// Paths of URLs that carry their secret in the path itself: everything
/// after the marker is hidden.
const SECRET_PATHS: [&str; 4] = [
    "hooks.slack.com/services/",
    "discord.com/api/webhooks/",
    "discordapp.com/api/webhooks/",
    "api.telegram.org/bot",
];

fn is_token_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
}

/// Tokens recognisable by their shape, and secrets carried in a URL path:
/// GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid, OpenAI,
/// Anthropic and Hugging Face keys, Slack
/// and Discord webhooks, Telegram bot tokens. The prefix is kept, so the
/// kind of token can still be read.
fn mask_known_tokens(text: &str) -> String {
    let mut output = text.to_string();
    for (prefix, least) in TOKEN_PREFIXES {
        let mut searched = 0;
        while let Some(found) = output[searched..].find(prefix) {
            let start = searched + found;
            let at_boundary = output[..start]
                .chars()
                .next_back()
                .is_none_or(|character| !character.is_ascii_alphanumeric());
            let token_start = start + prefix.len();
            let length = output[token_start..]
                .find(|character: char| !is_token_character(character))
                .unwrap_or(output.len() - token_start);
            if at_boundary && length >= least {
                output.replace_range(token_start..token_start + length, MASK);
                searched = token_start + MASK.len();
            } else {
                searched = token_start;
            }
        }
    }
    for marker in SECRET_PATHS {
        let mut searched = 0;
        while let Some(found) = output[searched..].find(marker) {
            let start = searched + found + marker.len();
            let end = output[start..]
                .find(|character: char| ends_value(character) || matches!(character, '?' | '#'))
                .map_or(output.len(), |end| start + end);
            if end > start {
                output.replace_range(start..end, MASK);
            }
            searched = start + MASK.len().min(end - start);
        }
    }
    output
}

/// The text with every secret it carries replaced by `***`.
pub(crate) fn redact(text: &str) -> String {
    let text = mask_slash_password(&mask_pairs(&mask_user_info(text)));
    mask_known_tokens(&mask_authorization(&mask_headers(&mask_options(&text))))
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn passwords_in_urls_are_hidden_and_the_rest_is_kept() {
        assert_eq!(
            redact("postgres://app:s3cret@db.internal:5432/orders?sslmode=require"),
            "postgres://app:***@db.internal:5432/orders?sslmode=require"
        );
        assert_eq!(
            redact("https://ghp_abcdef@github.com/org/repo.git"),
            "https://***@github.com/org/repo.git"
        );
        assert_eq!(
            redact("https://api.example.com/users/a@b"),
            "https://api.example.com/users/a@b"
        );
        assert_eq!(
            redact("jdbc:mysql://root:hunter2@db:3306/app"),
            "jdbc:mysql://root:***@db:3306/app"
        );
    }

    #[test]
    fn secrets_in_query_strings_are_hidden() {
        assert_eq!(
            redact("https://api.example.com/v1?user=bob&api_key=abc123&page=2"),
            "https://api.example.com/v1?user=bob&api_key=***&page=2"
        );
        assert_eq!(
            redact(
                "https://bucket.s3.amazonaws.com/k?X-Amz-Signature=deadbeef&X-Amz-Credential=AKIA"
            ),
            "https://bucket.s3.amazonaws.com/k?X-Amz-Signature=***&X-Amz-Credential=***"
        );
        assert_eq!(
            redact("https://x.example.com/?sig=abc"),
            "https://x.example.com/?sig=***"
        );
    }

    #[test]
    fn secrets_in_connection_strings_are_hidden() {
        assert_eq!(
            redact("Server=db;Database=app;User Id=sa;Password=p@ss w0rd;Encrypt=true"),
            "Server=db;Database=app;User Id=sa;Password=***;Encrypt=true"
        );
        assert_eq!(
            redact(
                "DefaultEndpointsProtocol=https;AccountName=acme;AccountKey=abc==;EndpointSuffix=core.windows.net"
            ),
            "DefaultEndpointsProtocol=https;AccountName=acme;AccountKey=***;EndpointSuffix=core.windows.net"
        );
        assert_eq!(
            redact("host=db.internal port=5432 user=app password=secret dbname=x"),
            "host=db.internal port=5432 user=app password=*** dbname=x"
        );
        assert_eq!(redact("Data Source=db;Pwd=x"), "Data Source=db;Pwd=***");
    }

    #[test]
    fn other_forms_of_credentials_are_hidden() {
        assert_eq!(redact("scott/tiger@orcl"), "scott/***@orcl");
        assert_eq!(
            redact("Authorization: Bearer eyJhbGciOi.abc.def"),
            "Authorization: Bearer ***"
        );
    }

    #[test]
    fn credentials_on_command_lines_are_hidden() {
        assert_eq!(redact("mysql -uroot -pS3cret db"), "mysql -uroot -p*** db");
        assert_eq!(
            redact("/usr/bin/mysqldump -u app -p'S3cret' shop"),
            "/usr/bin/mysqldump -u app -p*** shop"
        );
        assert_eq!(
            redact("curl -u admin:S3cret https://api.example.com/x"),
            "curl -u admin:*** https://api.example.com/x"
        );
        assert_eq!(
            redact("curl --user 'admin:S3cret' https://api.example.com/x"),
            "curl --user 'admin:***' https://api.example.com/x"
        );
        assert_eq!(
            redact("psql --password S3cret --host db"),
            "psql --password *** --host db"
        );
        assert_eq!(
            redact("vault login --token=s.abc"),
            "vault login --token=***"
        );
        // -p is the port for ssh, and a flag for mkdir: left alone.
        assert_eq!(redact("ssh -p2222 deploy@host"), "ssh -p2222 deploy@host");
        assert_eq!(redact("mkdir -p /tmp/x"), "mkdir -p /tmp/x");
    }

    #[test]
    fn credentials_in_headers_are_hidden_whatever_the_scheme() {
        assert_eq!(
            redact("curl -H 'Authorization: token S3cret' https://api.github.com/user"),
            "curl -H 'Authorization: token ***' https://api.github.com/user"
        );
        assert_eq!(redact("Authorization: S3cret"), "Authorization: ***");
        assert_eq!(
            redact("curl -H \"X-Api-Key: S3cret\" https://api.example.com"),
            "curl -H \"X-Api-Key: ***\" https://api.example.com"
        );
        assert_eq!(
            redact("Content-Type: application/json"),
            "Content-Type: application/json"
        );
    }

    #[test]
    fn tokens_known_by_their_shape_are_hidden() {
        assert_eq!(
            redact("git clone git@github.com:o/r ghp_0123456789abcdefghijABCDEFGHIJ"),
            "git clone git@github.com:o/r ghp_***"
        );
        assert_eq!(redact("aws_key AKIAIOSFODNN7EXAMPLE"), "aws_key AKIA***");
        // The key given to an LLM client in place of its endpoint.
        assert_eq!(redact("sk-proj-0123456789abcdefghijKLMN"), "sk-***");
        assert_eq!(redact("sk-ant-api03-0123456789abcdefghij"), "sk-ant-***");
        assert_eq!(redact("hf_0123456789abcdefghijABCDEFGHIJ"), "hf_***");
        assert_eq!(
            redact("https://hooks.slack.com/services/T000/B000/XXXXXXXX"),
            "https://hooks.slack.com/services/***"
        );
        assert_eq!(
            redact("https://api.telegram.org/bot123456:ABC-DEF/sendMessage"),
            "https://api.telegram.org/bot***"
        );
        assert_eq!(
            redact("https://discord.com/api/webhooks/1234/abcd?wait=true"),
            "https://discord.com/api/webhooks/***?wait=true"
        );
        // A word that merely starts like a prefix is kept.
        assert_eq!(redact("TASKIA ghp_short"), "TASKIA ghp_short");
    }

    #[test]
    fn characters_of_several_bytes_around_a_key_are_kept_whole() {
        // A no-break space, a dash and a letter outside ASCII next to the key.
        assert_eq!(redact("-u\u{a0}password=S3cret"), "-u\u{a0}password=***");
        assert_eq!(
            redact("Server=db;\u{a0}Password=S3cret"),
            "Server=db;\u{a0}Password=***"
        );
        assert_eq!(redact("a=1 \u{a0}b=2"), "a=1 \u{a0}b=2");
        assert_eq!(redact("—X-Api-Key: S3cret"), "—X-Api-Key: ***");
        assert_eq!(redact("é: x"), "é: x");
    }

    #[test]
    fn text_without_secrets_is_unchanged() {
        for text in [
            "https://api.example.com/v1/items",
            "db.internal:5432",
            "deploy@host.internal",
            "user@h:/tmp",
            "ls -la",
            "Server=db;Database=app;Trusted_Connection=yes;",
            "",
        ] {
            assert_eq!(redact(text), text);
        }
    }
}
