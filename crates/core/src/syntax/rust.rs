use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, child_of_kind, children, field, line,
    string, text,
};
use super::flow::Controls;
use super::python::before;

pub(super) struct Rust;

const STRING_CONTENT: &[&str] = &["string_content"];

fn string_text(node: Node, source: &str) -> Option<String> {
    match string(node, source, STRING_CONTENT) {
        Literal::Text(text) if matches!(node.kind(), "string_literal" | "raw_string_literal") => {
            Some(text)
        }
        _ => None,
    }
}

/// The first string literal inside the arguments of a macro.
fn macro_string(node: Node, source: &str) -> Option<String> {
    let tokens = child_of_kind(node, "token_tree")?;
    string_text(*children(tokens).first()?, source)
}

/// The source with the arguments of its macros opened: `assert!(x(y))`
/// written `assert (x(y))`, which parses as a call, so that the calls
/// written among the arguments are seen. Each byte keeps its place. Gives
/// the lines the arguments span and the names of the macros opened, or
/// nothing when the source has no such macro.
pub(super) fn opened_macros(source: &str) -> Option<(String, Vec<u32>, Vec<String>)> {
    let mut opened = source.to_string();
    let mut lines = Vec::new();
    let mut names = Vec::new();
    // A macro inside the arguments of another is seen once that one is open.
    for _ in 0..3 {
        let tree = super::engine::parse(&tree_sitter_rust::LANGUAGE.into(), &opened)?;
        let mut bangs = Vec::new();
        super::engine::walk(&tree, |node| {
            if node.kind() != "macro_invocation" {
                return;
            }
            let Some(tokens) = child_of_kind(node, "token_tree") else {
                return;
            };
            let name = macro_name(node, &opened);
            if name == "macro_rules" || !text(tokens, &opened).starts_with(['(', '[']) {
                return;
            }
            let Some(bang) = opened[..tokens.start_byte()].rfind('!') else {
                return;
            };
            bangs.push(bang);
            names.push(name.rsplit("::").next().unwrap_or(name).to_string());
            lines.extend(line(tokens)..=super::engine::end_line(tokens));
        });
        if bangs.is_empty() {
            break;
        }
        let mut bytes = opened.into_bytes();
        for bang in bangs {
            bytes[bang] = b' ';
        }
        opened = String::from_utf8(bytes).ok()?;
    }
    (!lines.is_empty()).then_some((opened, lines, names))
}

fn macro_name<'t>(node: Node, source: &'t str) -> &'t str {
    field(node, "macro")
        .map(|name| text(name, source))
        .unwrap_or_default()
}

/// Records every name a `use` tree brings in, each under its full path.
fn bring_use_tree(node: Node, prefix: &str, source: &str, line: u32, scope: &mut Scope) {
    let join = |path: &str| {
        if prefix.is_empty() {
            path.to_string()
        } else {
            format!("{prefix}::{path}")
        }
    };
    let last = |path: &str| path.rsplit("::").next().unwrap_or(path).to_string();
    match node.kind() {
        "identifier" | "scoped_identifier" | "crate" | "super" => {
            let full = join(text(node, source));
            scope.bring(&last(&full), &full);
            scope.module(&full, line);
        }
        // use a::{self}: the module itself.
        "self" => {
            if !prefix.is_empty() {
                scope.bring(&last(prefix), prefix);
                scope.module(prefix, line);
            }
        }
        "use_as_clause" => {
            if let (Some(path), Some(alias)) = (field(node, "path"), field(node, "alias")) {
                let full = join(text(path, source));
                scope.bring(text(alias, source), &full);
                scope.module(&full, line);
            }
        }
        "scoped_use_list" => {
            let inner = match field(node, "path") {
                Some(path) => join(text(path, source)),
                None => prefix.to_string(),
            };
            if let Some(list) = field(node, "list") {
                for item in children(list) {
                    bring_use_tree(item, &inner, source, line, scope);
                }
            }
        }
        "use_list" => {
            for item in children(node) {
                bring_use_tree(item, prefix, source, line, scope);
            }
        }
        "use_wildcard" => {
            if let Some(path) = children(node).first() {
                let full = join(text(*path, source));
                scope.wildcard(&full);
                scope.module(&full, line);
            }
        }
        _ => {}
    }
}

impl Language for Rust {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_rust::LANGUAGE.into()
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_expression"],
            switches: &["match_expression"],
            arms: &["match_arm"],
            switches_are_exhaustive: true,
            break_ends_case: false,
            loops: &["for_expression", "while_expression", "loop_expression"],
            tries: &[],
            catches: &[],
            finallies: &[],
            returns: &["return_expression"],
            throws: &[],
            breaks: &["break_expression"],
            continues: &["continue_expression"],
            propagates: &["try_expression"],
            names: &["identifier", "field_expression"],
            assignments: &["assignment_expression", "compound_assignment_expr"],
        };
        &CONTROLS
    }

    fn separator(&self) -> &'static str {
        "::"
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        let first = || match children(node).first() {
            Some(inner) => Shape::Wrapped(*inner),
            None => Shape::Other,
        };
        let wrapped = |name: &str| match field(node, name) {
            Some(inner) => Shape::Wrapped(inner),
            None => Shape::Other,
        };
        match node.kind() {
            "identifier" | "type_identifier" | "field_identifier" | "crate" | "super" | "self" => {
                let name = text(node, source).to_string();
                // What a path starts with is a module or a type, whatever
                // variable has the same name.
                let starts_path = node.parent().is_some_and(|parent| {
                    matches!(
                        parent.kind(),
                        "scoped_identifier" | "scoped_type_identifier"
                    ) && field(parent, "path").is_some_and(|path| path.id() == node.id())
                });
                if starts_path {
                    Shape::Path(name)
                } else {
                    Shape::Name(name)
                }
            }
            "scoped_identifier" | "scoped_type_identifier" => {
                match (field(node, "path"), field(node, "name")) {
                    (Some(object), Some(name)) => Shape::Member {
                        object,
                        name: text(name, source).to_string(),
                    },
                    // ::name, from the root.
                    (None, Some(name)) => Shape::Name(text(name, source).to_string()),
                    _ => Shape::Other,
                }
            }
            "field_expression" => match (field(node, "value"), field(node, "field")) {
                (Some(object), Some(name)) => {
                    let name = text(name, source).to_string();
                    if object.kind() == "self" {
                        Shape::Name(name)
                    } else {
                        Shape::Member { object, name }
                    }
                }
                _ => Shape::Other,
            },
            "call_expression" => match field(node, "function") {
                Some(function) => {
                    // `Type::function(…)` usually builds a `Type`; what a
                    // method returns cannot be told from its name.
                    let returns = match function.kind() {
                        "scoped_identifier" | "generic_function" => Returns::Named,
                        _ => Returns::Unknown,
                    };
                    Shape::Call {
                        function: Box::new(self.shape(function, source)),
                        arguments: field(node, "arguments"),
                        returns,
                    }
                }
                None => Shape::Other,
            },
            "struct_expression" => match field(node, "name") {
                Some(name) => Shape::Call {
                    function: Box::new(self.shape(name, source)),
                    arguments: field(node, "body"),
                    returns: Returns::Constructed,
                },
                None => Shape::Other,
            },
            "generic_function" => wrapped("function"),
            "reference_expression" => wrapped("value"),
            "reference_type" | "generic_type" | "pointer_type" => wrapped("type"),
            "try_expression" | "await_expression" | "parenthesized_expression" => first(),
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        if let Some(text) = string_text(node, source) {
            return Literal::Text(text);
        }
        match node.kind() {
            // format!("http://{host}/path")
            "macro_invocation" if macro_name(node, source) == "format" => {
                match macro_string(node, source) {
                    Some(format) if format.contains('{') => Literal::Template(before(&format, '{')),
                    Some(format) => Literal::Text(format),
                    None => Literal::Other,
                }
            }
            "call_expression" => {
                let Some(function) = field(node, "function") else {
                    return Literal::Other;
                };
                // "text".to_string() and the like give the text itself.
                if function.kind() == "field_expression"
                    && field(function, "field").is_some_and(|name| {
                        matches!(
                            text(name, source),
                            "to_string" | "to_owned" | "into" | "as_str" | "clone"
                        )
                    })
                    && let Some(value) = field(function, "value")
                {
                    return Literal::Wrapped(value);
                }
                // String::from("text")
                let argument = field(node, "arguments")
                    .and_then(|arguments| children(arguments).first().copied());
                match (text(function, source), argument) {
                    ("String::from", Some(argument)) => Literal::Wrapped(argument),
                    _ => Literal::Other,
                }
            }
            "reference_expression" => match field(node, "value") {
                Some(value) => Literal::Wrapped(value),
                None => Literal::Other,
            },
            "array_expression" => Literal::List(children(node)),
            "parenthesized_expression" => match children(node).first() {
                Some(inner) => Literal::Wrapped(*inner),
                None => Literal::Other,
            },
            _ => Literal::Other,
        }
    }

    fn import(&self, node: Node, source: &str, scope: &mut Scope) {
        match node.kind() {
            "use_declaration" => {
                if let Some(tree) = field(node, "argument") {
                    bring_use_tree(tree, "", source, line(node), scope);
                }
            }
            "extern_crate_declaration" => {
                if let Some(name) = field(node, "name") {
                    let local = field(node, "alias").unwrap_or(name);
                    scope.bring(text(local, source), text(name, source));
                    scope.module(text(name, source), line(node));
                }
            }
            _ => {}
        }
    }

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>> {
        let (name, declared, value) = match node.kind() {
            "let_declaration" => (
                field(node, "pattern"),
                field(node, "type"),
                field(node, "value"),
            ),
            "const_item" | "static_item" => (
                field(node, "name"),
                field(node, "type"),
                field(node, "value"),
            ),
            "parameter" => (field(node, "pattern"), field(node, "type"), None),
            "field_declaration" => (field(node, "name"), field(node, "type"), None),
            _ => return Vec::new(),
        };
        match name {
            Some(name) if matches!(name.kind(), "identifier" | "field_identifier") => {
                vec![Binding {
                    name: text(name, source).to_string(),
                    declared,
                    value,
                    written: None,
                }]
            }
            _ => Vec::new(),
        }
    }

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)> {
        let kind = match node.kind() {
            "function_item" | "function_signature_item" => {
                // A function in an `impl` or a `trait` is a method.
                let owner = node.parent().and_then(|list| list.parent());
                let owned =
                    owner.is_some_and(|owner| matches!(owner.kind(), "impl_item" | "trait_item"));
                if owned {
                    SymbolKind::Method
                } else {
                    SymbolKind::Function
                }
            }
            "struct_item" | "union_item" => SymbolKind::Struct,
            "enum_item" => SymbolKind::Enum,
            "trait_item" => SymbolKind::Trait,
            "mod_item" => SymbolKind::Module,
            _ => return None,
        };
        Some((kind, text(field(node, "name")?, source).to_string()))
    }

    fn markers<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        // The attributes of an item are written before it, as its siblings.
        let mut markers = Vec::new();
        let mut previous = node.prev_sibling();
        while let Some(sibling) = previous {
            match sibling.kind() {
                "attribute_item" => markers.push(sibling),
                "line_comment" | "block_comment" => {}
                _ => break,
            }
            previous = sibling.prev_sibling();
        }
        markers.reverse();
        markers
    }

    fn container(&self, node: Node, source: &str) -> Option<String> {
        if !matches!(node.kind(), "function_item" | "function_signature_item") {
            return None;
        }
        let owner = node.parent()?.parent()?;
        if owner.kind() != "impl_item" {
            return None;
        }
        // `impl<T> fmt::Display for path::Wrapper<T>` gives `Wrapper`.
        let written = text(field(owner, "type")?, source);
        let plain = written.split('<').next().unwrap_or(written);
        let name = plain.rsplit("::").next().unwrap_or(plain);
        let name = name.trim_start_matches('&').trim();
        (!name.is_empty()).then(|| name.to_string())
    }

    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)> {
        children(arguments)
            .into_iter()
            .filter(|argument| !argument.kind().ends_with("comment"))
            .filter_map(|argument| match argument.kind() {
                // A field of a struct expression: host: "db".
                "field_initializer" => Some((
                    Some(text(field(argument, "field")?, source).to_string()),
                    field(argument, "value")?,
                )),
                "shorthand_field_initializer" | "base_field_initializer" => None,
                _ => Some((None, argument)),
            })
            .collect()
    }

    fn environment(
        &self,
        node: Node,
        source: &str,
        _named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        match node.kind() {
            // std::env::var("KEY")
            "call_expression" => {
                let function = text(field(node, "function")?, source);
                (function.ends_with("env::var") || function.ends_with("env::var_os"))
                    .then_some(())?;
                string_text(*children(field(node, "arguments")?).first()?, source)
            }
            // env!("KEY")
            "macro_invocation" => {
                matches!(macro_name(node, source), "env" | "option_env").then_some(())?;
                macro_string(node, source)
            }
            _ => None,
        }
    }

    fn result_type(&self, callee: &str) -> Option<String> {
        // `a::Type::function`: a capitalised segment before the last is a type.
        let (owner, _) = callee.rsplit_once("::")?;
        let kind = owner.rsplit("::").next()?;
        kind.starts_with(|first: char| first.is_uppercase())
            .then(|| owner.to_string())
    }
}
