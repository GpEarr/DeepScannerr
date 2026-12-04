//! JavaScript and TypeScript, which share almost every node.

use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, children, field, line, string, text,
};
use super::flow::Controls;

pub(super) struct JavaScript {
    grammar: Grammar,
}

enum Grammar {
    JavaScript,
    TypeScript,
    Tsx,
}

impl JavaScript {
    pub(super) fn for_path(path: &str, typescript: bool) -> Self {
        let grammar = if !typescript {
            // The JavaScript grammar reads JSX too.
            Grammar::JavaScript
        } else if path.to_ascii_lowercase().ends_with(".tsx") {
            Grammar::Tsx
        } else {
            Grammar::TypeScript
        };
        JavaScript { grammar }
    }
}

const STRING_CONTENT: &[&str] = &["string_fragment"];

/// The module a `require('x')` or `import('x')` call loads.
fn required(node: Node, source: &str) -> Option<String> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = field(node, "function")?;
    matches!(text(function, source), "require" | "import").then_some(())?;
    let argument = *children(field(node, "arguments")?).first()?;
    match string(argument, source, STRING_CONTENT) {
        Literal::Text(module) if argument.kind() == "string" => Some(module_name(&module)),
        _ => None,
    }
}

/// Node's own modules can be written with a `node:` prefix.
fn module_name(specifier: &str) -> String {
    specifier
        .strip_prefix("node:")
        .unwrap_or(specifier)
        .to_string()
}

fn is_this(node: Node) -> bool {
    node.kind() == "this"
}

impl Language for JavaScript {
    fn grammar(&self) -> tree_sitter::Language {
        match self.grammar {
            Grammar::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Grammar::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Grammar::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_statement"],
            switches: &["switch_statement"],
            arms: &["switch_case", "switch_default"],
            switches_are_exhaustive: false,
            break_ends_case: true,
            loops: &[
                "for_statement",
                "for_in_statement",
                "while_statement",
                "do_statement",
            ],
            tries: &["try_statement"],
            catches: &["catch_clause"],
            finallies: &["finally_clause"],
            returns: &["return_statement"],
            throws: &["throw_statement"],
            breaks: &["break_statement"],
            continues: &["continue_statement"],
            propagates: &[],
        };
        &CONTROLS
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        let first = || match children(node).first() {
            Some(inner) => Shape::Wrapped(*inner),
            None => Shape::Other,
        };
        match node.kind() {
            "identifier"
            | "type_identifier"
            | "property_identifier"
            | "private_property_identifier" => Shape::Name(text(node, source).to_string()),
            "member_expression" => {
                let (Some(object), Some(property)) =
                    (field(node, "object"), field(node, "property"))
                else {
                    return Shape::Other;
                };
                let name = text(property, source).to_string();
                if is_this(object) {
                    Shape::Name(name)
                } else {
                    Shape::Member { object, name }
                }
            }
            "nested_type_identifier" => match (field(node, "module"), field(node, "name")) {
                (Some(object), Some(name)) => Shape::Member {
                    object,
                    name: text(name, source).to_string(),
                },
                _ => Shape::Other,
            },
            "call_expression" => {
                if let Some(module) = required(node, source) {
                    return Shape::Root(module);
                }
                match field(node, "function") {
                    Some(function) => Shape::Call {
                        function: Box::new(self.shape(function, source)),
                        arguments: field(node, "arguments"),
                        returns: Returns::Unknown,
                    },
                    None => Shape::Other,
                }
            }
            "new_expression" => match field(node, "constructor") {
                Some(constructor) => Shape::Call {
                    function: Box::new(self.shape(constructor, source)),
                    arguments: field(node, "arguments"),
                    returns: Returns::Constructed,
                },
                None => Shape::Other,
            },
            "generic_type" => match field(node, "name") {
                Some(name) => Shape::Wrapped(name),
                None => Shape::Other,
            },
            "await_expression"
            | "parenthesized_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression"
            | "type_annotation" => first(),
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        match node.kind() {
            "string" | "template_string" => string(node, source, STRING_CONTENT),
            "binary_expression" => {
                let plus =
                    field(node, "operator").is_some_and(|operator| text(operator, source) == "+");
                match (plus, field(node, "left"), field(node, "right")) {
                    (true, Some(left), Some(right)) => Literal::Concatenation(left, right),
                    _ => Literal::Other,
                }
            }
            "array" => Literal::List(children(node)),
            "parenthesized_expression" | "as_expression" | "non_null_expression" => {
                match children(node).first() {
                    Some(inner) => Literal::Wrapped(*inner),
                    None => Literal::Other,
                }
            }
            _ => Literal::Other,
        }
    }

    fn import(&self, node: Node, source: &str, scope: &mut Scope) {
        match node.kind() {
            "import_statement" => {
                let Some(specifier) = field(node, "source") else {
                    return;
                };
                let Literal::Text(specifier) = string(specifier, source, STRING_CONTENT) else {
                    return;
                };
                let module = module_name(&specifier);
                scope.module(&module, line(node));
                let Some(clause) = children(node)
                    .into_iter()
                    .find(|child| child.kind() == "import_clause")
                else {
                    return;
                };
                for part in children(clause) {
                    match part.kind() {
                        // import name from 'module'
                        "identifier" => scope.bring(text(part, source), &module),
                        // import * as name from 'module'
                        "namespace_import" => {
                            if let Some(name) = children(part).first() {
                                scope.bring(text(*name, source), &module);
                            }
                        }
                        // import { a, b as c } from 'module'
                        "named_imports" => {
                            for specifier in children(part) {
                                let Some(name) = field(specifier, "name") else {
                                    continue;
                                };
                                let local = field(specifier, "alias").unwrap_or(name);
                                scope.bring(
                                    text(local, source),
                                    &format!("{module}.{}", text(name, source)),
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            // const name = require('module'), const { a, b: c } = require('module')
            "variable_declarator" => {
                let Some(module) = field(node, "value").and_then(|value| required(value, source))
                else {
                    return;
                };
                scope.module(&module, line(node));
                let Some(name) = field(node, "name") else {
                    return;
                };
                match name.kind() {
                    "identifier" => scope.bring(text(name, source), &module),
                    "object_pattern" => {
                        for property in children(name) {
                            match property.kind() {
                                "shorthand_property_identifier_pattern" => {
                                    let member = text(property, source);
                                    scope.bring(member, &format!("{module}.{member}"));
                                }
                                "pair_pattern" => {
                                    if let (Some(key), Some(value)) =
                                        (field(property, "key"), field(property, "value"))
                                    {
                                        scope.bring(
                                            text(value, source),
                                            &format!("{module}.{}", text(key, source)),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            // A bare require('module') or import('module').
            "call_expression" => {
                let declared = node
                    .parent()
                    .is_some_and(|parent| parent.kind() == "variable_declarator");
                if let (false, Some(module)) = (declared, required(node, source)) {
                    scope.module(&module, line(node));
                }
            }
            _ => {}
        }
    }

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>> {
        let name_of = |target: Node| match self.shape(target, source) {
            Shape::Name(name) => Some(name),
            _ => None,
        };
        let (name, declared, value) = match node.kind() {
            "variable_declarator" | "public_field_definition" | "field_definition" => (
                field(node, "name").or_else(|| field(node, "property")),
                field(node, "type"),
                field(node, "value"),
            ),
            "assignment_expression" => (field(node, "left"), None, field(node, "right")),
            "required_parameter" | "optional_parameter" => {
                (field(node, "pattern"), field(node, "type"), None)
            }
            _ => return Vec::new(),
        };
        match name.and_then(name_of) {
            Some(name) => vec![Binding {
                name,
                declared,
                value,
            }],
            None => Vec::new(),
        }
    }

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)> {
        let kind = match node.kind() {
            "function_declaration" | "generator_function_declaration" => SymbolKind::Function,
            "class_declaration" | "abstract_class_declaration" => SymbolKind::Class,
            "method_definition" | "method_signature" | "abstract_method_signature" => {
                SymbolKind::Method
            }
            "interface_declaration" => SymbolKind::Interface,
            "enum_declaration" => SymbolKind::Enum,
            "internal_module" | "module" => SymbolKind::Module,
            // const name = () => …, const name = function () …
            "variable_declarator" => {
                let value = field(node, "value")?;
                matches!(
                    value.kind(),
                    "arrow_function" | "function_expression" | "generator_function"
                )
                .then_some(SymbolKind::Function)?
            }
            _ => return None,
        };
        let name = field(node, "name")?;
        matches!(
            name.kind(),
            "identifier"
                | "type_identifier"
                | "property_identifier"
                | "private_property_identifier"
                | "string"
                | "nested_identifier"
        )
        .then(|| {
            (
                kind,
                text(name, source).trim_matches(['"', '\'']).to_string(),
            )
        })
    }

    fn markers<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        // `@Controller() export class X`: the decorator is on the export.
        let exported = node
            .parent()
            .filter(|parent| parent.kind() == "export_statement");
        let mut markers: Vec<Node<'t>> = exported
            .into_iter()
            .chain([node])
            .flat_map(children)
            .filter(|child| child.kind() == "decorator")
            .collect();
        // A decorator of a method may also be written before it, as a sibling.
        let mut previous = node.prev_sibling();
        while let Some(sibling) = previous.filter(|sibling| sibling.kind() == "decorator") {
            markers.push(sibling);
            previous = sibling.prev_sibling();
        }
        markers
    }

    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)> {
        let mut listed = Vec::new();
        for argument in children(arguments) {
            if argument.kind() == "comment" {
                continue;
            }
            listed.push((None, argument));
            // The properties of an options object are named arguments:
            // new Client({ host: 'db.internal' })
            if argument.kind() == "object" {
                for pair in children(argument) {
                    if let (true, Some(key), Some(value)) = (
                        pair.kind() == "pair",
                        field(pair, "key"),
                        field(pair, "value"),
                    ) {
                        let key = text(key, source).trim_matches(['"', '\'']).to_string();
                        listed.push((Some(key), value));
                    }
                }
            }
        }
        listed
    }

    fn environment(
        &self,
        node: Node,
        source: &str,
        _named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        let object = field(node, "object")?;
        matches!(text(object, source), "process.env" | "import.meta.env").then_some(())?;
        match node.kind() {
            // process.env.KEY
            "member_expression" => Some(text(field(node, "property")?, source).to_string()),
            // process.env['KEY']
            "subscript_expression" => {
                let index = field(node, "index")?;
                match string(index, source, STRING_CONTENT) {
                    Literal::Text(key) if index.kind() == "string" => Some(key),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
