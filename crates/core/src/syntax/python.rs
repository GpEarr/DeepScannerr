use tree_sitter::Node;

use super::SymbolKind;
use super::engine::{
    Binding, Language, Literal, Returns, Scope, Shape, child_of_kind, children, field, line,
    string, text,
};
use super::flow::Controls;

pub(super) struct Python;

const STRING_CONTENT: &[&str] = &["string_content"];

impl Language for Python {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_python::LANGUAGE.into()
    }

    fn controls(&self) -> &'static Controls {
        static CONTROLS: Controls = Controls {
            branches: &["if_statement"],
            switches: &["match_statement"],
            arms: &["case_clause"],
            switches_are_exhaustive: false,
            break_ends_case: false,
            loops: &["for_statement", "while_statement"],
            tries: &["try_statement"],
            catches: &["except_clause", "except_group_clause"],
            finallies: &["finally_clause"],
            returns: &["return_statement"],
            throws: &["raise_statement"],
            breaks: &["break_statement"],
            continues: &["continue_statement"],
            propagates: &[],
            names: &["identifier", "attribute"],
            assignments: &["assignment", "augmented_assignment"],
        };
        &CONTROLS
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        match node.kind() {
            "identifier" => Shape::Name(text(node, source).to_string()),
            "attribute" => {
                let (Some(object), Some(attribute)) =
                    (field(node, "object"), field(node, "attribute"))
                else {
                    return Shape::Other;
                };
                let name = text(attribute, source).to_string();
                // `self.session` is the attribute `session` of this class: a
                // name of its own, which an import or a function of the
                // module called `session` does not stand for.
                let object_name = text(object, source);
                if matches!(object_name, "self" | "cls") {
                    Shape::Name(format!("{object_name}.{name}"))
                } else {
                    Shape::Member { object, name }
                }
            }
            "call" => match field(node, "function") {
                Some(function) => Shape::Call {
                    function: Box::new(self.shape(function, source)),
                    arguments: field(node, "arguments"),
                    returns: Returns::Named,
                },
                None => Shape::Other,
            },
            "parenthesized_expression" | "await" | "type" => match children(node).first() {
                Some(inner) => Shape::Wrapped(*inner),
                None => Shape::Other,
            },
            _ => Shape::Other,
        }
    }

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t> {
        match node.kind() {
            "string" => string(node, source, STRING_CONTENT),
            // Adjacent literals: "a" "b".
            "concatenated_string" => {
                let mut whole = String::new();
                for part in children(node) {
                    match string(part, source, STRING_CONTENT) {
                        Literal::Text(text) => whole.push_str(&text),
                        Literal::Template(text) => return Literal::Template(whole + &text),
                        _ => return Literal::Template(whole),
                    }
                }
                Literal::Text(whole)
            }
            "binary_operator" => {
                let (Some(left), Some(right)) = (field(node, "left"), field(node, "right")) else {
                    return Literal::Other;
                };
                match field(node, "operator").map(|operator| text(operator, source)) {
                    Some("+") => Literal::Concatenation(left, right),
                    // "http://%s/path" % host
                    Some("%") => match string(left, source, STRING_CONTENT) {
                        Literal::Text(format) if left.kind() == "string" => {
                            Literal::Template(before(&format, '%'))
                        }
                        _ => Literal::Other,
                    },
                    _ => Literal::Other,
                }
            }
            // "http://{}/path".format(host)
            "call" => {
                let formatted = field(node, "function").filter(|function| {
                    function.kind() == "attribute"
                        && field(*function, "attribute")
                            .is_some_and(|attribute| text(attribute, source) == "format")
                });
                match formatted.and_then(|function| field(function, "object")) {
                    Some(object) if object.kind() == "string" => {
                        match string(object, source, STRING_CONTENT) {
                            Literal::Text(format) => Literal::Template(before(&format, '{')),
                            other => other,
                        }
                    }
                    _ => Literal::Other,
                }
            }
            "list" | "tuple" => Literal::List(children(node)),
            "parenthesized_expression" => match children(node).first() {
                Some(inner) => Literal::Wrapped(*inner),
                None => Literal::Other,
            },
            _ => Literal::Other,
        }
    }

    fn import(&self, node: Node, source: &str, scope: &mut Scope) {
        match node.kind() {
            "import_statement" => {
                for name in children(node) {
                    match name.kind() {
                        // `import a.b` makes `a` usable; `a.b.c` is then reached through it.
                        "dotted_name" => {
                            let module = text(name, source);
                            let first = module.split('.').next().unwrap_or(module);
                            scope.bring(first, first);
                            scope.module(module, line(node));
                        }
                        "aliased_import" => {
                            let (Some(module), Some(alias)) =
                                (field(name, "name"), field(name, "alias"))
                            else {
                                continue;
                            };
                            scope.bring(text(alias, source), text(module, source));
                            scope.module(text(module, source), line(node));
                        }
                        _ => {}
                    }
                }
            }
            "import_from_statement" => {
                let Some(module) = field(node, "module_name") else {
                    return;
                };
                let module = text(module, source);
                scope.module(module, line(node));
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    let (imported, local) = match name.kind() {
                        "aliased_import" => match (field(name, "name"), field(name, "alias")) {
                            (Some(imported), Some(alias)) => (imported, alias),
                            _ => continue,
                        },
                        _ => (name, name),
                    };
                    scope.bring(
                        text(local, source),
                        &format!("{module}.{}", text(imported, source)),
                    );
                }
                if child_of_kind(node, "wildcard_import").is_some() {
                    scope.wildcard(module);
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
        match node.kind() {
            "assignment" => {
                // `self._lib = redis`: an attribute of the object, named in full.
                let attribute = field(node, "left")
                    .filter(|left| left.kind() == "attribute")
                    .filter(|left| {
                        field(*left, "object")
                            .is_some_and(|object| matches!(text(object, source), "self" | "cls"))
                    })
                    .map(|left| text(left, source).to_string());
                let Some(name) = attribute.or_else(|| field(node, "left").and_then(name_of)) else {
                    return Vec::new();
                };
                vec![Binding {
                    name,
                    declared: field(node, "type"),
                    value: field(node, "right"),
                    written: None,
                }]
            }
            "typed_parameter" => {
                let Some(name) = children(node).first().copied().and_then(name_of) else {
                    return Vec::new();
                };
                vec![Binding {
                    name,
                    declared: field(node, "type"),
                    value: None,
                    written: None,
                }]
            }
            "typed_default_parameter" => match field(node, "name").and_then(name_of) {
                Some(name) => vec![Binding {
                    name,
                    declared: field(node, "type"),
                    value: None,
                    written: None,
                }],
                None => Vec::new(),
            },
            // with open_something() as name:
            "as_pattern" => {
                let alias = field(node, "alias")
                    .and_then(|alias| children(alias).first().copied())
                    .and_then(name_of);
                match (alias, children(node).first()) {
                    (Some(name), Some(value)) => vec![Binding {
                        name,
                        declared: None,
                        value: Some(*value),
                        written: None,
                    }],
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)> {
        let kind = match node.kind() {
            "class_definition" => SymbolKind::Class,
            "function_definition" => {
                // A function directly in a class body is a method.
                let mut parent = node.parent()?;
                if parent.kind() == "decorated_definition" {
                    parent = parent.parent()?;
                }
                let in_class = parent.kind() == "block"
                    && parent
                        .parent()
                        .is_some_and(|owner| owner.kind() == "class_definition");
                if in_class {
                    SymbolKind::Method
                } else {
                    SymbolKind::Function
                }
            }
            _ => return None,
        };
        Some((kind, text(field(node, "name")?, source).to_string()))
    }

    fn bases<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        if node.kind() != "class_definition" {
            return Vec::new();
        }
        // class Store(Base, Mixin, Generic[T], metaclass=Meta): the
        // keyword arguments are not bases.
        field(node, "superclasses")
            .map(children)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|base| match base.kind() {
                "identifier" | "attribute" => Some(base),
                "subscript" => field(base, "value"),
                _ => None,
            })
            .collect()
    }

    fn starts(&self, node: Node, source: &str) -> bool {
        // if __name__ == "__main__":
        node.kind() == "if_statement"
            && field(node, "condition").is_some_and(|condition| {
                let condition = text(condition, source);
                condition.contains("__name__") && condition.contains("__main__")
            })
    }

    fn markers<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        match node.parent() {
            Some(parent) if parent.kind() == "decorated_definition" => children(parent)
                .into_iter()
                .filter(|child| child.kind() == "decorator")
                .collect(),
            _ => Vec::new(),
        }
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
                "keyword_argument" => Some((
                    Some(text(field(argument, "name")?, source).to_string()),
                    field(argument, "value")?,
                )),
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
        let key = |node: Node| match string(node, source, STRING_CONTENT) {
            Literal::Text(key) if node.kind() == "string" => Some(key),
            _ => None,
        };
        match node.kind() {
            // os.environ["KEY"]
            "subscript" => {
                (named(field(node, "value")?)? == "os.environ").then_some(())?;
                key(field(node, "subscript")?)
            }
            // os.getenv("KEY"), os.environ.get("KEY")
            "call" => {
                let function = named(field(node, "function")?)?;
                matches!(function.as_str(), "os.getenv" | "os.environ.get").then_some(())?;
                key(*children(field(node, "arguments")?).first()?)
            }
            _ => None,
        }
    }

    fn result_type(&self, callee: &str) -> Option<String> {
        // By convention a capitalised name is a class, and calling it builds one.
        let last = callee.rsplit('.').next()?;
        last.starts_with(|first: char| first.is_uppercase())
            .then(|| callee.to_string())
    }
}

/// The part of a format string before its first placeholder.
pub(super) fn before(format: &str, placeholder: char) -> String {
    format
        .split(placeholder)
        .next()
        .unwrap_or_default()
        .to_string()
}
