use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, children, field, line, text,
};
use super::flow::Controls;
use super::python::before;

pub(super) struct Go;

/// The text of a string literal, which Go never interpolates.
fn string_text(node: Node, source: &str) -> Option<String> {
    let raw = text(node, source);
    match node.kind() {
        "interpreted_string_literal" => Some(raw.trim_matches('"').to_string()),
        "raw_string_literal" => Some(raw.trim_matches('`').to_string()),
        _ => None,
    }
}

/// The name a package is used under when its import gives none: the last
/// element of its path, without a major-version suffix.
fn default_name(path: &str) -> String {
    let mut elements = path.rsplit('/');
    let mut last = elements.next().unwrap_or(path);
    // github.com/jackc/pgx/v5 is package pgx.
    let is_version = |element: &str| {
        element.len() > 1
            && element.starts_with('v')
            && element[1..]
                .chars()
                .all(|character| character.is_ascii_digit())
    };
    if is_version(last) {
        last = elements.next().unwrap_or(last);
    }
    // gopkg.in/yaml.v3 is package yaml.
    if let Some((name, version)) = last.rsplit_once('.')
        && is_version(version)
    {
        last = name;
    }
    // github.com/mattn/go-sqlite3 is package sqlite3.
    let last = last.strip_prefix("go-").unwrap_or(last);
    let last = last.strip_suffix("-go").unwrap_or(last);
    last.replace('-', "_")
}

/// The name of the receiver of the method a node is in: `s` in
/// `func (s *Server) Run()`.
fn receiver<'t>(node: Node, source: &'t str) -> Option<&'t str> {
    let mut current = node.parent();
    while let Some(ancestor) = current {
        if ancestor.kind() == "method_declaration" {
            let parameter = *children(field(ancestor, "receiver")?).first()?;
            return Some(text(field(parameter, "name")?, source));
        }
        current = ancestor.parent();
    }
    None
}

impl Language for Go {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_go::LANGUAGE.into()
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_statement"],
            switches: &[
                "expression_switch_statement",
                "type_switch_statement",
                "select_statement",
            ],
            arms: &[
                "expression_case",
                "type_case",
                "communication_case",
                "default_case",
            ],
            switches_are_exhaustive: false,
            break_ends_case: true,
            loops: &["for_statement"],
            tries: &[],
            catches: &[],
            finallies: &[],
            returns: &["return_statement"],
            throws: &[],
            breaks: &["break_statement"],
            continues: &["continue_statement"],
            propagates: &[],
            names: &["identifier", "selector_expression"],
            assignments: &["assignment_statement"],
        };
        &CONTROLS
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        let first = || match children(node).first() {
            Some(inner) => Shape::Wrapped(*inner),
            None => Shape::Other,
        };
        match node.kind() {
            "identifier" | "type_identifier" | "package_identifier" | "field_identifier" => {
                Shape::Name(text(node, source).to_string())
            }
            "selector_expression" => {
                let (Some(object), Some(name)) = (field(node, "operand"), field(node, "field"))
                else {
                    return Shape::Other;
                };
                let name = text(name, source).to_string();
                // `s.db` in a method of `s` is the field `db` of its type.
                let own_field = object.kind() == "identifier"
                    && receiver(node, source) == Some(text(object, source));
                if own_field {
                    Shape::Name(name)
                } else {
                    Shape::Member { object, name }
                }
            }
            "qualified_type" => match (field(node, "package"), field(node, "name")) {
                (Some(object), Some(name)) => Shape::Member {
                    object,
                    name: text(name, source).to_string(),
                },
                _ => Shape::Other,
            },
            "call_expression" => match field(node, "function") {
                Some(function) => Shape::Call {
                    function: Box::new(self.shape(function, source)),
                    arguments: field(node, "arguments"),
                    returns: Returns::Unknown,
                },
                None => Shape::Other,
            },
            // http.Client{Timeout: t}
            "composite_literal" => match field(node, "type") {
                Some(kind) => Shape::Call {
                    function: Box::new(self.shape(kind, source)),
                    arguments: field(node, "body"),
                    returns: Returns::Constructed,
                },
                None => Shape::Other,
            },
            "generic_type" => match field(node, "type") {
                Some(kind) => Shape::Wrapped(kind),
                None => Shape::Other,
            },
            "unary_expression" => match field(node, "operand") {
                Some(operand) => Shape::Wrapped(operand),
                None => Shape::Other,
            },
            "pointer_type"
            | "parenthesized_expression"
            | "parenthesized_type"
            | "literal_element" => first(),
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        if let Some(text) = string_text(node, source) {
            return Literal::Text(text);
        }
        match node.kind() {
            "binary_expression" => {
                let plus =
                    field(node, "operator").is_some_and(|operator| text(operator, source) == "+");
                match (plus, field(node, "left"), field(node, "right")) {
                    (true, Some(left), Some(right)) => Literal::Concatenation(left, right),
                    _ => Literal::Other,
                }
            }
            // fmt.Sprintf("http://%s/path", host)
            "call_expression" => {
                let formats = field(node, "function")
                    .is_some_and(|function| text(function, source) == "fmt.Sprintf");
                let format = field(node, "arguments")
                    .and_then(|arguments| children(arguments).first().copied())
                    .and_then(|first| string_text(first, source));
                match (formats, format) {
                    (true, Some(format)) => Literal::Template(before(&format, '%')),
                    _ => Literal::Other,
                }
            }
            "parenthesized_expression" | "literal_element" => match children(node).first() {
                Some(inner) => Literal::Wrapped(*inner),
                None => Literal::Other,
            },
            _ => Literal::Other,
        }
    }

    fn import(&self, node: Node, source: &str, scope: &mut Scope) {
        if node.kind() != "import_spec" {
            return;
        }
        let Some(path) = field(node, "path").and_then(|path| string_text(path, source)) else {
            return;
        };
        scope.module(&path, line(node));
        match field(node, "name") {
            Some(name) => match name.kind() {
                // Imported only for its side effects.
                "blank_identifier" => {}
                "dot" => scope.wildcard(&path),
                _ => scope.bring(text(name, source), &path),
            },
            None => scope.bring(&default_name(&path), &path),
        }
    }

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>> {
        let identifiers = |list: Node<'t>| {
            children(list)
                .into_iter()
                .map(|name| (name.kind() == "identifier").then(|| text(name, source).to_string()))
                .collect::<Vec<_>>()
        };
        let named = |node: Node<'t>| {
            let mut cursor = node.walk();
            node.children_by_field_name("name", &mut cursor)
                .map(|name| text(name, source).to_string())
                .collect::<Vec<_>>()
        };
        match node.kind() {
            // a, b := x, y   and   value, err := call()
            "short_var_declaration" | "assignment_statement" => {
                let (Some(left), Some(right)) = (field(node, "left"), field(node, "right")) else {
                    return Vec::new();
                };
                let values = children(right);
                identifiers(left)
                    .into_iter()
                    .enumerate()
                    .filter_map(|(position, name)| {
                        let value = if values.len() == 1 {
                            (position == 0).then(|| values[0])
                        } else {
                            values.get(position).copied()
                        };
                        Some(Binding {
                            name: name?,
                            declared: None,
                            value,
                            written: None,
                        })
                    })
                    .collect()
            }
            "var_spec" | "const_spec" => {
                let values = field(node, "value").map(children).unwrap_or_default();
                named(node)
                    .into_iter()
                    .enumerate()
                    .map(|(position, name)| Binding {
                        name,
                        declared: field(node, "type"),
                        value: values.get(position).copied(),
                        written: None,
                    })
                    .collect()
            }
            "parameter_declaration" | "field_declaration" => named(node)
                .into_iter()
                .map(|name| Binding {
                    name,
                    declared: field(node, "type"),
                    value: None,
                    written: None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)> {
        let kind = match node.kind() {
            "function_declaration" => SymbolKind::Function,
            "method_declaration" => SymbolKind::Method,
            "type_spec" => match field(node, "type")?.kind() {
                "struct_type" => SymbolKind::Struct,
                "interface_type" => SymbolKind::Interface,
                _ => return None,
            },
            "package_clause" => {
                let name = *children(node).first()?;
                return Some((SymbolKind::Module, text(name, source).to_string()));
            }
            _ => return None,
        };
        Some((kind, text(field(node, "name")?, source).to_string()))
    }

    fn container(&self, node: Node, source: &str) -> Option<String> {
        if node.kind() != "method_declaration" {
            return None;
        }
        // `func (s *Server[T]) Run()` gives `Server`.
        let parameter = *children(field(node, "receiver")?).first()?;
        let written = text(field(parameter, "type")?, source);
        let name = written.trim_start_matches('*');
        let name = name.split('[').next().unwrap_or(name).trim();
        (!name.is_empty()).then(|| name.to_string())
    }

    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)> {
        children(arguments)
            .into_iter()
            .filter(|argument| argument.kind() != "comment")
            .filter_map(|argument| match argument.kind() {
                // A field of a struct literal: Addr: ":8080"
                "keyed_element" => {
                    let parts = children(argument);
                    Some((
                        Some(text(*parts.first()?, source).to_string()),
                        *parts.get(1)?,
                    ))
                }
                _ => Some((None, argument)),
            })
            .collect()
    }

    fn environment(
        &self,
        node: Node,
        source: &str,
        named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        (node.kind() == "call_expression").then_some(())?;
        let function = named(field(node, "function")?)?;
        matches!(function.as_str(), "os.Getenv" | "os.LookupEnv").then_some(())?;
        string_text(*children(field(node, "arguments")?).first()?, source)
    }
}

/// The variables of an imported package used as values, not called:
/// `http: http.DefaultClient` hands over a client that sends requests
/// wherever it is used. Each is named as a call of the package member,
/// inferred, so the catalog can tell which ones matter.
pub(super) fn used_members(source: &str, known: &[super::Call]) -> Vec<super::Call> {
    let Some(tree) = super::engine::parse(&tree_sitter_go::LANGUAGE.into(), source) else {
        return Vec::new();
    };
    let mut packages = std::collections::HashMap::new();
    super::engine::walk(&tree, |node| {
        if node.kind() != "import_spec" {
            return;
        }
        let Some(path) = field(node, "path").and_then(|path| string_text(path, source)) else {
            return;
        };
        let name = match field(node, "name") {
            Some(name) if name.kind() == "package_identifier" => text(name, source).to_string(),
            Some(_) => return,
            None => default_name(&path),
        };
        packages.insert(name, path);
    });
    let mut found = Vec::new();
    super::engine::walk(&tree, |node| {
        if node.kind() != "selector_expression" {
            return;
        }
        let (Some(operand), Some(member)) = (field(node, "operand"), field(node, "field")) else {
            return;
        };
        let Some(path) = packages.get(text(operand, source)) else {
            return;
        };
        let member = text(member, source);
        if !member.starts_with(|first: char| first.is_ascii_uppercase()) {
            return;
        }
        // Called, or the start of a longer name: already a call.
        let parent = node.parent();
        let called = parent.is_some_and(|parent| {
            matches!(parent.kind(), "call_expression" | "selector_expression")
                && parent.child(0) == Some(node)
        });
        if called {
            return;
        }
        let callee = format!("{path}.{member}");
        let at = line(node);
        if known
            .iter()
            .chain(&found)
            .any(|call: &super::Call| call.line == at && call.callee == callee)
        {
            return;
        }
        found.push(super::Call {
            line: at,
            callee,
            inferred: true,
            arguments: Vec::new(),
            enclosed_by: Vec::new(),
        });
    });
    found
}

#[cfg(test)]
mod tests {
    use super::default_name;

    #[test]
    fn a_package_is_named_after_the_last_element_of_its_path() {
        assert_eq!(default_name("net/http"), "http");
        assert_eq!(default_name("github.com/jackc/pgx/v5"), "pgx");
        assert_eq!(default_name("gopkg.in/yaml.v3"), "yaml");
        assert_eq!(default_name("github.com/mattn/go-sqlite3"), "sqlite3");
        assert_eq!(default_name("github.com/aws/aws-sdk-go"), "aws_sdk");
        assert_eq!(default_name("fmt"), "fmt");
    }
}
