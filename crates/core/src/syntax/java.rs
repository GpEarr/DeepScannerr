use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, child_of_kind, children, field, line,
    string, text,
};
use super::flow::Controls;
use super::python::before;

pub(super) struct Java;

const STRING_CONTENT: &[&str] = &["string_fragment", "multiline_string_fragment"];

fn string_text(node: Node, source: &str) -> Option<String> {
    match string(node, source, STRING_CONTENT) {
        Literal::Text(text) if node.kind() == "string_literal" => Some(text),
        _ => None,
    }
}

impl Language for Java {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    fn calls_variables(&self) -> bool {
        false
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_statement"],
            switches: &["switch_expression"],
            arms: &["switch_block_statement_group", "switch_rule"],
            switches_are_exhaustive: false,
            break_ends_case: true,
            loops: &[
                "for_statement",
                "enhanced_for_statement",
                "while_statement",
                "do_statement",
            ],
            tries: &["try_statement", "try_with_resources_statement"],
            catches: &["catch_clause"],
            finallies: &["finally_clause"],
            returns: &["return_statement"],
            throws: &["throw_statement"],
            breaks: &["break_statement"],
            continues: &["continue_statement"],
            propagates: &[],
            names: &["identifier", "field_access"],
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
                let name = text(name, source).to_string();
                if object.kind() == "this" {
                    Shape::Name(name)
                } else {
                    Shape::Member { object, name }
                }
            }
            _ => Shape::Other,
        };
        match node.kind() {
            "identifier" | "type_identifier" => Shape::Name(text(node, source).to_string()),
            "field_access" => member(field(node, "object"), field(node, "field")),
            "scoped_identifier" => member(field(node, "scope"), field(node, "name")),
            "scoped_type_identifier" => {
                let parts = children(node);
                member(parts.first().copied(), parts.last().copied())
            }
            "method_invocation" => {
                let Some(name) = field(node, "name") else {
                    return Shape::Other;
                };
                let function = match field(node, "object") {
                    Some(object) => member(Some(object), Some(name)),
                    None => Shape::Name(text(name, source).to_string()),
                };
                Shape::Call {
                    function: Box::new(function),
                    arguments: field(node, "arguments"),
                    returns: Returns::Unknown,
                }
            }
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
            "generic_type" | "parenthesized_expression" => first(),
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        match node.kind() {
            "string_literal" => string(node, source, STRING_CONTENT),
            "binary_expression" => {
                let plus =
                    field(node, "operator").is_some_and(|operator| text(operator, source) == "+");
                match (plus, field(node, "left"), field(node, "right")) {
                    (true, Some(left), Some(right)) => Literal::Concatenation(left, right),
                    _ => Literal::Other,
                }
            }
            // String.format("http://%s/path", host)
            "method_invocation" => {
                let formats = field(node, "object")
                    .is_some_and(|object| text(object, source) == "String")
                    && field(node, "name").is_some_and(|name| text(name, source) == "format");
                let format = field(node, "arguments")
                    .and_then(|arguments| children(arguments).first().copied())
                    .and_then(|first| string_text(first, source));
                match (formats, format) {
                    (true, Some(format)) => Literal::Template(before(&format, '%')),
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
        match node.kind() {
            // Every file sees java.lang without importing it.
            "program" => scope.wildcard("java.lang"),
            "import_declaration" => {
                let Some(name) = children(node)
                    .into_iter()
                    .find(|child| matches!(child.kind(), "scoped_identifier" | "identifier"))
                else {
                    return;
                };
                let full = text(name, source);
                scope.module(full, line(node));
                if child_of_kind(node, "asterisk").is_some() {
                    scope.wildcard(full);
                } else {
                    let last = full.rsplit('.').next().unwrap_or(full);
                    scope.bring(last, full);
                }
            }
            _ => {}
        }
    }

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>> {
        // `var` asks the compiler for the type: it states none.
        let stated = |kind: Option<Node<'t>>| kind.filter(|kind| text(*kind, source) != "var");
        match node.kind() {
            "local_variable_declaration" | "field_declaration" => {
                let mut cursor = node.walk();
                node.children_by_field_name("declarator", &mut cursor)
                    .filter_map(|declarator| {
                        Some(Binding {
                            name: text(field(declarator, "name")?, source).to_string(),
                            declared: stated(field(node, "type")),
                            value: field(declarator, "value"),
                            written: None,
                        })
                    })
                    .collect()
            }
            "formal_parameter" | "resource" => match field(node, "name") {
                Some(name) => vec![Binding {
                    name: text(name, source).to_string(),
                    declared: stated(field(node, "type")),
                    value: field(node, "value"),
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
            "interface_declaration" | "annotation_type_declaration" => SymbolKind::Interface,
            "enum_declaration" => SymbolKind::Enum,
            "method_declaration" | "constructor_declaration" => SymbolKind::Method,
            "package_declaration" => {
                let name = children(node)
                    .into_iter()
                    .find(|child| matches!(child.kind(), "scoped_identifier" | "identifier"))?;
                return Some((SymbolKind::Module, text(name, source).to_string()));
            }
            _ => return None,
        };
        Some((kind, text(field(node, "name")?, source).to_string()))
    }

    fn markers<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        children(node)
            .into_iter()
            .filter(|child| child.kind() == "modifiers")
            .flat_map(children)
            .filter(|child| matches!(child.kind(), "marker_annotation" | "annotation"))
            .collect()
    }

    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        _source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)> {
        children(arguments)
            .into_iter()
            .filter(|argument| !argument.kind().ends_with("comment"))
            .map(|argument| (None, argument))
            .collect()
    }

    fn environment(
        &self,
        node: Node,
        source: &str,
        _named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        (node.kind() == "method_invocation").then_some(())?;
        (text(field(node, "object")?, source) == "System").then_some(())?;
        matches!(text(field(node, "name")?, source), "getenv" | "getProperty").then_some(())?;
        string_text(*children(field(node, "arguments")?).first()?, source)
    }
}
