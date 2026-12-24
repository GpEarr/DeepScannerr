//! The register of the libraries the default catalog covers: for each, the
//! version whose published package was read and what of it is reported.
//!
//! The rules name the calls a person thought of, with where their
//! destination is written. The register completes them: a call of a covered
//! library that no rule names is still reported.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use super::catalog::{Category, separator};
use crate::discovery::Format;
use crate::syntax::Imported;

/// One line per library, with six fields separated by a tab: package,
/// version, category, `every` or `named`, modules, names. The last two are
/// lists separated by a space; the name `.` is the module itself, called.
const PARTS: &[(&[Format], &str)] = &[
    (
        &[Format::Python],
        include_str!("../../rules/libraries/python.txt"),
    ),
    (
        &[Format::JavaScript, Format::TypeScript],
        include_str!("../../rules/libraries/javascript.txt"),
    ),
    (&[Format::Go], include_str!("../../rules/libraries/go.txt")),
    (
        &[Format::Rust],
        include_str!("../../rules/libraries/rust.txt"),
    ),
    (
        &[Format::Java],
        include_str!("../../rules/libraries/java.txt"),
    ),
    (
        &[Format::CSharp],
        include_str!("../../rules/libraries/csharp.txt"),
    ),
];

/// A library of the register.
#[derive(Clone)]
pub struct Library {
    pub languages: &'static [Format],
    pub package: &'static str,
    /// The version of the package that was read.
    pub version: &'static str,
    pub category: Category,
    /// The library exists to communicate: all its functions and methods are
    /// reported, and of its classes those in `names`, the others being
    /// values and errors. Otherwise only `names` are.
    pub every: bool,
    pub modules: Vec<&'static str>,
    /// What communicates, by its last name, wherever it is in the library.
    names: &'static str,
    index: OnceLock<HashSet<&'static str>>,
}

impl Library {
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.names.split(' ').filter(|name| !name.is_empty())
    }

    fn has(&self, name: &str) -> bool {
        let index = self.index.get_or_init(|| self.names().collect());
        // `DescribeInstancesWithContext` beside `DescribeInstances`: only
        // the second is listed.
        index.contains(name)
            || matches!(
                self.languages[0],
                Format::Go | Format::Java | Format::CSharp
            ) && VARIANTS
                .iter()
                .filter_map(|ending| name.strip_suffix(ending))
                .any(|name| index.contains(name))
    }

    /// True when a call to `name` of this library is reported; `.` is the
    /// module itself.
    pub fn covers(&self, name: &str) -> bool {
        self.has(name)
            || self.every
                && !name.starts_with(|first: char| first.is_uppercase())
                && !COMMON.contains(&name)
    }
}

/// Methods that text, lists, maps, promises and logs have too: on an object
/// of unknown origin they show no library, and in one that is all
/// communication they count only when listed (`requests.get().json()` reads
/// the answer already received).
const COMMON: &[&str] = &[
    // Python
    "add",
    "append",
    "capitalize",
    "casefold",
    "clear",
    "copy",
    "count",
    "debug",
    "decode",
    "difference",
    "discard",
    "encode",
    "endswith",
    "error",
    "exception",
    "extend",
    "find",
    "format",
    "get",
    "group",
    "groups",
    "index",
    "info",
    "insert",
    "intersection",
    "items",
    "join",
    "json",
    "keys",
    "log",
    "lower",
    "partition",
    "pop",
    "popitem",
    "remove",
    "replace",
    "reverse",
    "rfind",
    "rsplit",
    "rstrip",
    "lstrip",
    "setdefault",
    "sort",
    "split",
    "splitlines",
    "startswith",
    "strftime",
    "strip",
    "sub",
    "title",
    "to_dict",
    "translate",
    "union",
    "update",
    "upper",
    "values",
    "warning",
    "zfill",
    "critical",
    "isoformat",
    "as_string",
    "tolist",
    "to_json",
    "from_dict",
    "model_dump",
    "validate",
    "parse",
    // JavaScript
    "all",
    "apply",
    "at",
    "bind",
    "call",
    "catch",
    "concat",
    "delete",
    "emit",
    "entries",
    "every",
    "fill",
    "filter",
    "finally",
    "findIndex",
    "flat",
    "flatMap",
    "forEach",
    "has",
    "includes",
    "indexOf",
    "lastIndexOf",
    "map",
    "match",
    "next",
    "off",
    "on",
    "once",
    "push",
    "race",
    "reduce",
    "reject",
    "resolve",
    "return",
    "set",
    "shift",
    "size",
    "slice",
    "some",
    "splice",
    "substring",
    "test",
    "text",
    "then",
    "throw",
    "toISOString",
    "toJSON",
    "toString",
    "trim",
    "unshift",
    "use",
    "valueOf",
    "warn",
];

/// The same for the languages whose types the scan knows: there the type of
/// the object, when it is found, tells the library whatever the name.
const COMMON_OF_TYPED: &[&str] = &[
    "Add",
    "Append",
    "Bytes",
    "Cleanup",
    "Clone",
    "Close",
    "Contains",
    "Copy",
    "Count",
    "Debug",
    "Debugf",
    "Done",
    "Equal",
    "Equals",
    "Err",
    "Error",
    "Errorf",
    "Fatal",
    "Fatalf",
    "Flush",
    "Format",
    "Get",
    "Has",
    "Header",
    "Helper",
    "Index",
    "Info",
    "Infof",
    "Insert",
    "Join",
    "Key",
    "Keys",
    "Len",
    "Load",
    "Lock",
    "Log",
    "Logf",
    "Name",
    "Next",
    "Parse",
    "Path",
    "Pop",
    "Print",
    "Printf",
    "Println",
    "Push",
    "Range",
    "Read",
    "Remove",
    "Replace",
    "Reset",
    "Run",
    "Seek",
    "Set",
    "Size",
    "Skip",
    "Sort",
    "Split",
    "Store",
    "String",
    "Sub",
    "Text",
    "Time",
    "Trace",
    "Type",
    "Unlock",
    "Unwrap",
    "Value",
    "Values",
    "Wait",
    "Warn",
    "Warnf",
    "Write",
    "WriteByte",
    "WriteString",
    "AddRange",
    "All",
    "Any",
    "AppendLine",
    "Cast",
    "Clear",
    "Concat",
    "ContainsKey",
    "Dispose",
    "DisposeAsync",
    "Distinct",
    "EndsWith",
    "Except",
    "First",
    "FirstOrDefault",
    "ForEach",
    "GetEnumerator",
    "GetHashCode",
    "GetType",
    "GroupBy",
    "IndexOf",
    "Invoke",
    "Last",
    "LastOrDefault",
    "LogDebug",
    "LogError",
    "LogInformation",
    "LogWarning",
    "Max",
    "Min",
    "MoveNext",
    "OrderBy",
    "Reverse",
    "Select",
    "SelectMany",
    "Single",
    "SingleOrDefault",
    "StartsWith",
    "Substring",
    "Sum",
    "Take",
    "ToArray",
    "ToDictionary",
    "ToList",
    "ToLower",
    "ToString",
    "ToUpper",
    "Trim",
    "TryGetValue",
    "Where",
    "WriteLine",
    "accept",
    "add",
    "addAll",
    "and_then",
    "append",
    "apply",
    "as_mut",
    "as_ref",
    "as_str",
    "body",
    "borrow",
    "borrow_mut",
    "build",
    "bytes",
    "cast",
    "charAt",
    "chars",
    "clear",
    "clone",
    "cloned",
    "close",
    "collect",
    "compare",
    "contains",
    "containsKey",
    "containsValue",
    "contains_key",
    "copy",
    "count",
    "debug",
    "drain",
    "endsWith",
    "entrySet",
    "enumerate",
    "equals",
    "err",
    "error",
    "expect",
    "extend",
    "extend_from_slice",
    "filter",
    "find",
    "first",
    "flush",
    "forEach",
    "format",
    "get",
    "getOrDefault",
    "get_mut",
    "has",
    "hasNext",
    "hash",
    "hashCode",
    "header",
    "id",
    "index",
    "indexOf",
    "info",
    "insert",
    "into",
    "into_iter",
    "invoke",
    "isEmpty",
    "is_empty",
    "isPresent",
    "iter",
    "iter_mut",
    "iterator",
    "join",
    "key",
    "keySet",
    "keys",
    "last",
    "len",
    "length",
    "limit",
    "lines",
    "load",
    "lock",
    "log",
    "map",
    "map_err",
    "matches",
    "max",
    "merge",
    "min",
    "name",
    "new",
    "next",
    "ok",
    "ok_or",
    "or_else",
    "orElse",
    "parse",
    "path",
    "peek",
    "poll",
    "pop",
    "print",
    "printf",
    "println",
    "push",
    "push_str",
    "put",
    "putAll",
    "putIfAbsent",
    "read",
    "readLine",
    "remove",
    "replace",
    "reset",
    "rev",
    "reverse",
    "run",
    "set",
    "size",
    "skip",
    "sort",
    "sorted",
    "split",
    "start",
    "startsWith",
    "stream",
    "string",
    "sub",
    "substring",
    "sum",
    "swap",
    "tag",
    "take",
    "test",
    "text",
    "timeout",
    "toArray",
    "toList",
    "toString",
    "to_owned",
    "to_string",
    "to_vec",
    "trace",
    "transform",
    "trim",
    "type",
    "unlock",
    "unwrap",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "update",
    "url",
    "value",
    "values",
    "wait",
    "warn",
    "with_capacity",
    "write",
    "zip",
    "ReadAll",
    "abort",
    "block_on",
    "compile",
    "exit",
    "finish",
    "local_addr",
    "new_v4",
    "now",
    "printStackTrace",
    "sleep",
    "spawn",
    "spawn_blocking",
    "stop",
    "try_clone",
    "yield_now",
];

/// What ends the names of the other forms of a call that is listed.
const VARIANTS: &[&str] = &[
    "PagesWithContext",
    "WithContext",
    "WithCallback",
    "WithChan",
    "WithOptions",
    "WithResponse",
    "Request",
    "Pages",
    "Invoker",
    "Async",
];

/// True for the languages where a name can be spelled in full with no
/// import, and an object is known by its type.
fn spelled_in_full(format: Format) -> bool {
    matches!(format, Format::Rust | Format::Java | Format::CSharp)
}

#[derive(Clone)]
pub(crate) struct Libraries {
    list: Vec<Library>,
    /// The libraries of each module.
    modules: HashMap<(Format, &'static str), Vec<usize>>,
    common: HashSet<&'static str>,
    common_of_typed: HashSet<&'static str>,
}

impl Libraries {
    pub(crate) fn none() -> Libraries {
        Libraries::of(Vec::new())
    }

    pub(crate) fn builtin() -> Libraries {
        let list = PARTS.iter().flat_map(|&(languages, text)| {
            text.lines()
                .map(move |line| read(languages, line).expect("the register is valid"))
        });
        Libraries::of(list.collect())
    }

    fn of(list: Vec<Library>) -> Libraries {
        let mut modules = HashMap::<_, Vec<usize>>::new();
        for (position, library) in list.iter().enumerate() {
            for &module in &library.modules {
                for &format in library.languages {
                    modules.entry((format, module)).or_default().push(position);
                }
            }
        }
        Libraries {
            list,
            modules,
            common: COMMON.iter().copied().collect(),
            common_of_typed: COMMON_OF_TYPED.iter().copied().collect(),
        }
    }

    /// Forgets the libraries that have one of `modules`.
    pub(crate) fn drop_modules(&mut self, languages: &[Format], modules: &[String]) {
        let dropped = |library: &Library| {
            library
                .languages
                .iter()
                .any(|format| languages.contains(format))
                && modules
                    .iter()
                    .any(|module| library.modules.contains(&module.as_str()))
        };
        if self.list.iter().any(dropped) {
            let kept = self.list.drain(..).filter(|library| !dropped(library));
            *self = Libraries::of(kept.collect());
        }
    }

    pub(crate) fn list(&self) -> &[Library] {
        &self.list
    }

    /// The libraries of the modules `path` is in, the innermost first, each
    /// with what comes after the module.
    fn around<'p>(
        &'p self,
        format: Format,
        path: &'p str,
    ) -> impl Iterator<Item = (usize, &'p str)> + 'p {
        let join = separator(format);
        let ends = path
            .char_indices()
            .map(|(place, _)| place)
            .chain([path.len()])
            .filter(move |&place| {
                let rest = &path[place..];
                place > 0
                    && (rest.is_empty()
                        || rest.starts_with(join)
                        || rest.starts_with('/')
                        || rest.starts_with("()"))
            })
            .collect::<Vec<_>>();
        ends.into_iter().rev().flat_map(move |end| {
            self.modules
                .get(&(format, &path[..end]))
                .into_iter()
                .flatten()
                .map(move |&library| (library, &path[end..]))
        })
    }

    /// The library `callee`, spelled in full, is a call of. Where a module
    /// is reached only through an import, the file must have one: a local
    /// variable may have the name of a module.
    pub(crate) fn of_call(
        &self,
        format: Format,
        callee: &str,
        imports: &[Imported],
    ) -> Option<usize> {
        let mut parts = callee.rsplit(separator(format));
        let mut last = parts.next()?;
        // `Client::new` builds a `Client`, as `new Client()` does elsewhere.
        if format == Format::Rust && matches!(last, "new" | "default" | "builder") {
            last = parts.next()?;
        }
        self.around(format, callee)
            .filter(|(library, rest)| {
                let name = if rest.is_empty() { "." } else { last };
                self.list[*library].covers(name)
            })
            .map(|(library, _)| library)
            .find(|&library| {
                spelled_in_full(format)
                    || imports
                        .iter()
                        .any(|import| self.brings(format, &import.module, library))
            })
    }

    /// The library that has `name`, which the file may have taken from
    /// `namespace` with a star. A method is that of a type of the library:
    /// `IDatabase.StringGet` after `using StackExchange.Redis`.
    pub(crate) fn of_star(&self, format: Format, namespace: &str, name: &str) -> Option<usize> {
        let join = separator(format);
        let first = name.split(join).next()?;
        let mut parts = name.rsplit(join);
        let last = parts.next()?;
        // In `Instances.InstancesClient.Reset` the type is the second.
        let kind = parts.next().unwrap_or(last);
        self.around(format, namespace)
            .map(|(library, _)| library)
            .find(|&library| {
                let library = &self.list[library];
                if spelled_in_full(format) {
                    library.has(last) && (library.has(first) || library.has(kind))
                } else {
                    library.has(first)
                }
            })
    }

    /// The library, among those the file imports, that has a communicating
    /// method called as the last part of `callee`.
    pub(crate) fn of_method(
        &self,
        format: Format,
        callee: &str,
        imports: &[Imported],
    ) -> Option<usize> {
        let (owner, last) = callee.rsplit_once(separator(format))?;
        if of_the_language(format, owner) {
            return None;
        }
        let common = match format {
            Format::Python | Format::JavaScript | Format::TypeScript => &self.common,
            _ => &self.common_of_typed,
        };
        if common.contains(last) {
            return None;
        }
        imports
            .iter()
            .flat_map(|import| self.around(format, &import.module))
            .map(|(library, _)| library)
            .find(|&library| self.list[library].has(last))
    }

    /// True when importing `module` brings in `library`, or a namespace it
    /// is reached through.
    pub(crate) fn brings(&self, format: Format, module: &str, library: usize) -> bool {
        self.around(format, module)
            .any(|(found, _)| found == library)
            || self.list[library].modules.iter().any(|known| {
                known
                    .strip_prefix(module)
                    .is_some_and(|rest| rest.starts_with(separator(format)))
            })
    }
}

/// True when `owner` is spelled as a part of the standard library, or of the
/// runtime that goes with it: `io.ReadAll` is no method of a client.
fn of_the_language(format: Format, owner: &str) -> bool {
    let starts = |roots: &[&str]| {
        let join = separator(format);
        roots.iter().any(|root| {
            owner
                .strip_prefix(root)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(join))
        })
    };
    match format {
        Format::Go => starts(&[
            "bufio", "bytes", "context", "errors", "fmt", "io", "log", "math", "os", "path",
            "reflect", "sort", "strconv", "strings", "sync", "testing", "time",
        ]),
        Format::Rust => starts(&["std", "core", "alloc", "tokio"]),
        Format::Java => starts(&["java"]),
        Format::CSharp => starts(&["System"]),
        _ => false,
    }
}

fn read(languages: &'static [Format], line: &'static str) -> Option<Library> {
    let mut fields = line.split('\t');
    let mut field = || fields.next();
    Some(Library {
        languages,
        package: field()?,
        version: field()?,
        category: serde_json::from_value(field()?.into()).ok()?,
        every: match field()? {
            "every" => true,
            "named" => false,
            _ => return None,
        },
        modules: field()?.split(' ').collect(),
        names: field()?,
        index: OnceLock::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external::Catalog;
    use crate::syntax::Call;

    fn reported(catalog: &Catalog, format: Format, module: &str, callee: String) -> bool {
        let call = Call {
            line: 1,
            callee,
            inferred: false,
            from: None,
            enclosed_by: Vec::new(),
            arguments: Vec::new(),
        };
        let import = Imported {
            line: 1,
            module: module.to_string(),
            type_only: false,
        };
        !catalog.matches(format, &call, &[], &[import]).is_empty()
    }

    #[test]
    fn every_name_of_every_library_is_reported() {
        let known = Libraries::builtin();
        let mut missed = Vec::new();
        for library in known.list() {
            let format = library.languages[0];
            let module = library.modules[0];
            let imports = [Imported {
                line: 1,
                module: module.to_string(),
                type_only: false,
            }];
            let of_library = |callee: &str| known.of_call(format, callee, &imports).is_some();
            let join = separator(format);
            let common = match format {
                Format::Python | Format::JavaScript => COMMON,
                _ => COMMON_OF_TYPED,
            };
            for name in library.names() {
                // On an object of the library, and on one of unknown origin
                // in a file that imports it.
                let found = match name {
                    "." => of_library(module),
                    name => {
                        of_library(&format!("{module}{join}Thing{join}{name}"))
                            && (common.contains(&name)
                                || known
                                    .of_method(format, &format!("given{join}{name}"), &imports)
                                    .is_some())
                    }
                };
                if !found {
                    missed.push(format!("{}: {name}", library.package));
                }
            }
            // A name no list has, of a library that is all communication.
            assert_eq!(
                of_library(&format!("{module}{join}brandNewCall")),
                library.every,
                "{}",
                library.package
            );
        }
        assert_eq!(missed, Vec::<String>::new());
    }

    #[test]
    fn a_value_an_error_and_an_object_of_another_library_are_not_reported() {
        let catalog = Catalog::builtin();
        let python = |module: &str, callee: &str| {
            reported(&catalog, Format::Python, module, callee.to_string())
        };
        assert!(python("redis", "redis.Redis.hgetall"));
        assert!(!python("redis", "redis.ConnectionError"));
        assert!(!python("telegram", "telegram.InlineKeyboardButton"));
        // `redis` is a variable of a file that does not import the library.
        assert!(python("redis", "redis.brandNewCall"));
        assert!(!python("json", "redis.brandNewCall"));
        // Text and lists have it too.
        assert!(!python("httpx", "given.append"));
    }

    #[test]
    fn a_library_is_listed_once_and_each_module_of_the_rules_is_accounted_for() {
        let catalog = Catalog::builtin();
        let mut seen = HashSet::new();
        for library in catalog.libraries() {
            assert!(
                seen.insert((library.languages[0], library.package)),
                "{} is listed twice",
                library.package
            );
        }
        // The modules of the rules whose package was not read, and why.
        let unread = include_str!("../../rules/libraries/unread.txt")
            .lines()
            .filter_map(|line| line.split('\t').nth(1))
            .collect::<HashSet<_>>();
        let known = Libraries::builtin();
        for rule in catalog.rules() {
            let format = rule.languages[0];
            // The others have commands, not libraries.
            if !PARTS
                .iter()
                .any(|(languages, _)| languages.contains(&format))
            {
                continue;
            }
            for module in &rule.modules {
                let plain = module
                    .trim_end_matches('*')
                    .trim_end_matches(['.', '/', ':']);
                let read = known.around(format, plain).next().is_some()
                    || known.list().iter().any(|library| {
                        library.languages.contains(&format)
                            && library.modules.iter().any(|name| name.starts_with(plain))
                    });
                assert!(
                    read || unread.contains(module.as_str()),
                    "{}: read the package of {module} (benchmarks/libraries) or say in \
                     unread.txt why not",
                    rule.id
                );
            }
        }
    }
}
