use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, children, field, line, string, text,
};
use super::flow::Controls;
use super::python::before;

pub(super) struct CSharp;

const STRING_CONTENT: &[&str] = &[
    "string_literal_content",
    "string_content",
    "raw_string_content",
];

fn string_text(node: Node, source: &str) -> Option<String> {
    match node.kind() {
        "string_literal" | "raw_string_literal" => match string(node, source, STRING_CONTENT) {
            Literal::Text(text) => Some(text),
            _ => None,
        },
        // @"C:\path": no child holds the content.
        "verbatim_string_literal" => {
            let raw = text(node, source);
            let inner = raw.strip_prefix("@\"")?.strip_suffix('"')?;
            Some(inner.replace("\"\"", "\""))
        }
        _ => None,
    }
}

/// The last named child that is not the `name` field: the value of a
/// declarator, or the expression of an argument.
fn value_of<'t>(node: Node<'t>) -> Option<Node<'t>> {
    let name = field(node, "name");
    children(node)
        .into_iter()
        .rfind(|child| Some(*child) != name && child.kind() != "bracketed_argument_list")
}

impl Language for CSharp {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_c_sharp::LANGUAGE.into()
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_statement"],
            switches: &["switch_statement", "switch_expression"],
            arms: &["switch_section", "switch_expression_arm"],
            switches_are_exhaustive: false,
            break_ends_case: true,
            loops: &[
                "for_statement",
                "foreach_statement",
                "while_statement",
                "do_statement",
            ],
            tries: &["try_statement"],
            catches: &["catch_clause"],
            finallies: &["finally_clause"],
            returns: &["return_statement"],
            throws: &["throw_statement", "throw_expression"],
            breaks: &["break_statement"],
            continues: &["continue_statement"],
            propagates: &[],
            names: &["identifier", "member_access_expression"],
            assignments: &["assignment_expression"],
        };
        &CONTROLS
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        let first = || match children(node).first() {
            Some(inner) => Shape::Wrapped(*inner),
            None => Shape::Other,
        };
        let member = |object: Option<Node<'t>>, name: Option<Node<'t>>| match (object, name) {
            (Some(object), Some(name)) => {
                let name = match name.kind() {
                    // Method<T>: the name is its first child.
                    "generic_name" => children(name)
                        .first()
                        .map(|identifier| text(*identifier, source))
                        .unwrap_or_default(),
                    _ => text(name, source),
                }
                .to_string();
                if matches!(object.kind(), "this_expression" | "this") {
                    Shape::Name(name)
                } else {
                    Shape::Member { object, name }
                }
            }
            _ => Shape::Other,
        };
        match node.kind() {
            "identifier" => Shape::Name(text(node, source).to_string()),
            "generic_name" => first(),
            "member_access_expression" => member(field(node, "expression"), field(node, "name")),
            "qualified_name" => member(field(node, "qualifier"), field(node, "name")),
            "invocation_expression" => match field(node, "function") {
                Some(function) => Shape::Call {
                    function: Box::new(self.shape(function, source)),
                    arguments: field(node, "arguments"),
                    returns: Returns::Unknown,
                },
                None => Shape::Other,
            },
            "object_creation_expression" => match field(node, "type") {
                Some(kind) => Shape::Call {
                    function: Box::new(self.shape(kind, source)),
                    arguments: field(node, "arguments"),
                    returns: Returns::Constructed,
                },
                None => Shape::Other,
            },
            "cast_expression" => match field(node, "value") {
                Some(value) => Shape::Wrapped(value),
                None => Shape::Other,
            },
            "await_expression" | "parenthesized_expression" | "nullable_type" => first(),
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        if let Some(text) = string_text(node, source) {
            return Literal::Text(text);
        }
        match node.kind() {
            "interpolated_string_expression" => string(node, source, STRING_CONTENT),
            "binary_expression" => {
                let plus =
                    field(node, "operator").is_some_and(|operator| text(operator, source) == "+");
                match (plus, field(node, "left"), field(node, "right")) {
                    (true, Some(left), Some(right)) => Literal::Concatenation(left, right),
                    _ => Literal::Other,
                }
            }
            // string.Format("http://{0}/path", host)
            "invocation_expression" => {
                let formats = field(node, "function").is_some_and(|function| {
                    matches!(text(function, source), "string.Format" | "String.Format")
                });
                let format = field(node, "arguments")
                    .and_then(|arguments| children(arguments).first().copied())
                    .and_then(value_of)
                    .and_then(|first| string_text(first, source));
                match (formats, format) {
                    (true, Some(format)) => Literal::Template(before(&format, '{')),
                    _ => Literal::Other,
                }
            }
            "parenthesized_expression" => match children(node).first() {
                Some(inner) => Literal::Wrapped(*inner),
                None => Literal::Other,
            },
            _ => Literal::Other,
        }
    }

    fn import(&self, node: Node, source: &str, scope: &mut Scope) {
        if node.kind() != "using_directive" {
            return;
        }
        let Some(target) = children(node)
            .into_iter()
            .rfind(|child| matches!(child.kind(), "qualified_name" | "identifier"))
        else {
            return;
        };
        let namespace = text(target, source);
        scope.module(namespace, line(node));
        match field(node, "name") {
            // using Alias = Some.Namespace;
            Some(alias) if alias != target => scope.bring(text(alias, source), namespace),
            // using Some.Namespace; and using static Some.Type;
            _ => scope.wildcard(namespace),
        }
    }

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>> {
        // `var` asks the compiler for the type: it states none.
        let stated = |kind: Option<Node<'t>>| kind.filter(|kind| kind.kind() != "implicit_type");
        match node.kind() {
            "variable_declaration" => children(node)
                .into_iter()
                .filter(|child| child.kind() == "variable_declarator")
                .filter_map(|declarator| {
                    Some(Binding {
                        name: text(field(declarator, "name")?, source).to_string(),
                        declared: stated(field(node, "type")),
                        value: value_of(declarator),
                        written: None,
                    })
                })
                .collect(),
            "parameter" | "property_declaration" => match field(node, "name") {
                Some(name) => vec![Binding {
                    name: text(name, source).to_string(),
                    declared: stated(field(node, "type")),
                    value: None,
                    written: None,
                }],
                None => Vec::new(),
            },
            "assignment_expression" => {
                let name = field(node, "left").and_then(|left| match self.shape(left, source) {
                    Shape::Name(name) => Some(name),
                    _ => None,
                });
                match name {
                    Some(name) => vec![Binding {
                        name,
                        declared: None,
                        value: field(node, "right"),
                        written: None,
                    }],
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)> {
        let kind = match node.kind() {
            "class_declaration" | "record_declaration" => SymbolKind::Class,
            "interface_declaration" => SymbolKind::Interface,
            "struct_declaration" => SymbolKind::Struct,
            "enum_declaration" => SymbolKind::Enum,
            "method_declaration" | "constructor_declaration" => SymbolKind::Method,
            "local_function_statement" => SymbolKind::Function,
            "namespace_declaration" | "file_scoped_namespace_declaration" => SymbolKind::Module,
            _ => return None,
        };
        Some((kind, text(field(node, "name")?, source).to_string()))
    }

    fn starts(&self, node: Node, _source: &str) -> bool {
        // Statements outside any type are the program itself.
        node.kind() == "global_statement"
    }

    fn markers<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        children(node)
            .into_iter()
            .filter(|child| child.kind() == "attribute_list")
            .flat_map(children)
            .filter(|child| child.kind() == "attribute")
            .collect()
    }

    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)> {
        children(arguments)
            .into_iter()
            .filter(|argument| argument.kind() == "argument")
            .filter_map(|argument| {
                let name = field(argument, "name").map(|name| text(name, source).to_string());
                Some((name, value_of(argument)?))
            })
            .collect()
    }

    fn environment(
        &self,
        node: Node,
        source: &str,
        _named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        let first_string = |arguments: Node| {
            let first = *children(arguments).first()?;
            string_text(value_of(first).unwrap_or(first), source)
        };
        match node.kind() {
            "invocation_expression" => {
                let function = text(field(node, "function")?, source);
                let key = first_string(field(node, "arguments")?)?;
                if function.ends_with("Environment.GetEnvironmentVariable") {
                    Some(key)
                } else if function.ends_with(".GetConnectionString") {
                    Some(format!("ConnectionStrings:{key}"))
                } else {
                    None
                }
            }
            // ConfigurationManager.AppSettings["key"], Configuration["key"]
            "element_access_expression" => {
                let target = text(field(node, "expression")?, source);
                let last = target.rsplit('.').next()?.trim_start_matches('_');
                let key = first_string(
                    children(node)
                        .into_iter()
                        .find(|child| child.kind() == "bracketed_argument_list")?,
                )?;
                match last {
                    "AppSettings" => Some(key),
                    "ConnectionStrings" => Some(format!("ConnectionStrings:{key}")),
                    _ if last.eq_ignore_ascii_case("configuration")
                        || last.eq_ignore_ascii_case("config") =>
                    {
                        Some(key)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
