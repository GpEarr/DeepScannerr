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

/// The function given to `promisify(f)` or `util.promisify(f)`.
fn promisified<'t>(node: Node<'t>, source: &str) -> Option<Node<'t>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = field(node, "function")?;
    let name = text(function, source);
    (name == "promisify" || name.ends_with(".promisify")).then_some(())?;
    let arguments = children(field(node, "arguments")?)
        .into_iter()
        .filter(|argument| argument.is_named() && argument.kind() != "comment")
        .collect::<Vec<_>>();
    match arguments.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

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

/// The nodes a declaration is written in, up to the statement a JSDoc
/// comment comes before: `const f = (a) => {}`, `module.exports.f = …`.
const DECLARING: &[&str] = &[
    "variable_declarator",
    "lexical_declaration",
    "variable_declaration",
    "export_statement",
    "expression_statement",
    "assignment_expression",
    "pair",
];

/// The JSDoc comment (`/** … */`) written just before the statement that
/// declares `node`.
fn doc<'s>(node: Node, source: &'s str) -> Option<&'s str> {
    let mut at = node;
    while let Some(parent) = at
        .parent()
        .filter(|parent| DECLARING.contains(&parent.kind()))
    {
        at = parent;
    }
    let mut previous = at.prev_named_sibling();
    while let Some(comment) = previous.filter(|comment| comment.kind() == "comment") {
        let written = text(comment, source);
        if written.starts_with("/**") {
            return Some(written);
        }
        previous = comment.prev_named_sibling();
    }
    None
}

/// The type in braces at the start of `after`, and what follows it.
fn braced(after: &str) -> Option<(&str, &str)> {
    let after = after.trim_start();
    let inner = after.strip_prefix('{')?;
    let mut depth = 1;
    for (at, character) in inner.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&inner[..at], &inner[at + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// The module and member of `import("./x").Y`, as one name: `./x.Y`.
fn import_type(written: &str) -> Option<(String, String)> {
    let rest = written.strip_prefix("import(")?;
    let rest = rest.trim_start();
    let quote = rest
        .chars()
        .next()
        .filter(|quote| matches!(quote, '"' | '\''))?;
    let (module, rest) = rest[1..].split_once(quote)?;
    let rest = rest.trim_start().strip_prefix(')')?;
    let member: String = rest
        .strip_prefix('.')
        .unwrap_or("")
        .chars()
        .take_while(|character| character.is_alphanumeric() || matches!(character, '_' | '$'))
        .collect();
    let module = module_name(module);
    let full = if member.is_empty() {
        module.clone()
    } else {
        format!("{module}.{member}")
    };
    Some((module, full))
}

/// The one type a JSDoc type names, leaving out `null` and `undefined`:
/// `Chunk`, `Chunk | null`, `Chunk=`, `import("./Chunk")`, `Map<K, V>` as
/// `Map`. A union of types, an array or a function type names none.
fn one_type(written: &str) -> Option<String> {
    let written = written
        .trim()
        .trim_start_matches(['!', '?'])
        .trim_start_matches("...")
        .trim_end_matches('=')
        .trim();
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (at, character) in written.char_indices() {
        match character {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth -= 1,
            '|' if depth == 0 => {
                parts.push(&written[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&written[start..]);
    let parts: Vec<&str> = parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !matches!(*part, "null" | "undefined" | "void" | ""))
        .collect();
    let [only] = parts[..] else {
        return None;
    };
    if only.starts_with("import(") {
        let (module, full) = import_type(only)?;
        return module.starts_with('.').then_some(full);
    }
    let name = only.split('<').next().unwrap_or(only).trim();
    let is_name = !name.is_empty()
        && name.split('.').all(|word| {
            word.chars()
                .next()
                .is_some_and(|first| first.is_alphabetic() || matches!(first, '_' | '$'))
                && word
                    .chars()
                    .all(|character| character.is_alphanumeric() || matches!(character, '_' | '$'))
        });
    is_name.then(|| name.to_string())
}

/// The type a JSDoc comment gives with `tag` (`@type`, `@param`), for the
/// parameter `parameter` when one is named.
fn doc_type(comment: &str, tags: &[&str], parameter: Option<&str>) -> Option<String> {
    for (at, _) in comment.match_indices('@') {
        let rest = &comment[at + 1..];
        let tag: String = rest
            .chars()
            .take_while(|character| character.is_alphabetic())
            .collect();
        if !tags.contains(&tag.as_str()) {
            continue;
        }
        let Some((written, after)) = braced(&rest[tag.len()..]) else {
            continue;
        };
        match parameter {
            None => return one_type(written),
            Some(parameter) => {
                // `name`, `[name]`, `[name=default]`.
                let named: String = after
                    .trim_start()
                    .trim_start_matches('[')
                    .chars()
                    .take_while(|character| {
                        character.is_alphanumeric() || matches!(character, '_' | '$')
                    })
                    .collect();
                if named == parameter {
                    return one_type(written);
                }
            }
        }
    }
    None
}

/// The names a JSDoc comment imports for its types, with the module of
/// each: `@import X from "./x"`, `@import { A, B as C } from "./x"`,
/// `@typedef {import("./x").Y} Z`.
fn doc_imports(comment: &str) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for (at, _) in comment.match_indices('@') {
        let rest = &comment[at + 1..];
        if let Some(rest) = rest.strip_prefix("typedef") {
            let Some((written, after)) = braced(rest) else {
                continue;
            };
            let Some((module, full)) = import_type(written.trim()) else {
                continue;
            };
            let local: String = after
                .trim_start()
                .chars()
                .take_while(|character| {
                    character.is_alphanumeric() || matches!(character, '_' | '$')
                })
                .collect();
            if !local.is_empty() {
                found.push((local, full, module));
            }
        } else if let Some(rest) = rest.strip_prefix("import") {
            let statement = rest.lines().next().unwrap_or(rest);
            let Some((names, module)) = statement.split_once(" from ") else {
                continue;
            };
            let module = module.trim().trim_end_matches("*/").trim();
            let module = module.trim_end_matches(';').trim_matches(['"', '\'']);
            let module = module_name(module);
            let names = names.trim();
            if let Some(inside) = names
                .strip_prefix('{')
                .and_then(|names| names.strip_suffix('}'))
            {
                for name in inside.split(',') {
                    let name = name.trim();
                    let (name, local) = name.split_once(" as ").unwrap_or((name, name));
                    if !name.is_empty() {
                        found.push((
                            local.trim().to_string(),
                            format!("{module}.{}", name.trim()),
                            module.clone(),
                        ));
                    }
                }
            } else {
                let local = names.strip_prefix("* as ").unwrap_or(names).trim();
                if !local.is_empty() && !local.contains(char::is_whitespace) {
                    found.push((local.to_string(), module.clone(), module));
                }
            }
        }
    }
    found
}

/// The type a JSDoc cast states: `/** @type {Chunk} */ (value)`.
fn cast(node: Node, source: &str) -> Option<String> {
    // The comment is a sibling of the outermost node that starts where the
    // value starts: `/** @type {X} */ (value).run()`.
    let mut at = node;
    let comment = loop {
        if let Some(previous) = at.prev_sibling() {
            break previous;
        }
        let parent = at.parent()?;
        if parent.start_byte() != node.start_byte() {
            return None;
        }
        at = parent;
    };
    if comment.kind() != "comment" {
        return None;
    }
    let between = source.get(comment.end_byte()..node.start_byte())?;
    if !between.trim().is_empty() {
        return None;
    }
    let written = text(comment, source);
    written.starts_with("/**").then_some(())?;
    doc_type(written, &["type"], None)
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
            names: &["identifier", "member_expression"],
            assignments: &["assignment_expression", "augmented_assignment_expression"],
        };
        &CONTROLS
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t> {
        // A comment inside the parentheses is no part of the value.
        let first = || match children(node)
            .into_iter()
            .find(|inner| inner.kind() != "comment")
        {
            Some(inner) => Shape::Wrapped(inner),
            None => Shape::Other,
        };
        match node.kind() {
            "identifier"
            | "type_identifier"
            | "property_identifier"
            | "private_property_identifier" => Shape::Name(text(node, source).to_string()),
            // `super(…)` and `super.save()`, read with the class's ancestry.
            "super" => Shape::Name("super".to_string()),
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
            "parenthesized_expression" => match cast(node, source) {
                Some(written) => Shape::Typed {
                    written,
                    inner: children(node)
                        .into_iter()
                        .find(|inner| inner.kind() != "comment"),
                },
                None => first(),
            },
            "await_expression"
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
                let clause = children(node)
                    .into_iter()
                    .find(|child| child.kind() == "import_clause");
                if type_only(node, clause) {
                    scope.module_types(&module, line(node));
                } else {
                    scope.module(&module, line(node));
                }
                let Some(clause) = clause else {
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
            // export * from 'module', export * as name from 'module',
            // export { a, b as c } from 'module': the file imports the module
            // and passes on its names.
            "export_statement" => {
                let Some(specifier) = field(node, "source") else {
                    return;
                };
                let Literal::Text(specifier) = string(specifier, source, STRING_CONTENT) else {
                    return;
                };
                let module = module_name(&specifier);
                scope.module(&module, line(node));
                let written = |name: Node| text(name, source).trim_matches(['"', '\'']).to_string();
                let mut names = None;
                for part in children(node) {
                    match part.kind() {
                        // The whole module under one name: what is called
                        // through it is not followed.
                        "namespace_export" => names = Some(Vec::new()),
                        "export_clause" => {
                            let found = children(part)
                                .into_iter()
                                .filter_map(|specifier| {
                                    let name = field(specifier, "name")?;
                                    let alias = field(specifier, "alias").unwrap_or(name);
                                    Some((written(alias), written(name)))
                                })
                                .collect();
                            names = Some(found);
                        }
                        _ => {}
                    }
                }
                scope.reexport(&module, names);
            }
            // const name = require('module'), const { a, b: c } = require('module')
            "variable_declarator" => {
                // const exec = require('child_process').exec, also wrapped in
                // promisify(…): a member of the module.
                if let (Some(name), Some(value)) = (field(node, "name"), field(node, "value")) {
                    let value = promisified(value, source).unwrap_or(value);
                    if value.kind() == "member_expression"
                        && name.kind() == "identifier"
                        && let (Some(object), Some(member)) =
                            (field(value, "object"), field(value, "property"))
                        && let Some(module) = required(object, source)
                    {
                        scope.module(&module, line(node));
                        scope.bring(
                            text(name, source),
                            &format!("{module}.{}", text(member, source)),
                        );
                        return;
                    }
                }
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
            // The types a JSDoc comment imports. Only those of the project
            // are recorded as imports of the file: they say where its types
            // are, and are no use of a library.
            "comment" => {
                let written = text(node, source);
                if !written.starts_with("/**") {
                    return;
                }
                for (local, full, module) in doc_imports(written) {
                    if module.starts_with('.') {
                        scope.module(&module, line(node));
                    }
                    scope.bring_type(&local, &full);
                }
            }
            // A class the file declares is a name a JSDoc type may use.
            "class_declaration" | "abstract_class_declaration" => {
                if let Some(name) = field(node, "name") {
                    let name = text(name, source);
                    scope.bring_type(name, name);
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
        let typed = || doc(node, source).and_then(|comment| doc_type(comment, &["type"], None));
        let (name, declared, value, written) = match node.kind() {
            "variable_declarator" | "public_field_definition" | "field_definition" => {
                let declared = field(node, "type");
                (
                    field(node, "name").or_else(|| field(node, "property")),
                    declared,
                    field(node, "value"),
                    declared.is_none().then(typed).flatten(),
                )
            }
            "assignment_expression" => (field(node, "left"), None, field(node, "right"), typed()),
            "required_parameter" | "optional_parameter" => {
                (field(node, "pattern"), field(node, "type"), None, None)
            }
            // A parameter of JavaScript, with the type its function's JSDoc
            // comment gives it: `@param {Chunk} chunk`.
            "identifier" | "assignment_pattern" => {
                let (name, value) = if node.kind() == "identifier" {
                    (node, None)
                } else {
                    match field(node, "left") {
                        Some(left) if left.kind() == "identifier" => (left, field(node, "right")),
                        _ => return Vec::new(),
                    }
                };
                // `(a, b) => …`, `function (a, b)`, and `a => …`.
                let Some(function) = node.parent().and_then(|parent| match parent.kind() {
                    "formal_parameters" => parent.parent(),
                    "arrow_function" if field(parent, "parameter") == Some(node) => Some(parent),
                    _ => None,
                }) else {
                    return Vec::new();
                };
                // Written before the parameter, `(/** @type {Chunk} */ chunk)`,
                // or in the comment of the function. A parameter with no type
                // is bound all the same: within its function it is not what
                // the name stands for elsewhere in the file.
                let written = cast(name, source).or_else(|| {
                    doc(function, source).and_then(|comment| {
                        doc_type(
                            comment,
                            &["param", "arg", "argument"],
                            Some(text(name, source)),
                        )
                    })
                });
                (Some(name), None, value, written)
            }
            _ => return Vec::new(),
        };
        // `const exec = promisify(execCallback)`: the same function, which
        // returns a promise.
        let value = value.map(|value| promisified(value, source).unwrap_or(value));
        match name.and_then(name_of) {
            Some(name) => vec![Binding {
                name,
                declared,
                value,
                written,
            }],
            None => Vec::new(),
        }
    }

    fn default_export(&self, node: Node, source: &str) -> Option<String> {
        // Only what the module itself does, at its top.
        let at_top = |statement: Node| {
            statement
                .parent()
                .is_some_and(|parent| parent.kind() == "program")
        };
        let named = |value: Node| match value.kind() {
            "identifier" => Some(text(value, source).to_string()),
            "class" | "function_expression" | "function" | "generator_function" => {
                field(value, "name").map(|name| text(name, source).to_string())
            }
            _ => None,
        };
        match node.kind() {
            // export default Store; export default class Store {}; export = Store;
            "export_statement" if at_top(node) => {
                let written = text(node, source);
                let rest = written.strip_prefix("export")?.trim_start();
                if !rest.starts_with("default") && !rest.starts_with('=') {
                    return None;
                }
                if let Some(declaration) = field(node, "declaration") {
                    return field(declaration, "name").map(|name| text(name, source).to_string());
                }
                field(node, "value")
                    .or_else(|| {
                        children(node)
                            .into_iter()
                            .find(|child| child.kind() == "identifier")
                    })
                    .and_then(named)
            }
            // module.exports = Store;
            "assignment_expression" => {
                let statement = node.parent()?;
                if statement.kind() != "expression_statement" || !at_top(statement) {
                    return None;
                }
                let left = field(node, "left")?;
                (text(left, source) == "module.exports").then_some(())?;
                named(field(node, "right")?)
            }
            _ => None,
        }
    }

    fn bases<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        if !matches!(
            node.kind(),
            "class_declaration" | "abstract_class_declaration" | "class"
        ) {
            return Vec::new();
        }
        // `class A extends B`; in TypeScript `extends B<T> implements C`,
        // whose interfaces declare no code.
        let Some(heritage) = children(node)
            .into_iter()
            .find(|child| child.kind() == "class_heritage")
        else {
            return Vec::new();
        };
        let mut bases = Vec::new();
        for part in children(heritage) {
            match part.kind() {
                "extends_clause" => bases.extend(
                    children(part)
                        .into_iter()
                        .filter(|base| matches!(base.kind(), "identifier" | "member_expression")),
                ),
                "identifier" | "member_expression" => bases.push(part),
                _ => {}
            }
        }
        bases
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

/// True when an import statement brings in types only: `import type …`, or
/// `import { type A, type B } from 'm'`. The `type` tokens are anonymous.
fn type_only(statement: Node, clause: Option<Node>) -> bool {
    let has_type = |node: Node| {
        let mut cursor = node.walk();
        node.children(&mut cursor)
            .any(|child| !child.is_named() && matches!(child.kind(), "type" | "typeof"))
    };
    if has_type(statement) {
        return true;
    }
    let Some(clause) = clause else {
        return false;
    };
    let parts = children(clause);
    let [named] = parts.as_slice() else {
        return false;
    };
    if named.kind() != "named_imports" {
        return false;
    }
    let specifiers = children(*named);
    !specifiers.is_empty() && specifiers.into_iter().all(has_type)
}
