//! The part of the analysis that is the same in every language parsed with
//! tree-sitter. A language describes the shape of its nodes; this module
//! turns shapes into names, calls and values.

use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Parser, Tree};

use super::flow::{Controls, Flow, Reader, Rich};
use super::{Argument, Call, Declared, Facts, Hook, Imported, Reexported, SymbolKind, Value};

/// Expressions nested deeper than this are not followed.
const MAX_DEPTH: usize = 48;

/// What a node is, for the purpose of naming what is called.
pub(super) enum Shape<'t> {
    /// A plain identifier.
    Name(String),
    /// A name that starts a path, as `store` in `store::open`: a module or
    /// a type, which an import may rename, and never a variable.
    Path(String),
    /// A name that is already known in full, such as `require('pg')`.
    Root(String),
    /// A member of something: `object.name`, `path::name`, `package.Type`.
    Member {
        object: Node<'t>,
        name: String,
    },
    /// A call or an object construction.
    Call {
        function: Box<Shape<'t>>,
        arguments: Option<Node<'t>>,
        returns: Returns,
    },
    /// A node that stands for one of its children: parentheses, `await`, a pointer type.
    Wrapped(Node<'t>),
    /// A value of the type a comment states: `/** @type {Chunk} */ (x)`.
    /// The type is a name the file imports or declares, or a module path
    /// (starting with `.`); any other is not known, and the value is read
    /// from `inner` as if no type were written.
    Typed {
        written: String,
        inner: Option<Node<'t>>,
    },
    Other,
}

/// What is known about the value a call gives back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Returns {
    /// A value of the type the call names: `new T()`, `T{}`.
    Constructed,
    /// The language can tell from the name of what is called.
    Named,
    Unknown,
}

/// What a node is, for the purpose of reading a value.
pub(super) enum Literal<'t> {
    /// A string written in full.
    Text(String),
    /// A string with computed parts; the text is what precedes the first one.
    Template(String),
    Concatenation(Node<'t>, Node<'t>),
    List(Vec<Node<'t>>),
    Wrapped(Node<'t>),
    Other,
}

/// A variable, parameter or field introduced by a node.
pub(super) struct Binding<'t> {
    pub name: String,
    /// The type the declaration states.
    pub declared: Option<Node<'t>>,
    /// The value the declaration assigns.
    pub value: Option<Node<'t>>,
    /// The type a comment states, where the language reads types from
    /// comments (JSDoc), as `Shape::Typed` reads it.
    pub written: Option<String>,
}

pub(super) trait Language {
    fn grammar(&self) -> tree_sitter::Language;

    /// What joins a name to its member in the names this language produces.
    fn separator(&self) -> &'static str {
        "."
    }

    fn shape<'t>(&self, node: Node<'t>, source: &'t str) -> Shape<'t>;

    fn literal<'t>(&self, node: Node<'t>, source: &'t str) -> Literal<'t>;

    /// Records what an import statement brings into the file.
    fn import(&self, node: Node, source: &str, scope: &mut Scope);

    fn bindings<'t>(&self, node: Node<'t>, source: &'t str) -> Vec<Binding<'t>>;

    fn symbol(&self, node: Node, source: &str) -> Option<(SymbolKind, String)>;

    /// The arguments of a call, each with its name when it has one.
    fn arguments<'t>(
        &self,
        arguments: Node<'t>,
        source: &'t str,
    ) -> Vec<(Option<String>, Node<'t>)>;

    /// The environment variable a node reads, given the name of what it
    /// calls or subscripts.
    fn environment(
        &self,
        _node: Node,
        _source: &str,
        _named: &dyn Fn(Node) -> Option<String>,
    ) -> Option<String> {
        None
    }

    /// The kinds of node that are a branch, a loop or an error handler.
    fn controls(&self) -> &'static Controls;

    /// True for a statement that runs when the file is started as a
    /// program and not when it is imported or compiled into a library.
    fn starts(&self, _node: Node, _source: &str) -> bool {
        false
    }

    /// The decorators, annotations or attributes of a declaration.
    fn markers<'t>(&self, _node: Node<'t>) -> Vec<Node<'t>> {
        Vec::new()
    }

    /// The types a class declaration extends, as written.
    fn bases<'t>(&self, _node: Node<'t>) -> Vec<Node<'t>> {
        Vec::new()
    }

    /// The type a function belongs to, when it is not written inside it:
    /// the type of a Rust `impl`, the receiver of a Go method.
    fn container(&self, _node: Node, _source: &str) -> Option<String> {
        None
    }

    /// The name a statement exports as the module's default: `export
    /// default Store`, `module.exports = Store`.
    fn default_export(&self, _node: Node, _source: &str) -> Option<String> {
        None
    }

    /// The type a call returns, when the name of what is called tells:
    /// a Python class, a Rust associated function.
    fn result_type(&self, _callee: &str) -> Option<String> {
        None
    }

    /// False where a name called bare is always a function or a method and
    /// never a variable: in Java, `url()` calls the method `url`, whatever
    /// type a variable `url` holds elsewhere in the file.
    fn calls_variables(&self) -> bool {
        true
    }
}

struct Bound {
    name: String,
    /// False for a name an import brings in, true for a variable.
    inferred: bool,
}

/// The names a file can use and what each stands for.
#[derive(Default)]
pub(super) struct Scope {
    /// `None` marks a name bound to different things in different places.
    names: HashMap<String, Option<Bound>>,
    /// What each function binds a name to; `None` for a value whose type
    /// the file does not tell.
    locals: HashMap<String, Vec<Local>>,
    /// Names assigned a string once, or always the same one.
    constants: HashMap<String, Option<String>>,
    imports: Vec<Imported>,
    reexports: Vec<Reexported>,
    wildcards: Vec<String>,
}

impl Scope {
    /// An import makes `local` stand for `full`.
    pub(super) fn bring(&mut self, local: &str, full: &str) {
        self.names.insert(
            local.to_string(),
            Some(Bound {
                name: full.to_string(),
                inferred: false,
            }),
        );
    }

    /// Brings `local` into the file as a name of a type only: what the code
    /// itself brings under that name comes first.
    pub(super) fn bring_type(&mut self, local: &str, full: &str) {
        if !self.names.contains_key(local) {
            self.bring(local, full);
        }
    }

    /// Records that the file imports `module` at `line`.
    pub(super) fn module(&mut self, module: &str, line: u32) {
        self.imports.push(Imported {
            line,
            module: module.to_string(),
            type_only: false,
        });
    }

    /// Records that the file imports only types of `module` at `line`.
    pub(super) fn module_types(&mut self, module: &str, line: u32) {
        self.imports.push(Imported {
            line,
            module: module.to_string(),
            type_only: true,
        });
    }

    /// Records that the file passes on `names` from `module`, all of them
    /// but the default one when `None`.
    pub(super) fn reexport(&mut self, module: &str, names: Option<Vec<(String, String)>>) {
        self.reexports.push(Reexported {
            module: module.to_string(),
            names,
        });
    }

    /// The members of `namespace` are usable without a prefix.
    pub(super) fn wildcard(&mut self, namespace: &str) {
        self.wildcards.push(namespace.to_string());
    }

    fn bind(&mut self, local: &str, full: String) {
        match self.names.get(local) {
            // An import is never shadowed by a guess.
            Some(Some(bound)) if !bound.inferred => {}
            Some(Some(bound)) if bound.name == full => {}
            Some(_) => {
                self.names.insert(local.to_string(), None);
            }
            None => {
                self.names.insert(
                    local.to_string(),
                    Some(Bound {
                        name: full,
                        inferred: true,
                    }),
                );
            }
        }
    }

    fn constant(&mut self, name: &str, value: String) {
        match self.constants.get(name) {
            Some(Some(known)) if *known == value => {}
            Some(_) => {
                self.constants.insert(name.to_string(), None);
            }
            None => {
                self.constants.insert(name.to_string(), Some(value));
            }
        }
    }
}

/// A name bound inside a function.
struct Local {
    /// Where the function starts and ends in the file, in bytes.
    function: (usize, usize),
    name: Option<String>,
}

struct Named {
    text: String,
    inferred: bool,
}

/// The functions around the node a walk is at, innermost last. A walk
/// visits a function before what is inside it, in the order of the file.
#[derive(Default)]
struct Enclosing(Vec<(usize, usize)>);

impl Enclosing {
    /// Moves to `node`.
    fn at(&mut self, node: Node, is_function: bool) {
        while self
            .0
            .last()
            .is_some_and(|&(_, end)| end <= node.start_byte())
        {
            self.0.pop();
        }
        if is_function {
            self.0.push((node.start_byte(), node.end_byte()));
        }
    }
}

struct Analysis<'a, L: Language> {
    language: &'a L,
    source: &'a str,
    scope: Scope,
    /// The functions the node being read is in.
    within: Enclosing,
}

impl<L: Language> Analysis<'_, L> {
    /// The name of what an expression or a type refers to.
    fn name(&self, node: Node, depth: usize) -> Option<Named> {
        self.name_of(self.language.shape(node, self.source), depth)
    }

    fn name_of(&self, shape: Shape, depth: usize) -> Option<Named> {
        if depth > MAX_DEPTH {
            return None;
        }
        match shape {
            Shape::Name(name) => Some(match self.scope.names.get(&name) {
                // What the function itself binds the name to comes before
                // what other functions bind it to. An import is never
                // shadowed by a guess.
                bound
                    if bound
                        .is_none_or(|bound| bound.as_ref().is_none_or(|bound| bound.inferred))
                        && let Some(local) = self.local(&name) =>
                {
                    match local {
                        Ok(Some(full)) => Named {
                            text: full,
                            inferred: true,
                        },
                        // Bound to a value of unknown type: the name as written.
                        Ok(None) => Named {
                            text: name,
                            inferred: false,
                        },
                        Err(()) => return None,
                    }
                }
                Some(Some(bound)) => Named {
                    text: bound.name.clone(),
                    inferred: bound.inferred,
                },
                // Bound to several things: naming it would be a guess.
                Some(None) => return None,
                None => Named {
                    text: name,
                    inferred: false,
                },
            }),
            Shape::Path(name) => Some(match self.scope.names.get(&name) {
                Some(Some(bound)) if !bound.inferred => Named {
                    text: bound.name.clone(),
                    inferred: false,
                },
                _ => Named {
                    text: name,
                    inferred: false,
                },
            }),
            Shape::Root(name) => Some(Named {
                text: name,
                inferred: false,
            }),
            Shape::Member { object, name } => {
                // `self._client`, set in the class to what a library names:
                // `self._client = redis.Redis`.
                let owner = text(object, self.source).trim();
                if matches!(owner, "self" | "cls" | "this")
                    && let Some(Some(bound)) = self.scope.names.get(&format!("{owner}.{name}"))
                {
                    return Some(Named {
                        text: bound.name.clone(),
                        inferred: true,
                    });
                }
                let mut named = self.name(object, depth + 1)?;
                named.text.push_str(self.language.separator());
                named.text.push_str(&name);
                Some(named)
            }
            Shape::Call {
                function, returns, ..
            } => {
                let mut named = self.name_of(*function, depth + 1)?;
                let result = match returns {
                    Returns::Constructed => Some(named.text.clone()),
                    Returns::Named => self.language.result_type(&named.text),
                    Returns::Unknown => None,
                };
                match result {
                    Some(result) => named.text = result,
                    // What the call returns is not known: the name says so,
                    // and no rule matches through it by chance.
                    None => named.text.push_str("()"),
                }
                Some(named)
            }
            Shape::Wrapped(inner) => self.name(inner, depth + 1),
            Shape::Typed { written, inner } => {
                if written.starts_with('.') {
                    return Some(Named {
                        text: written,
                        inferred: true,
                    });
                }
                let (first, rest) = match written.split_once('.') {
                    Some((first, rest)) => (first.to_string(), Some(rest.to_string())),
                    None => (written, None),
                };
                if !matches!(self.scope.names.get(&first), Some(Some(bound)) if !bound.inferred) {
                    return inner.and_then(|inner| self.name(inner, depth + 1));
                }
                let mut named = self.name_of(Shape::Name(first), depth + 1)?;
                if let Some(rest) = rest {
                    named.text.push_str(self.language.separator());
                    named.text.push_str(&rest);
                }
                named.inferred = true;
                Some(named)
            }
            Shape::Other => None,
        }
    }

    /// What the functions being read bind `name` to, the innermost that
    /// binds it deciding: the type, `None` when the file does not tell it,
    /// an error when the function binds it to different types.
    fn local(&self, name: &str) -> Option<Result<Option<String>, ()>> {
        let locals = self.scope.locals.get(name)?;
        for function in self.within.0.iter().rev() {
            let mut bound = locals
                .iter()
                .filter(|local| local.function == *function)
                .peekable();
            if bound.peek().is_none() {
                continue;
            }
            let mut found: Option<&String> = None;
            for local in bound {
                match (&local.name, found) {
                    (Some(full), Some(other)) if full != other => return Some(Err(())),
                    (Some(full), _) => found = Some(full),
                    (None, _) => {}
                }
            }
            return Some(Ok(found.cloned()));
        }
        None
    }

    fn value(&self, node: Node, depth: usize) -> (Value, bool) {
        if depth > MAX_DEPTH {
            return (Value::Unknown, false);
        }
        let named = |node: Node| self.name(node, depth + 1).map(|named| named.text);
        if let Some(variable) = self.language.environment(node, self.source, &named) {
            return (Value::Environment(variable), false);
        }
        match self.language.literal(node, self.source) {
            Literal::Text(text) => (Value::Text(text), false),
            Literal::Template(prefix) if prefix.is_empty() => (Value::Unknown, false),
            Literal::Template(prefix) => (Value::Prefix(prefix), false),
            Literal::Concatenation(left, right) => {
                let (left, inferred) = self.value(left, depth + 1);
                match left {
                    Value::Text(start) => match self.value(right, depth + 1) {
                        (Value::Text(end), also) => (Value::Text(start + &end), inferred || also),
                        _ => (Value::Prefix(start), inferred),
                    },
                    other => (other, inferred),
                }
            }
            Literal::List(items) => {
                let mut words = Vec::new();
                let mut inferred = false;
                for item in &items {
                    match self.value(*item, depth + 1) {
                        (Value::Text(text), also) => {
                            words.push(text);
                            inferred |= also;
                        }
                        _ => break,
                    }
                }
                if words.is_empty() {
                    (Value::Unknown, false)
                } else if words.len() == items.len() {
                    (Value::Text(words.join(" ")), inferred)
                } else {
                    (Value::Prefix(words.join(" ")), inferred)
                }
            }
            Literal::Wrapped(inner) => self.value(inner, depth + 1),
            Literal::Other => match self.language.shape(node, self.source) {
                Shape::Name(name) => match self.scope.constants.get(&name) {
                    Some(Some(text)) => (Value::Text(text.clone()), true),
                    _ => (Value::Unknown, false),
                },
                Shape::Wrapped(inner) => self.value(inner, depth + 1),
                _ => (Value::Unknown, false),
            },
        }
    }

    fn declare(&mut self, node: Node) {
        for binding in self.language.bindings(node, self.source) {
            if let Some(value) = binding.value
                && let (Value::Text(text), false) = self.value(value, 0)
            {
                self.scope.constant(&binding.name, text);
            }
            let declared = binding
                .declared
                .and_then(|declared| self.name(declared, 0))
                .or_else(|| {
                    let written = binding.written.clone()?;
                    self.name_of(
                        Shape::Typed {
                            written,
                            inner: None,
                        },
                        0,
                    )
                })
                .map(|named| named.text);
            let built = || {
                let value = binding.value?;
                let shape = self.unwrapped(value);
                // `const run = exec`: another name for what `exec` stands for.
                if let Shape::Name(name) = &shape {
                    let named = self.name(value, 0)?;
                    // An attribute names even a module as it is written:
                    // `self._lib = redis`.
                    let other = named.text != *name || binding.name.contains('.');
                    return (other && !named.text.ends_with("()")).then_some(named.text);
                }
                // `self._client = self._lib.Redis`: a member of what a name
                // stands for, kept for an attribute of the object.
                if let Shape::Member { .. } = &shape
                    && binding.name.contains('.')
                {
                    let named = self.name(value, 0)?;
                    return (!named.text.ends_with("()")).then_some(named.text);
                }
                let Shape::Call { .. } = shape else {
                    return None;
                };
                let named = self.name(value, 0)?;
                // A name ending in `()` is the result of a function, of unknown type.
                (!named.text.ends_with("()")).then_some(named.text)
            };
            let full = declared.or_else(built);
            if let Some(&function) = self.within.0.last() {
                self.scope
                    .locals
                    .entry(binding.name.clone())
                    .or_default()
                    .push(Local {
                        function,
                        name: full.clone(),
                    });
            }
            if let Some(full) = full {
                self.scope.bind(&binding.name, full);
            }
        }
    }

    fn unwrapped<'t>(&self, mut node: Node<'t>) -> Shape<'t>
    where
        Self: 't,
    {
        for _ in 0..MAX_DEPTH {
            match self.language.shape(node, self.source) {
                Shape::Wrapped(inner) => node = inner,
                shape => return shape,
            }
        }
        Shape::Other
    }

    /// A call, what it may hand to a framework, and the functions written
    /// in place among its arguments.
    fn call<'t>(&self, node: Node<'t>) -> Option<(Call, Option<Hook>, Vec<Node<'t>>)>
    where
        Self: 't,
    {
        let Shape::Call {
            function,
            arguments,
            ..
        } = self.language.shape(node, self.source)
        else {
            return None;
        };
        let named = match *function {
            Shape::Name(name) if !self.language.calls_variables() => {
                match self.scope.names.get(&name) {
                    Some(Some(bound)) if !bound.inferred => Named {
                        text: bound.name.clone(),
                        inferred: false,
                    },
                    _ => Named {
                        text: name,
                        inferred: false,
                    },
                }
            }
            shape => self.name_of(shape, 0)?,
        };
        let mut hook = Hook {
            line: arguments.map_or(line(node), line),
            call: line(node),
            name: named.text.clone(),
            texts: Vec::new(),
            written: String::new(),
            passed: Vec::new(),
            inline: 0,
            arguments: 0,
            span: arguments.map_or((0, 0), |arguments| {
                (arguments.start_byte(), arguments.end_byte())
            }),
            marks: None,
        };
        let mut written_in_place = Vec::new();
        let arguments: Vec<Argument> = arguments
            .map(|arguments| self.language.arguments(arguments, self.source))
            .unwrap_or_default()
            .into_iter()
            .map(|(name, node)| {
                let (value, inferred) = self.value(node, 0);
                match &value {
                    Value::Text(text) => hook.texts.push((name.clone(), text.clone())),
                    Value::Unknown => {
                        if let Some(passed) = self.passed(node) {
                            hook.passed.push((name.clone(), passed));
                        } else if is_function(self.inner(node)) {
                            hook.inline += 1;
                            written_in_place.push(self.inner(node));
                        }
                    }
                    _ => {}
                }
                Argument {
                    name,
                    value,
                    inferred,
                }
            })
            .collect();
        hook.arguments = arguments.len();
        let hands = !hook.texts.is_empty() || !hook.passed.is_empty() || hook.inline > 0;
        let call = Call {
            line: line(node),
            callee: named.text,
            inferred: named.inferred,
            arguments,
            enclosed_by: Vec::new(),
        };
        Some((call, hands.then_some(hook), written_in_place))
    }

    /// The names of the calls whose arguments enclose a node, innermost
    /// first. `named` holds the calls met so far, which are all the
    /// ancestors of a node, since parents are visited before children.
    fn enclosing(&self, node: Node, named: &HashMap<usize, String>) -> Vec<String> {
        let mut found = Vec::new();
        let mut current = node;
        for _ in 0..MAX_DEPTH {
            let Some(parent) = current.parent() else {
                break;
            };
            if let Some(name) = named.get(&parent.id())
                && let Shape::Call {
                    arguments: Some(arguments),
                    ..
                } = self.language.shape(parent, self.source)
                && arguments.start_byte() <= node.start_byte()
                && node.end_byte() <= arguments.end_byte()
            {
                found.push(name.clone());
            }
            current = parent;
        }
        found
    }

    /// The name an argument passes: `handler`, `views.list`, and in Java
    /// `this::handle`.
    fn passed(&self, node: Node) -> Option<String> {
        if node.kind() == "method_reference" {
            let written = text(node, self.source).replace("::", ".");
            let written = written.strip_prefix("this.").unwrap_or(&written);
            return Some(written.to_string());
        }
        match self.unwrapped(node) {
            Shape::Name(_) | Shape::Member { .. } => self.name(node, 0).map(|named| named.text),
            _ => None,
        }
    }

    /// The node a wrapping node stands for.
    fn inner<'t>(&self, mut node: Node<'t>) -> Node<'t>
    where
        Self: 't,
    {
        for _ in 0..MAX_DEPTH {
            match self.language.shape(node, self.source) {
                Shape::Wrapped(inner) => node = inner,
                _ => break,
            }
        }
        node
    }
}

/// A function written where it is used: a lambda, a closure, an arrow
/// function. The grammars name them differently and no two of them use one
/// of these names for anything else.
fn is_function(node: Node) -> bool {
    matches!(
        node.kind(),
        "arrow_function"
            | "function_expression"
            | "function"
            | "lambda"
            | "func_literal"
            | "lambda_expression"
            | "anonymous_method_expression"
            | "closure_expression"
    )
}

pub(super) fn analyse<L: Language>(language: &L, source: &str) -> Facts {
    analyse_with(language, source, false)
}

/// Reads the facts of a file; with `rich`, the decisions of each flow are
/// gathered too (K6).
pub(super) fn analyse_with<L: Language>(language: &L, source: &str, rich: bool) -> Facts {
    let Some(tree) = parse(&language.grammar(), source) else {
        return Facts {
            error_line: Some(1),
            ..Facts::default()
        };
    };
    let mut analysis = Analysis {
        language,
        source,
        scope: Scope::default(),
        within: Enclosing::default(),
    };

    // Imports first: they give the names everything else is resolved with.
    walk(&tree, |node| {
        language.import(node, source, &mut analysis.scope)
    });
    // Then variables, so a call can be named whether it comes before or after
    // the declaration in the file.
    // A function written in place has names of its own like any other.
    let scopes = |node: Node| {
        is_function(node)
            || language
                .symbol(node, source)
                .is_some_and(|(kind, _)| kind.is_callable())
    };
    walk(&tree, |node| {
        analysis.within.at(node, scopes(node));
        analysis.declare(node);
    });
    analysis.within = Enclosing::default();

    let mut facts = Facts {
        error_line: first_error(&tree),
        ..Facts::default()
    };
    // What the flows are read from: the name of every call, the functions
    // with a name, and the ones written where they are passed.
    let mut named: HashMap<usize, String> = HashMap::new();
    let mut functions: Vec<Node> = Vec::new();
    let mut in_place: Vec<(u32, Node)> = Vec::new();
    let mut defaults: Vec<String> = Vec::new();
    walk(&tree, |node| {
        analysis.within.at(node, scopes(node));
        if let Some((kind, name)) = language.symbol(node, source) {
            if kind.is_callable() {
                functions.push(node);
            }
            facts.symbols.push(Declared {
                line: line(node),
                end_line: end_line(node),
                kind,
                name,
                container: language.container(node, source),
                bases: language
                    .bases(node)
                    .into_iter()
                    .filter_map(|base| analysis.name(base, 0))
                    .map(|base| base.text)
                    .collect(),
                default: false,
            });
        }
        if let Some((kind, _)) = language.symbol(node, source)
            && (kind.is_callable() || kind.is_type())
        {
            for marker in language.markers(node) {
                facts.hooks.push(marker_hook(marker, source, line(node)));
            }
        }
        defaults.extend(language.default_export(node, source));
        if facts.starts.is_none() && language.starts(node, source) {
            facts.starts = Some(line(node));
        }
        if let Some((mut call, hook, written_in_place)) = analysis.call(node) {
            call.enclosed_by = analysis.enclosing(node, &named);
            named.insert(node.id(), call.callee.clone());
            if let Some(hook) = &hook {
                in_place.extend(written_in_place.into_iter().map(|node| (hook.line, node)));
            }
            facts.hooks.extend(hook);
            facts.calls.push(call);
        }
    });
    let gathered = Rich::default();
    let reader = Reader {
        controls: language.controls(),
        source,
        named: &named,
        functions: &functions
            .iter()
            .map(|node| node.id())
            .collect::<HashSet<_>>(),
        rich: rich.then_some(&gathered),
    };
    for function in &functions {
        facts.flows.push(Flow {
            line: line(*function),
            end_line: end_line(*function),
            anonymous: false,
            top_level: false,
            steps: reader.flow(*function),
        });
        if rich {
            facts.decisions.push(gathered.found.take());
        }
    }
    for (line, function) in in_place {
        facts.flows.push(Flow {
            line,
            end_line: end_line(function),
            anonymous: true,
            top_level: false,
            steps: reader.flow(function),
        });
        if rich {
            facts.decisions.push(gathered.found.take());
        }
    }
    // The code outside any function, when the file is run as a program.
    if let Some(line) = facts.starts {
        facts.flows.push(Flow {
            line,
            end_line: end_line(tree.root_node()),
            anonymous: true,
            top_level: true,
            steps: reader.flow(tree.root_node()),
        });
        if rich {
            facts.decisions.push(gathered.found.take());
        }
    }
    contain(&mut facts.symbols);
    for symbol in &mut facts.symbols {
        symbol.default = symbol.container.is_none() && defaults.contains(&symbol.name);
    }
    facts.imports = analysis.scope.imports;
    facts.reexports = analysis.scope.reexports;
    facts.wildcards = analysis.scope.wildcards;
    facts
}

pub(super) fn parse(grammar: &tree_sitter::Language, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(grammar).ok()?;
    parser.parse(source, None)
}

/// Calls `visit` on every named node, parents before children.
pub(super) fn walk<'t>(tree: &'t Tree, mut visit: impl FnMut(Node<'t>)) {
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.is_named() {
            visit(node);
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

/// Line of the first node the parser could not make sense of.
pub(super) fn first_error(tree: &Tree) -> Option<u32> {
    if !tree.root_node().has_error() {
        return None;
    }
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            return Some(line(node));
        }
        // Errors are only below nodes that say they have one.
        if node.has_error() && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return Some(1);
            }
        }
    }
}

/// Reads a decorator, an annotation or an attribute from its text:
/// `@app.route("/x")`, `@GetMapping("/x")`, `[HttpGet("x")]`, `#[get("/x")]`.
fn marker_hook(marker: Node, source: &str, marks: u32) -> Hook {
    let written = text(marker, source).trim();
    let written = written
        .trim_start_matches(['@', '#', '!', '['])
        .trim_end_matches(']')
        .trim();
    let (name, arguments) = match written.split_once('(') {
        Some((name, rest)) => (name, rest.strip_suffix(')').unwrap_or(rest)),
        None => (written, ""),
    };
    // The strings among the arguments, whatever quotes them, each with the
    // name written before it: `topics = "orders"`, `name: 'sync'`.
    let mut texts = Vec::new();
    let mut characters = arguments.char_indices();
    while let Some((start, character)) = characters.next() {
        if character == '"' || character == '\'' {
            let mut text = String::new();
            for (_, inner) in characters.by_ref() {
                if inner == character {
                    break;
                }
                text.push(inner);
            }
            let before = arguments[..start].trim_end();
            let key = before
                .strip_suffix(['=', ':'])
                .map(str::trim_end)
                .map(|before| {
                    let word = before
                        .char_indices()
                        .rfind(|&(_, character)| !character.is_alphanumeric() && character != '_')
                        .map_or(before, |(position, character)| {
                            &before[position + character.len_utf8()..]
                        });
                    word.to_string()
                })
                .filter(|word| !word.is_empty());
            texts.push((key, text));
        }
    }
    Hook {
        line: line(marker),
        call: line(marker),
        name: name.trim().to_string(),
        texts,
        written: arguments.trim().to_string(),
        passed: Vec::new(),
        inline: 0,
        arguments: 0,
        span: (0, 0),
        marks: Some(marks),
    }
}

/// Gives each function written inside a type the name of that type: the
/// innermost one, when types are nested.
fn contain(symbols: &mut [Declared]) {
    let types: Vec<(u32, u32, String)> = symbols
        .iter()
        .filter(|symbol| symbol.kind.is_type())
        .map(|symbol| (symbol.line, symbol.end_line, symbol.name.clone()))
        .collect();
    for symbol in symbols {
        if symbol.container.is_some() || !symbol.kind.is_callable() {
            continue;
        }
        symbol.container = types
            .iter()
            .filter(|(start, end, _)| *start <= symbol.line && symbol.end_line <= *end)
            .min_by_key(|(start, end, _)| end - start)
            .map(|(_, _, name)| name.clone());
    }
}

/// One-based line a node ends at.
pub(super) fn end_line(node: Node) -> u32 {
    u32::try_from(node.end_position().row).unwrap_or(u32::MAX - 1) + 1
}

/// One-based line a node starts at.
pub(super) fn line(node: Node) -> u32 {
    u32::try_from(node.start_position().row).unwrap_or(u32::MAX - 1) + 1
}

pub(super) fn text<'t>(node: Node, source: &'t str) -> &'t str {
    source.get(node.byte_range()).unwrap_or("")
}

pub(super) fn field<'t>(node: Node<'t>, name: &str) -> Option<Node<'t>> {
    node.child_by_field_name(name)
}

/// The named children of a node.
pub(super) fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

pub(super) fn child_of_kind<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    children(node)
        .into_iter()
        .find(|child| child.kind() == kind)
}

/// The text of a string node whose only children are plain content, or the
/// content that comes before the first computed part.
pub(super) fn string<'t>(node: Node<'t>, source: &str, content: &[&str]) -> Literal<'t> {
    let mut text = String::new();
    for child in children(node) {
        // An escape is kept as written: decoding it would not change a host name.
        if content.contains(&child.kind()) || child.kind() == "escape_sequence" {
            text.push_str(super::engine::text(child, source));
        } else if is_delimiter(child.kind()) {
            continue;
        } else {
            return Literal::Template(text);
        }
    }
    Literal::Text(text)
}

fn is_delimiter(kind: &str) -> bool {
    matches!(
        kind,
        "string_start" | "string_end" | "interpolation_start" | "interpolation_quote"
    )
}
