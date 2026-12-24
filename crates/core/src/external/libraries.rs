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
        self.index
            .get_or_init(|| self.names().collect())
            .contains(name)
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

#[derive(Clone)]
pub(crate) struct Libraries {
    list: Vec<Library>,
    /// The libraries of each module.
    modules: HashMap<(Format, &'static str), Vec<usize>>,
    common: HashSet<&'static str>,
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

    /// The library `callee`, spelled in full, is a call of, if the file
    /// imports it: a local variable may have the name of a module.
    pub(crate) fn of_call(
        &self,
        format: Format,
        callee: &str,
        imports: &[Imported],
    ) -> Option<usize> {
        let last = callee.rsplit(separator(format)).next()?;
        self.around(format, callee)
            .filter(|(library, rest)| {
                let name = if rest.is_empty() { "." } else { last };
                self.list[*library].covers(name)
            })
            .map(|(library, _)| library)
            .find(|&library| {
                imports
                    .iter()
                    .any(|import| self.brings(format, &import.module, library))
            })
    }

    /// The library that has `name`, which the file may have taken from
    /// `namespace` with a star.
    pub(crate) fn of_star(&self, format: Format, namespace: &str, name: &str) -> Option<usize> {
        let first = name.split(separator(format)).next()?;
        self.around(format, namespace)
            .map(|(library, _)| library)
            .find(|&library| self.list[library].has(first))
    }

    /// The library, among those the file imports, that has a communicating
    /// method called as the last part of `callee`.
    pub(crate) fn of_method(
        &self,
        format: Format,
        callee: &str,
        imports: &[Imported],
    ) -> Option<usize> {
        let (_, last) = callee.rsplit_once(separator(format))?;
        if self.common.contains(last) {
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
            for name in library.names() {
                // On an object of the library, and on one of unknown origin
                // in a file that imports it.
                let found = match name {
                    "." => of_library(module),
                    name => {
                        of_library(&format!("{module}.Thing.{name}"))
                            && (COMMON.contains(&name)
                                || known
                                    .of_method(format, &format!("given.{name}"), &imports)
                                    .is_some())
                    }
                };
                if !found {
                    missed.push(format!("{}: {name}", library.package));
                }
            }
            // A name no list has, of a library that is all communication.
            assert_eq!(
                of_library(&format!("{module}.brandNewCall")),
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
            if !matches!(
                format,
                Format::Python | Format::JavaScript | Format::TypeScript
            ) {
                continue;
            }
            for module in &rule.modules {
                let plain = module.trim_end_matches('*').trim_end_matches(['.', '/']);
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
