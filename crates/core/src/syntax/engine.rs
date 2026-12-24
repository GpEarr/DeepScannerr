//! The part of the analysis that is the same in every language parsed with
//! tree-sitter. A language describes the shape of its nodes; this module
//! turns shapes into names, calls and values.

use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Parser, Tree};

use super::{Argument, Call, Declared, Facts, Hook, Imported, SymbolKind, Value};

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

    /// True where a library can give a text methods of its own.
    fn extends_text(&self) -> bool {
        false
    }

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

    /// The decorators, annotations or attributes of a declaration.
    fn markers<'t>(&self, _node: Node<'t>) -> Vec<Node<'t>> {
        Vec::new()
    }

    /// The type a function belongs to, when it is not written inside it:
    /// the type of a Rust `impl`, the receiver of a Go method.
    fn container(&self, _node: Node, _source: &str) -> Option<String> {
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

/// The calls that give one variable its value, each with the function it is
/// written in.
type Givers = Vec<(Option<(usize, usize)>, String)>;

/// The names a file can use and what each stands for.
#[derive(Default)]
pub(super) struct Scope {
    /// `None` marks a name bound to different things in different places.
    names: HashMap<String, Option<Bound>>,
    /// What each function binds a name to; `None` for a value whose type
    /// the file does not tell.
    locals: HashMap<String, Vec<Local>>,
    /// The call whose result a name holds, when the type of the result is
    /// not known, with the function that binds it (`None` outside them).
    given: HashMap<String, Givers>,
    /// Names assigned a string once, or always the same one.
    constants: HashMap<String, Option<String>>,
    imports: Vec<Imported>,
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
    /// The call whose result this is, or is reached from, when what it
    /// gives back is not known: `client.get_repo` for `repo.name` after
    /// `repo = client.get_repo(…)`.
    from: Option<String>,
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
    /// The calls of a file the grammar does not wholly understand, read from
    /// its text: a construct it does not know may hide what follows. Only
    /// what the tree does not already give, on the same line and with the
    /// same last name, is returned.
    fn recovered(&self, tree: &Tree, known: &[Call]) -> Vec<Call> {
        // Comments and strings are blanked, so what they say is not code.
        let mut code = self.source.as_bytes().to_vec();
        walk(tree, |node| {
            let kind = node.kind();
            if kind.contains("comment") || kind.contains("string") || kind.contains("char") {
                for byte in &mut code[node.start_byte()..node.end_byte()] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
            }
        });
        let last = |callee: &str| {
            let end = callee.rsplit(['.', ':']).next().unwrap_or(callee);
            end.to_string()
        };
        let mut known = known
            .iter()
            .map(|call| (call.line, last(&call.callee)))
            .collect::<HashSet<_>>();
        let mut found = Vec::new();
        let mut number = 1;
        for (at, byte) in code.iter().enumerate() {
            if *byte == b'\n' {
                number += 1;
            }
            if *byte != b'(' {
                continue;
            }
            let Some((path, constructed)) = written_path(&code[..at]) else {
                continue;
            };
            let Some(callee) = self.written_name(&path) else {
                continue;
            };
            if !known.insert((number, last(&callee))) {
                continue;
            }
            found.push(Call {
                line: number,
                callee,
                inferred: !constructed,
                from: None,
                enclosed_by: Vec::new(),
                arguments: vec![Argument {
                    name: None,
                    value: first_text(&self.source[at + 1..]).map_or(Value::Unknown, Value::Text),
                    inferred: false,
                }],
            });
        }
        found
    }

    /// The name of a call written as `path`, from what its first part names.
    fn written_name(&self, path: &str) -> Option<String> {
        let join = self.language.separator();
        let parts = path
            .split(['.', ':'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        let (first, rest) = parts.split_first()?;
        let first = if path.starts_with(['.', ':']) {
            // The object is on another line, or is not a name.
            format!("(…){join}{first}")
        } else if matches!(*first, "this" | "self" | "cls" | "base" | "super") {
            match rest.split_first() {
                Some((_, [])) | None => return None,
                Some((own, rest)) => return Some([&[*own], rest].concat().join(join)),
            }
        } else {
            match self.scope.names.get(*first) {
                Some(Some(bound)) => bound.name.clone(),
                _ => (*first).to_string(),
            }
        };
        Some(
            [first]
                .into_iter()
                .chain(rest.iter().map(|part| (*part).to_string()))
                .collect::<Vec<_>>()
                .join(join),
        )
    }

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
                            from: None,
                        },
                        // Bound to a value of unknown type: the name as written.
                        Ok(None) => Named {
                            from: self.given_by(&name),
                            text: name,
                            inferred: false,
                        },
                        Err(()) => return None,
                    }
                }
                Some(Some(bound)) => Named {
                    text: bound.name.clone(),
                    inferred: bound.inferred,
                    from: None,
                },
                // Bound to several things: naming it would be a guess.
                Some(None) => return None,
                None => Named {
                    from: self.given_by(&name),
                    text: name,
                    inferred: false,
                },
            }),
            Shape::Path(name) => Some(match self.scope.names.get(&name) {
                Some(Some(bound)) if !bound.inferred => Named {
                    text: bound.name.clone(),
                    inferred: false,
                    from: None,
                },
                _ => Named {
                    text: name,
                    inferred: false,
                    from: None,
                },
            }),
            Shape::Root(name) => Some(Named {
                text: name,
                inferred: false,
                from: None,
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
                        from: None,
                    });
                }
                let mut named = match self.name(object, depth + 1) {
                    Some(named) => named,
                    None => Named {
                        text: self.unnamed(object)?,
                        inferred: true,
                        from: None,
                    },
                };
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
                    Some(result) => {
                        named.text = result;
                        named.from = None;
                    }
                    // What the call returns is not known: the name says so,
                    // and no rule matches through it by chance.
                    None => {
                        named.from.get_or_insert_with(|| named.text.clone());
                        named.text.push_str("()");
                    }
                }
                Some(named)
            }
            Shape::Wrapped(inner) => self.name(inner, depth + 1),
            Shape::Typed { written, inner } => {
                if written.starts_with('.') {
                    return Some(Named {
                        text: written,
                        inferred: true,
                        from: None,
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

    /// The call that gave `name` its value, in the innermost function that
    /// says so or else anywhere in the file.
    fn given_by(&self, name: &str) -> Option<String> {
        let given = self.scope.given.get(name)?;
        self.within
            .0
            .iter()
            .rev()
            .map(Some)
            .chain([None])
            .find_map(|function| {
                given
                    .iter()
                    .find(|(within, _)| within.as_ref() == function)
                    .map(|(_, call)| call.clone())
            })
    }

    /// What stands for an object whose name would be a guess, or that has
    /// none: a variable bound to several things, `clients[0]`, `(a or b)`.
    /// The member keeps its own name, which a rule for any object matches.
    /// A text or a list written in place has only the methods of the language,
    /// unless a library can add some: `"https://host".GetJsonAsync()`.
    fn unnamed(&self, object: Node) -> Option<String> {
        match self.language.literal(object, self.source) {
            Literal::Other => {}
            Literal::Wrapped(inner) => return self.unnamed(inner),
            Literal::Text(_) | Literal::Template(_) | Literal::Concatenation(..)
                if self.language.extends_text() =>
            {
                return Some("(…)".to_string());
            }
            _ => return None,
        }
        let written = text(object, self.source).trim();
        let end = written
            .find(|character: char| !character.is_alphanumeric() && !"_.".contains(character))
            .unwrap_or(written.len());
        Some(
            match (written[..end].trim_end_matches('.'), &written[end..]) {
                ("", _) => "(…)".to_string(),
                (name, "") => name.to_string(),
                (name, _) => format!("{name}[…]"),
            },
        )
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
            // `repo = client.get_repo(…)`: what `repo` is, only the library
            // knows; that it comes from the client, the file says.
            if full.is_none()
                && let Some(value) = binding.value
                && let Some(call) = self.name(value, 0).and_then(|named| named.from)
            {
                self.scope
                    .given
                    .entry(binding.name.clone())
                    .or_default()
                    .push((self.within.0.last().copied(), call));
            }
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

    /// A call, and what it may hand to a framework.
    fn call(&self, node: Node) -> Option<(Call, Option<Hook>)> {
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
                        from: None,
                    },
                    _ => Named {
                        text: name,
                        inferred: false,
                        from: None,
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
            passed: Vec::new(),
            inline: 0,
            span: arguments.map_or((0, 0), |arguments| {
                (arguments.start_byte(), arguments.end_byte())
            }),
            marks: None,
        };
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
        let hands = !hook.texts.is_empty() || !hook.passed.is_empty() || hook.inline > 0;
        let call = Call {
            line: line(node),
            callee: named.text,
            inferred: named.inferred,
            from: named.from,
            arguments,
            enclosed_by: Vec::new(),
        };
        Some((call, hands.then_some(hook)))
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
    // The name of every call met so far, for the calls among its arguments.
    let mut named: HashMap<usize, String> = HashMap::new();
    walk(&tree, |node| {
        analysis.within.at(node, scopes(node));
        if let Some((kind, name)) = language.symbol(node, source) {
            if kind.is_callable() || kind.is_type() {
                for marker in language.markers(node) {
                    facts.hooks.push(marker_hook(marker, source, line(node)));
                }
            }
            facts.symbols.push(Declared {
                line: line(node),
                end_line: end_line(node),
                kind,
                name,
                container: language.container(node, source),
            });
        }
        if let Some((mut call, hook)) = analysis.call(node) {
            call.enclosed_by = analysis.enclosing(node, &named);
            named.insert(node.id(), call.callee.clone());
            facts.hooks.extend(hook);
            facts.calls.push(call);
        }
    });
    contain(&mut facts.symbols);
    if facts.error_line.is_some() {
        analysis.within = Enclosing::default();
        let recovered = analysis.recovered(&tree, &facts.calls);
        facts.calls.extend(recovered);
    }
    facts.imports = analysis.scope.imports;
    facts.wildcards = analysis.scope.wildcards;
    facts
}

/// The dotted name written just before an opening parenthesis, and whether
/// `new` comes before it. None for a declaration (`void Get(`, `func get(`)
/// and for a word of the language (`if (`).
fn written_path(before: &[u8]) -> Option<(String, bool)> {
    let part = |byte: u8| byte.is_ascii_alphanumeric() || b"_$.:?!".contains(&byte);
    let mut end = before.len();
    // `Get<T>(`: the type arguments are not part of the name.
    if before.last() == Some(&b'>') {
        let mut depth = 0;
        end = before.iter().rposition(|byte| {
            match byte {
                b'>' => depth += 1,
                b'<' => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        if before[..end].ends_with(b"::") {
            end -= 2;
        }
    }
    let start = before[..end]
        .iter()
        .rposition(|byte| !part(*byte))
        .map_or(0, |position| position + 1);
    let path = std::str::from_utf8(&before[start..end])
        .ok()?
        .replace(['?', '!'], "");
    let name = path.rsplit(['.', ':']).next()?;
    if name.is_empty() || name.starts_with(|first: char| first.is_ascii_digit()) {
        return None;
    }
    const WORDS: [&str; 17] = [
        "if", "for", "while", "switch", "catch", "return", "foreach", "using", "lock", "match",
        "function", "func", "fn", "def", "await", "and", "or",
    ];
    if WORDS.contains(&path.as_str()) {
        return None;
    }
    let previous = std::str::from_utf8(before[..start].trim_ascii_end())
        .unwrap_or_default()
        .rsplit(|character: char| !(character.is_alphanumeric() || character == '_'))
        .next()
        .unwrap_or_default()
        .to_string();
    // A word right before a name declares it, but for these.
    let same_line = !before[..start]
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_whitespace())
        .any(|byte| *byte == b'\n');
    let runs = [
        "", "new", "return", "await", "yield", "throw", "else", "in", "not", "and", "or", "go",
        "defer", "case", "do", "is", "as", "if", "while", "typeof", "void", "from", "with",
        "assert", "raise", "match", "async",
    ];
    if same_line && !path.starts_with('.') && !runs.contains(&previous.as_str()) {
        return None;
    }
    Some((path, previous == "new"))
}

/// The text a call is given first, when it is a plain string.
fn first_text(after: &str) -> Option<String> {
    let after = after.trim_start();
    let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let rest = &after[1..];
    let end = rest.find(quote)?;
    let written = &rest[..end];
    (!written.contains(['\\', '\n'])).then(|| written.to_string())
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
        passed: Vec::new(),
        inline: 0,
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
