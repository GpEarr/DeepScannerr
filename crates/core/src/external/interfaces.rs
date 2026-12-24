//! The remote interfaces a project defines: the services of its `.proto` and
//! `.thrift` files and the Android interfaces of its `.aidl` files. The code
//! generated from them is often not in the repository, and a file may use a
//! client made elsewhere without naming a library: what tells the call is
//! the name of the method, which the definition gives.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use sha2::{Digest, Sha256};

use super::{Category, Evidence, ExternalCall, Pending};
use crate::shared::Origin;
use crate::syntax::Facts;

/// The endings of the files that define remote interfaces.
pub(crate) const EXTENSIONS: [&str; 3] = ["proto", "thrift", "aidl"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Grpc,
    Thrift,
    Binder,
}

impl Kind {
    fn library(self) -> &'static str {
        match self {
            Kind::Grpc => "gRPC service of the project",
            Kind::Thrift => "Thrift service of the project",
            Kind::Binder => "Android Binder",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Kind::Grpc => "interface-proto",
            Kind::Thrift => "interface-thrift",
            Kind::Binder => "interface-aidl",
        }
    }
}

/// A method some interface of the project defines.
#[derive(Debug)]
struct Method {
    kind: Kind,
    /// The interfaces that define it, as written.
    services: BTreeSet<String>,
    /// As the definition writes it.
    name: String,
}

/// The remote interfaces of a project, by the folded name of their methods.
#[derive(Debug, Default)]
pub(crate) struct Interfaces {
    methods: HashMap<String, Method>,
}

/// A name without its case and its underscores: `GetUser`, `getUser` and
/// `get_user` are the same method in the code generated for each language.
fn folded(name: &str) -> String {
    name.chars()
        .filter(|character| *character != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// How many words a name is made of: `SubscribeInbox`, `subscribe_inbox`.
fn words(name: &str) -> usize {
    let mut count = 0;
    let mut previous = '_';
    for character in name.chars() {
        if character != '_'
            && (previous == '_' || (character.is_uppercase() && !previous.is_uppercase()))
        {
            count += 1;
        }
        previous = character;
    }
    count
}

/// The words and the signs of a definition, without comments and strings.
fn tokens(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &text[at..];
        let character = rest.chars().next().unwrap_or(' ');
        let length = if rest.starts_with("//") || character == '#' {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else if character == '"' || character == '\'' {
            rest[1..].find(character).map_or(rest.len(), |end| end + 2)
        } else if character.is_alphanumeric() || character == '_' {
            let length = rest
                .find(|next: char| !next.is_alphanumeric() && next != '_')
                .unwrap_or(rest.len());
            found.push(&rest[..length]);
            length
        } else {
            let length = character.len_utf8();
            if !character.is_whitespace() {
                found.push(&rest[..length]);
            }
            length
        };
        at += length;
    }
    found
}

/// The interfaces of one file, each with its methods.
fn defined(kind: Kind, text: &str) -> Vec<(String, Vec<String>)> {
    let tokens = tokens(text);
    let keyword = match kind {
        Kind::Grpc | Kind::Thrift => "service",
        Kind::Binder => "interface",
    };
    let is_name = |token: &str| token.starts_with(|c: char| c.is_alphabetic() || c == '_');
    let mut found = Vec::new();
    let mut at = 0;
    while at + 1 < tokens.len() {
        if tokens[at] != keyword || !is_name(tokens[at + 1]) {
            at += 1;
            continue;
        }
        let service = tokens[at + 1].to_string();
        at += 2;
        // `service A extends base.B {`
        while at < tokens.len() && !matches!(tokens[at], "{" | ";" | "=") {
            at += 1;
        }
        if tokens.get(at) != Some(&"{") {
            continue;
        }
        let mut methods = Vec::new();
        let (mut braces, mut parentheses) = (0_usize, 0_usize);
        while at < tokens.len() {
            match tokens[at] {
                "{" => braces += 1,
                "}" => {
                    braces = braces.saturating_sub(1);
                    if braces == 0 {
                        break;
                    }
                }
                "(" => {
                    let named = braces == 1
                        && parentheses == 0
                        && is_name(tokens[at - 1])
                        && (kind != Kind::Grpc || tokens[at - 2] == "rpc")
                        // An annotation, `@EnforcePermission(…)`, and the
                        // exceptions of Thrift are no methods.
                        && tokens[at - 2] != "@"
                        && tokens[at - 1] != "throws";
                    if named {
                        methods.push(tokens[at - 1].to_string());
                    }
                    parentheses += 1;
                }
                ")" => parentheses = parentheses.saturating_sub(1),
                _ => {}
            }
            at += 1;
        }
        found.push((service, methods));
    }
    found
}

impl Interfaces {
    /// Reads the definitions, each with its path.
    pub(crate) fn read<'t>(files: impl IntoIterator<Item = (&'t str, &'t str)>) -> Interfaces {
        let mut methods: HashMap<String, Method> = HashMap::new();
        for (path, text) in files {
            let kind = match path.rsplit('.').next() {
                Some("proto") => Kind::Grpc,
                Some("thrift") => Kind::Thrift,
                _ => Kind::Binder,
            };
            for (service, names) in defined(kind, text) {
                for name in names {
                    let method = methods.entry(folded(&name)).or_insert_with(|| Method {
                        kind,
                        services: BTreeSet::new(),
                        name: name.clone(),
                    });
                    method.kind = method.kind.min(kind);
                    method.services.insert(service.clone());
                }
            }
        }
        Interfaces { methods }
    }

    /// `hash`, the one of a file, changed by what the interfaces are: what a
    /// file gives depends on them too. With none it is the same.
    pub(crate) fn salted(&self, hash: Vec<u8>) -> Vec<u8> {
        if self.methods.is_empty() {
            return hash;
        }
        let mut salted = Sha256::new();
        salted.update(&hash);
        for (key, method) in self.methods.iter().collect::<BTreeMap<_, _>>() {
            salted.update(format!("{key} {method:?}\n"));
        }
        salted.finalize().to_vec()
    }

    /// The method a call names, whatever the language: `GetUserAsync` of C#
    /// and `get_user` are `GetUser`.
    fn method(&self, name: &str) -> Option<&Method> {
        let key = folded(name);
        self.methods
            .get(&key)
            .or_else(|| self.methods.get(key.strip_suffix("async")?))
    }

    /// The calls of a source file that no rule recognises and that have the
    /// name of a method of an interface. A name of one or two words, such as
    /// `Get`, counts only in a file that names the interface.
    pub(super) fn calls(
        &self,
        path: &str,
        join: &str,
        text: &str,
        facts: &Facts,
        pending: &mut Vec<Pending>,
    ) {
        if self.methods.is_empty() {
            return;
        }
        let reported = pending
            .iter()
            .filter(|pending| pending.call.evidence != Evidence::Import)
            .map(|pending| pending.call.line)
            .collect::<BTreeSet<_>>();
        // Folded once, and only for a file that has a name to look up.
        let mut content: Option<String> = None;
        for call in &facts.calls {
            // A bare name is a function of the file, not a method of a client.
            let Some((_, last)) = call.callee.rsplit_once(join) else {
                continue;
            };
            let method = self.method(last).or_else(|| {
                // `stream.Recv()` after `stream = client.Subscribe(…)`.
                let from = call.from.as_ref()?;
                self.method(from.rsplit_once(join)?.1)
                    .filter(|_| super::communicates(last))
            });
            let Some(method) = method else {
                continue;
            };
            if reported.contains(&call.line) {
                continue;
            }
            let content = content.get_or_insert_with(|| folded(text));
            let service = method
                .services
                .iter()
                .find(|service| content.contains(&folded(service)));
            if service.is_none() && words(&method.name) < 3 {
                continue;
            }
            let service = service.or(method.services.first());
            pending.push(Pending {
                call: ExternalCall {
                    file: path.to_string(),
                    line: call.line,
                    category: Category::Rpc,
                    library: method.kind.library().to_string(),
                    rule: method.kind.rule().to_string(),
                    evidence: Evidence::Call,
                    symbol: call.callee.clone(),
                    destination: None,
                    destination_state: super::DestinationState::Unresolved,
                    origin: Origin::Inferred,
                    detail: service.map(|service| {
                        format!(
                            "{} is a method of the interface {service}, \
                             which the project defines",
                            method.name
                        )
                    }),
                },
                key: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_methods_of_each_kind_of_definition_are_read() {
        let proto = "syntax = \"proto3\"; // service No {\nmessage service_x { int32 a = 1; }\n\
            service Inbox {\n  option (x) = { get: \"/a\" };\n  rpc GetItem(Req) returns (stream Res) { option (http) = { get: \"/v1\" }; }\n  rpc Drop (Req) returns (Res);\n}";
        assert_eq!(
            defined(Kind::Grpc, proto),
            [(
                "Inbox".to_string(),
                vec!["GetItem".to_string(), "Drop".to_string()]
            )]
        );
        let aidl = "package a.b;\nimport a.C;\ninterface IManager {\n  int getVersion() = 1;\n  oneway void reboot(boolean soft);\n  @Nullable List<C> all(in String[] names);\n}";
        assert_eq!(
            defined(Kind::Binder, aidl),
            [(
                "IManager".to_string(),
                vec![
                    "getVersion".to_string(),
                    "reboot".to_string(),
                    "all".to_string()
                ]
            )]
        );
        assert!(defined(Kind::Binder, "parcelable UserInfo;").is_empty());
        let thrift = "service Calc extends shared.Base {\n  i32 add(1:i32 a, 2:i32 b) throws (1:Bad e),\n  oneway void zip()\n}";
        assert_eq!(
            defined(Kind::Thrift, thrift),
            [(
                "Calc".to_string(),
                vec!["add".to_string(), "zip".to_string()]
            )]
        );
    }

    #[test]
    fn the_same_method_is_known_in_the_spelling_of_every_language() {
        assert_eq!(folded("GetUserName"), folded("get_user_name"));
        assert_eq!(words("GetUserName"), 3);
        assert_eq!(words("get_user"), 2);
        assert_eq!(words("reboot"), 1);
    }
}
