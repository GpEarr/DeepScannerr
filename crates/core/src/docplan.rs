//! The plan of reading and documentation (docs/spec-knowledge-base.md,
//! K3): the units of the code in the order to document them, from the
//! bottom up, so that what a unit calls is described before it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Scan;
use crate::annotations::{Annotation, Annotations, Status, Subject};
use crate::calls::Certainty;
use crate::discovery::{FileKind, Format};
use crate::external::Symbol;
use crate::flows;
use crate::query::{self, QueryError};
use crate::syntax::SymbolKind;

/// What the plan is asked for.
#[derive(Debug, Clone, Default)]
pub struct PlanOptions {
    /// A folder, a file, a COBOL program or an entrypoint: the plan holds
    /// only what it holds (K3.6).
    pub scope: Option<String>,
    /// The lines a part may have: consecutive entries of a file are
    /// grouped up to it, and larger ones split (K3.8, K3.9).
    pub budget: Option<u32>,
}

/// The units to document, in order.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub entries: Vec<Entry>,
}

/// One unit to document.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// Its number in the plan, from 1.
    pub id: usize,
    /// 1 for functions, methods and COBOL paragraphs; 2 for types, COBOL
    /// sections and programs; 3 for files; 4 for folders and modules.
    pub level: u8,
    /// What the unit is: `function`, `method`, `paragraph`…, or `cycle`
    /// for units that call each other.
    pub kind: String,
    pub name: String,
    pub file: String,
    pub line: u32,
    /// The lines it spans, `40-58`; none for a module or a cycle, which
    /// span several places.
    pub lines: Option<String>,
    /// Its size, in lines.
    pub size: u32,
    /// For a cycle, the units in it.
    pub members: Vec<String>,
    /// The earlier entries it rests on: those it calls, at its level, and
    /// those it holds, at the level below.
    pub depends_on: Vec<usize>,
    /// The external calls in it: category, destination or library, place.
    pub external_calls: Vec<String>,
    /// The entrypoints that run it, or that are in it: kind, name, place.
    pub entrypoints: Vec<String>,
    /// The numbers of the annotations written about it, but the rejected
    /// ones (K4).
    pub annotations: Vec<u32>,
    /// True when it is over the budget and holds no smaller unit to split
    /// it into.
    pub oversize: bool,
    /// Where its units are declared: what a scope is matched against.
    #[serde(skip)]
    places: Vec<(String, u32)>,
    /// For a module, its files.
    #[serde(skip)]
    files: Vec<String>,
}

/// Something to document, of any level.
#[derive(Debug, Clone)]
struct Unit {
    kind: String,
    name: String,
    file: String,
    line: u32,
    /// The first and the last line; none for a module.
    lines: Option<(u32, u32)>,
    size: u32,
    /// For a module, its files.
    files: BTreeSet<String>,
}

impl Unit {
    /// Whether the place `file:line` is in this unit.
    fn holds(&self, file: &str, line: u32) -> bool {
        match self.lines {
            Some((first, last)) => self.file == file && first <= line && line <= last,
            None => self.files.contains(file),
        }
    }
}

impl Unit {
    fn of(symbol: &Symbol) -> Self {
        Unit {
            kind: symbol.kind.name().to_string(),
            name: symbol.name.clone(),
            file: symbol.file.clone(),
            line: symbol.line,
            lines: Some((symbol.line, symbol.end_line)),
            size: symbol.end_line.saturating_sub(symbol.line) + 1,
            files: BTreeSet::new(),
        }
    }
}

/// How many lines a file of the scan has: read in `root`, or else up to
/// the last line a symbol of it ends at.
fn line_count(scan: &Scan, root: &Path, file: &str) -> u32 {
    match std::fs::read(root.join(file)) {
        Ok(bytes) => {
            let breaks = bytes.iter().filter(|&&byte| byte == b'\n').count();
            let unended = bytes.last().is_some_and(|&byte| byte != b'\n');
            u32::try_from(breaks + usize::from(unended)).unwrap_or(u32::MAX)
        }
        Err(_) => scan
            .symbols
            .iter()
            .filter(|symbol| symbol.file == file)
            .map(|symbol| symbol.end_line)
            .max()
            .unwrap_or(1),
    }
}

/// Functions, methods and COBOL paragraphs: what the first level holds.
fn is_function(kind: SymbolKind) -> bool {
    kind.is_callable() && !is_type(kind)
}

/// Types, COBOL sections and programs: what the second level holds.
fn is_type(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Interface
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Section
            | SymbolKind::Program
    )
}

/// The units of one level, and the unit of that level each function of
/// the project belongs to, by its file and line.
struct Level {
    units: Vec<Unit>,
    owner: BTreeMap<(String, u32), usize>,
    /// For modules, the module of each source file.
    of_file: BTreeMap<String, usize>,
    /// For types, the types each one holds: a section in its program, a
    /// class in another. The holder comes after them, as after a call.
    holds: Vec<BTreeSet<usize>>,
}

fn functions(scan: &Scan) -> Level {
    let units = scan
        .symbols
        .iter()
        .filter(|symbol| is_function(symbol.kind))
        .map(Unit::of)
        .collect::<Vec<_>>();
    let owner = units
        .iter()
        .enumerate()
        .map(|(index, unit)| ((unit.file.clone(), unit.line), index))
        .collect();
    Level {
        units,
        owner,
        of_file: BTreeMap::new(),
        holds: Vec::new(),
    }
}

/// The directory of a file, `""` at the root.
fn directory(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// The types, and the type of each function: itself for a section or a
/// program, the type named as its container, or else the innermost one
/// whose lines hold it.
fn types(scan: &Scan) -> Level {
    let types = scan
        .symbols
        .iter()
        .filter(|symbol| is_type(symbol.kind))
        .collect::<Vec<_>>();
    let units = types
        .iter()
        .map(|symbol| Unit::of(symbol))
        .collect::<Vec<_>>();
    let mut owner = BTreeMap::new();
    for symbol in scan
        .symbols
        .iter()
        .filter(|symbol| symbol.kind.is_callable())
    {
        let found = if is_type(symbol.kind) {
            types
                .iter()
                .position(|unit| unit.file == symbol.file && unit.line == symbol.line)
        } else {
            let holding = types
                .iter()
                .enumerate()
                .filter(|(_, unit)| {
                    unit.file == symbol.file
                        && unit.line <= symbol.line
                        && symbol.line <= unit.end_line
                })
                .min_by_key(|(_, unit)| unit.end_line - unit.line)
                .map(|(index, _)| index);
            holding.or_else(|| {
                // A method declared apart from its type, as in a Rust
                // `impl` or a Go method: the type it names.
                let container = symbol.container.as_deref()?;
                let container = container.rsplit(['.', ':']).next().unwrap_or(container);
                let named = |here: &dyn Fn(&Symbol) -> bool| {
                    types
                        .iter()
                        .position(|unit| unit.name == container && here(unit))
                };
                named(&|unit| unit.file == symbol.file)
                    .or_else(|| named(&|unit| directory(&unit.file) == directory(&symbol.file)))
            })
        };
        if let Some(found) = found {
            owner.insert((symbol.file.clone(), symbol.line), found);
        }
    }
    // Each type is held by the innermost other type whose lines hold it.
    let mut holds = vec![BTreeSet::new(); types.len()];
    for (inner, symbol) in types.iter().enumerate() {
        let holder = types
            .iter()
            .enumerate()
            .filter(|(outer, unit)| {
                *outer != inner
                    && unit.file == symbol.file
                    && unit.line <= symbol.line
                    && symbol.end_line <= unit.end_line
                    && (unit.line, unit.end_line) != (symbol.line, symbol.end_line)
            })
            .min_by_key(|(_, unit)| unit.end_line - unit.line)
            .map(|(outer, _)| outer);
        if let Some(outer) = holder {
            holds[outer].insert(inner);
        }
    }
    Level {
        units,
        owner,
        of_file: BTreeMap::new(),
        holds,
    }
}

/// The source files, and the file of each function.
fn files(scan: &Scan, root: &Path) -> Level {
    let units = scan
        .files
        .iter()
        .filter(|file| matches!(file.kind, FileKind::Source { .. }))
        .map(|file| {
            let size = line_count(scan, root, &file.path);
            Unit {
                kind: "file".to_string(),
                name: file.path.clone(),
                file: file.path.clone(),
                line: 1,
                lines: Some((1, size.max(1))),
                size,
                files: BTreeSet::new(),
            }
        })
        .collect::<Vec<_>>();
    let index = units
        .iter()
        .enumerate()
        .map(|(index, unit)| (unit.file.as_str(), index))
        .collect::<BTreeMap<_, _>>();
    let owner = scan
        .symbols
        .iter()
        .filter(|symbol| symbol.kind.is_callable())
        .filter_map(|symbol| {
            let file = *index.get(symbol.file.as_str())?;
            Some(((symbol.file.clone(), symbol.line), file))
        })
        .collect();
    Level {
        units,
        owner,
        of_file: BTreeMap::new(),
        holds: Vec::new(),
    }
}

/// The folders that hold a crate, a JavaScript package or a C# project:
/// what a file of that language belongs to, whatever its own folder.
struct Roots {
    crates: BTreeSet<String>,
    packages: BTreeSet<String>,
    projects: BTreeSet<String>,
}

impl Roots {
    fn of(scan: &Scan) -> Self {
        let mut roots = Roots {
            crates: BTreeSet::new(),
            packages: BTreeSet::new(),
            projects: BTreeSet::new(),
        };
        for file in &scan.files {
            let name = file.path.rsplit('/').next().unwrap_or(&file.path);
            let set = match name {
                "Cargo.toml" => &mut roots.crates,
                "package.json" => &mut roots.packages,
                _ if name.to_ascii_lowercase().ends_with(".csproj") => &mut roots.projects,
                _ => continue,
            };
            set.insert(directory(&file.path).to_string());
        }
        roots
    }

    /// The module of a source file: the crate, the package or the project
    /// it is in, or else its folder (a Go or Java package, a Python folder).
    fn module_of(&self, file: &str, format: Format) -> String {
        let roots = match format {
            Format::Rust => Some(&self.crates),
            Format::JavaScript | Format::TypeScript => Some(&self.packages),
            Format::CSharp => Some(&self.projects),
            _ => None,
        };
        let mut folder = directory(file);
        let found = roots.and_then(|roots| {
            loop {
                if roots.contains(folder) {
                    break Some(folder);
                }
                if folder.is_empty() {
                    break None;
                }
                folder = directory(folder);
            }
        });
        match found.unwrap_or(directory(file)) {
            "" => ".".to_string(),
            module => module.to_string(),
        }
    }
}

/// The modules, and the module of each function.
fn modules(scan: &Scan, root: &Path) -> Level {
    let roots = Roots::of(scan);
    let of_file = scan
        .files
        .iter()
        .filter_map(|file| match file.kind {
            FileKind::Source { format } => {
                Some((file.path.as_str(), roots.module_of(&file.path, format)))
            }
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let mut sizes = BTreeMap::<&str, u32>::new();
    for (file, module) in &of_file {
        *sizes.entry(module.as_str()).or_default() += line_count(scan, root, file);
    }
    let names = of_file.values().cloned().collect::<BTreeSet<_>>();
    let units = names
        .iter()
        .map(|name| Unit {
            kind: "module".to_string(),
            name: name.clone(),
            file: name.clone(),
            line: 1,
            lines: None,
            size: sizes[name.as_str()],
            files: of_file
                .iter()
                .filter(|(_, module)| *module == name)
                .map(|(file, _)| file.to_string())
                .collect(),
        })
        .collect::<Vec<_>>();
    let index = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect::<BTreeMap<_, _>>();
    let owner = scan
        .symbols
        .iter()
        .filter(|symbol| symbol.kind.is_callable())
        .filter_map(|symbol| {
            let module = of_file.get(symbol.file.as_str())?;
            Some(((symbol.file.clone(), symbol.line), index[module.as_str()]))
        })
        .collect();
    let of_file = of_file
        .iter()
        .map(|(file, module)| (file.to_string(), index[module.as_str()]))
        .collect();
    Level {
        units,
        owner,
        of_file,
        holds: Vec::new(),
    }
}

/// What each unit of `level` calls: the calls between the functions of
/// the project, lifted to the units that hold them.
fn calls_between(scan: &Scan, level: &Level) -> Vec<BTreeSet<usize>> {
    let mut calls = vec![BTreeSet::new(); level.units.len()];
    for edge in &scan.calls {
        let Some(caller_line) = edge.caller_line else {
            continue;
        };
        let caller = level.owner.get(&(edge.file.clone(), caller_line));
        let callee = level
            .owner
            .get(&(edge.callee_file.clone(), edge.callee_line));
        if let (Some(&caller), Some(&callee)) = (caller, callee)
            && caller != callee
        {
            calls[caller].insert(callee);
        }
    }
    for (holder, held) in level.holds.iter().enumerate() {
        calls[holder].extend(held);
    }
    calls
}

/// The entries of one level, numbered from `next`: each unit of the level
/// once, or in the cycle it belongs to. `held` gives, for each unit, the
/// entries of the levels below it holds. Gives the entry of each unit too.
fn entries(
    scan: &Scan,
    number: u8,
    level: &Level,
    held: &[BTreeSet<usize>],
    next: usize,
) -> (Vec<Entry>, Vec<usize>) {
    let calls = calls_between(scan, level);
    let groups = bottom_up(&level.units, &calls);
    let mut entry_of = vec![0; level.units.len()];
    for (position, group) in groups.iter().enumerate() {
        for &unit in group {
            entry_of[unit] = next + position;
        }
    }
    let entries = groups
        .iter()
        .enumerate()
        .map(|(position, group)| {
            let id = next + position;
            let depends_on = group
                .iter()
                .flat_map(|&unit| {
                    calls[unit]
                        .iter()
                        .map(|&callee| entry_of[callee])
                        .chain(held.get(unit).into_iter().flatten().copied())
                })
                .filter(|&other| other != id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let first = &level.units[group[0]];
            let (kind, name, lines, members) = match group.as_slice() {
                [_] => (
                    first.kind.clone(),
                    first.name.clone(),
                    first.lines.map(|(from, to)| format!("{from}-{to}")),
                    Vec::new(),
                ),
                _ => {
                    let members = group
                        .iter()
                        .map(|&unit| level.units[unit].name.clone())
                        .collect::<Vec<_>>();
                    ("cycle".to_string(), members.join(", "), None, members)
                }
            };
            let held_by = |file: &str, line: u32| {
                group
                    .iter()
                    .any(|&unit| level.units[unit].holds(file, line))
            };
            let external_calls = scan
                .external_calls
                .iter()
                .filter(|call| held_by(&call.file, call.line))
                .map(|call| {
                    format!(
                        "{} {} ({}:{})",
                        call.category.name(),
                        call.destination.as_deref().unwrap_or(&call.library),
                        call.file,
                        call.line
                    )
                })
                .collect();
            let entrypoints = scan
                .entrypoints
                .iter()
                .filter(
                    |entrypoint| match (&entrypoint.function_file, entrypoint.function_line) {
                        (Some(file), Some(line)) => held_by(file, line),
                        _ => held_by(&entrypoint.file, entrypoint.line),
                    },
                )
                .map(|entrypoint| {
                    format!(
                        "{} {} ({}:{})",
                        entrypoint.kind.name(),
                        entrypoint.name.as_deref().unwrap_or(&entrypoint.marker),
                        entrypoint.file,
                        entrypoint.line
                    )
                })
                .collect();
            Entry {
                id,
                level: number,
                kind,
                name,
                file: first.file.clone(),
                line: first.line,
                lines,
                size: group.iter().map(|&unit| level.units[unit].size).sum(),
                members,
                depends_on,
                external_calls,
                entrypoints,
                annotations: Vec::new(),
                oversize: false,
                places: group
                    .iter()
                    .map(|&unit| (level.units[unit].file.clone(), level.units[unit].line))
                    .collect(),
                files: group
                    .iter()
                    .flat_map(|&unit| level.units[unit].files.iter().cloned())
                    .collect(),
            }
        })
        .collect();
    (entries, entry_of)
}

/// For each unit of `above`, the entries of `below` it holds: `parent`
/// gives the unit of `above` a unit of `below` is in.
fn holding(
    above: usize,
    below: &[usize],
    parent: impl Fn(usize) -> Option<usize>,
    held: &mut [BTreeSet<usize>],
) {
    debug_assert_eq!(held.len(), above);
    for (unit, &entry) in below.iter().enumerate() {
        if let Some(parent) = parent(unit) {
            held[parent].insert(entry);
        }
    }
}

/// A question for the plan, as the server takes it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocPlanKey {
    pub scope: Option<String>,
    pub budget: Option<u32>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// One page of the plan, in its order (K3.10), each entry with the
/// numbers of the `annotations` about it, when they are given.
pub fn doc_plan(
    scan: &Scan,
    root: &Path,
    key: &DocPlanKey,
    annotations: Option<&Annotations>,
) -> Result<Value, QueryError> {
    let options = PlanOptions {
        scope: key.scope.clone(),
        budget: key.budget,
    };
    let mut plan = plan(scan, root, &options)?;
    if let Some(annotations) = annotations {
        plan.attach(annotations);
    }
    query::page(&plan.entries, key.limit, key.cursor.as_deref())
}

impl Plan {
    /// The index of the entry `subject` is about: for a symbol, the
    /// smallest entry declared at its place; for an entrypoint, the
    /// smallest entry it runs; for a file, its entry; for a folder, its
    /// module, or else the first module with a file in it.
    pub fn entry_of(&self, subject: &Subject) -> Option<usize> {
        let find = |fits: &dyn Fn(&Entry) -> bool| self.entries.iter().position(fits);
        match subject {
            Subject {
                symbol: Some(_),
                file: Some(file),
                line: Some(line),
                ..
            } => find(&|entry| {
                entry.level <= 2
                    && entry
                        .places
                        .iter()
                        .any(|(place, at)| place == file && at == line)
            }),
            Subject {
                entrypoint: Some(_),
                file: Some(file),
                line: Some(line),
                ..
            } => {
                let place = format!("({file}:{line})");
                find(&|entry| {
                    entry.level <= 2
                        && entry
                            .entrypoints
                            .iter()
                            .any(|entrypoint| entrypoint.ends_with(&place))
                })
            }
            Subject {
                folder: Some(folder),
                ..
            } => find(&|entry| entry.level == 4 && entry.name == *folder).or_else(|| {
                find(&|entry| {
                    entry.level == 4 && entry.files.iter().any(|file| query::under(file, folder))
                })
            }),
            Subject {
                file: Some(file),
                symbol: None,
                entrypoint: None,
                ..
            } => find(&|entry| entry.level == 3 && entry.name == *file),
            _ => None,
        }
    }

    /// Gives each entry the numbers of the annotations about it, but the
    /// rejected ones (K3.7, K4).
    pub fn attach(&mut self, annotations: &Annotations) {
        for annotation in &annotations.annotations {
            if annotation.status == Status::Rejected {
                continue;
            }
            if let Some(index) = self.entry_of(&annotation.subject) {
                self.entries[index].annotations.push(annotation.id);
            }
        }
        for entry in &mut self.entries {
            entry.annotations.sort_unstable();
        }
    }

    /// `annotations` in the order of the plan (K4.14): those about an
    /// earlier entry first, and those about no entry last, each group by
    /// number.
    pub fn order(&self, annotations: &mut [Annotation]) {
        annotations.sort_by_key(|annotation| {
            (
                self.entry_of(&annotation.subject).unwrap_or(usize::MAX),
                annotation.id,
            )
        });
    }
}

/// The plan of `scan`, whose files are in `root`.
pub fn plan(scan: &Scan, root: &Path, options: &PlanOptions) -> Result<Plan, QueryError> {
    let entries = scoped(scan, whole_plan(scan, root), options.scope.as_deref())?;
    let entries = match options.budget {
        Some(0) => {
            return Err(QueryError(
                "the budget is a number of lines, 1 at least".to_string(),
            ));
        }
        Some(budget) => budgeted(scan, root, entries, budget),
        None => entries
            .into_iter()
            .map(|entry| (vec![entry.id], entry))
            .collect(),
    };
    Ok(Plan {
        entries: renumbered(entries),
    })
}

/// The entries of the plan within `scope`, when one is given.
fn scoped(scan: &Scan, whole: Vec<Entry>, scope: Option<&str>) -> Result<Vec<Entry>, QueryError> {
    let Some(scope) = scope else {
        return Ok(whole);
    };
    let path = scope.trim_end_matches('/');
    if scan.files.iter().any(|file| query::under(&file.path, path)) {
        return Ok(whole
            .into_iter()
            .filter(|entry| match entry.level {
                4 => entry.file != "." && query::under(&entry.file, path),
                _ => query::under(&entry.file, path),
            })
            .collect());
    }
    if let Some(program) = scan.symbols.iter().find(|symbol| {
        symbol.kind == SymbolKind::Program && symbol.name.eq_ignore_ascii_case(scope)
    }) {
        // What the program's lines hold; its file too when the file holds
        // nothing else; never a folder.
        let inside = |symbol: &Symbol| {
            symbol.file == program.file
                && program.line <= symbol.line
                && symbol.end_line <= program.end_line
        };
        let whole_file = scan
            .symbols
            .iter()
            .filter(|symbol| symbol.file == program.file)
            .all(inside);
        let places = scan
            .symbols
            .iter()
            .filter(|symbol| inside(symbol))
            .map(|symbol| (symbol.file.clone(), symbol.line))
            .collect::<BTreeSet<_>>();
        return Ok(whole
            .into_iter()
            .filter(|entry| match entry.level {
                1 | 2 => entry.places.iter().any(|place| places.contains(place)),
                3 => whole_file && entry.file == program.file,
                _ => false,
            })
            .collect());
    }
    let reached = reached_from(scan, scope)?;
    // An entry is kept when one of its units is reached, or when it holds
    // an entry kept at a level below.
    let mut kept = BTreeSet::new();
    let mut entries = Vec::new();
    for entry in whole {
        let keep = entry.places.iter().any(|place| reached.contains(place))
            || (entry.level >= 2 && entry.depends_on.iter().any(|id| kept.contains(id)));
        if keep {
            kept.insert(entry.id);
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// The entries numbered again from 1, in their order. Each comes with the
/// numbers it had, several for a part that groups entries; an entry split
/// into parts gives each of them its number. Each entry rests only on
/// earlier entries still in the plan.
fn renumbered(entries: Vec<(Vec<usize>, Entry)>) -> Vec<Entry> {
    let mut new_ids: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (position, (origin, _)) in entries.iter().enumerate() {
        for &old in origin {
            new_ids.entry(old).or_default().push(position + 1);
        }
    }
    entries
        .into_iter()
        .enumerate()
        .map(|(position, (_, mut entry))| {
            entry.id = position + 1;
            entry.depends_on = entry
                .depends_on
                .iter()
                .flat_map(|old| new_ids.get(old).into_iter().flatten().copied())
                .filter(|&id| id < entry.id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            entry
        })
        .collect()
}

/// The functions an entrypoint reaches, by the file and line they are
/// declared at; the links that rest on a name alone are not followed.
fn reached_from(scan: &Scan, wanted: &str) -> Result<BTreeSet<(String, u32)>, QueryError> {
    let found = query::entrypoints_named(scan, wanted, None);
    let entrypoint = match found.as_slice() {
        [only] => *only,
        [] => {
            return Err(QueryError(format!(
                "{wanted:?} is no folder or file of the scan, and no entrypoint: give a folder, \
                 a file, a COBOL program or an entrypoint as list_entrypoints names it"
            )));
        }
        several => {
            let listed = several
                .iter()
                .map(|entrypoint| {
                    format!(
                        "{} {} ({}:{})",
                        entrypoint.kind.name(),
                        entrypoint.name.as_deref().unwrap_or(&entrypoint.marker),
                        entrypoint.file,
                        entrypoint.line
                    )
                })
                .collect::<Vec<_>>();
            return Err(QueryError(format!(
                "{} entrypoints fit {wanted:?}: {}. Give more of the name",
                several.len(),
                listed.join("; ")
            )));
        }
    };
    let mut queue = Vec::new();
    match (&entrypoint.function_file, entrypoint.function_line) {
        (Some(file), Some(line)) => queue.push((file.clone(), line)),
        _ => {
            if let Some(flow) = flows::find(scan, &entrypoint.file, entrypoint.line) {
                queue.extend(
                    flow.reaches
                        .iter()
                        .filter(|reach| reach.certainty != Certainty::Possible)
                        .map(|reach| (reach.file.clone(), reach.line)),
                );
            }
        }
    }
    let mut reached = queue.iter().cloned().collect::<BTreeSet<_>>();
    while let Some((file, line)) = queue.pop() {
        for edge in &scan.calls {
            if edge.file == file
                && edge.caller_line == Some(line)
                && edge.certainty != Certainty::Possible
            {
                let next = (edge.callee_file.clone(), edge.callee_line);
                if reached.insert(next.clone()) {
                    queue.push(next);
                }
            }
        }
    }
    Ok(reached)
}

/// The plan of the whole scan.
fn whole_plan(scan: &Scan, root: &Path) -> Vec<Entry> {
    let functions = functions(scan);
    let types = types(scan);
    let files = files(scan, root);
    let modules = modules(scan, root);
    let file_index = |file: &str| files.units.iter().position(|unit| unit.file == file);
    let mut plan = Vec::new();

    let (entries, of_functions) = self::entries(scan, 1, &functions, &[], 1);
    plan.extend(entries);

    let mut held = vec![BTreeSet::new(); types.units.len()];
    let type_of = |unit: &Unit| types.owner.get(&(unit.file.clone(), unit.line)).copied();
    holding(
        types.units.len(),
        &of_functions,
        |unit| type_of(&functions.units[unit]),
        &mut held,
    );
    let (entries, of_types) = self::entries(scan, 2, &types, &held, plan.len() + 1);
    plan.extend(entries);

    // A file holds its types, and its functions that are in none.
    let mut held = vec![BTreeSet::new(); files.units.len()];
    holding(
        files.units.len(),
        &of_types,
        |unit| file_index(&types.units[unit].file),
        &mut held,
    );
    holding(
        files.units.len(),
        &of_functions,
        |unit| {
            let function = &functions.units[unit];
            match type_of(function) {
                Some(_) => None,
                None => file_index(&function.file),
            }
        },
        &mut held,
    );
    let (entries, of_files) = self::entries(scan, 3, &files, &held, plan.len() + 1);
    plan.extend(entries);

    let mut held = vec![BTreeSet::new(); modules.units.len()];
    holding(
        modules.units.len(),
        &of_files,
        |unit| modules.of_file.get(&files.units[unit].file).copied(),
        &mut held,
    );
    let (entries, _) = self::entries(scan, 4, &modules, &held, plan.len() + 1);
    plan.extend(entries);
    plan
}

/// The groups of units that call each other (Tarjan), each a single unit
/// when it calls none of the others back. `calls[u]` are the units `u`
/// calls.
fn cycles(calls: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let count = calls.len();
    let mut index = vec![usize::MAX; count];
    let mut low = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut stack = Vec::new();
    let mut groups = Vec::new();
    let mut next = 0;
    for root in 0..count {
        if index[root] != usize::MAX {
            continue;
        }
        // The units being visited, with the callees still to see.
        let mut visiting: Vec<(usize, Vec<usize>)> = Vec::new();
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        visiting.push((root, calls[root].iter().rev().copied().collect()));
        while let Some((unit, pending)) = visiting.last_mut() {
            let unit = *unit;
            if let Some(callee) = pending.pop() {
                if index[callee] == usize::MAX {
                    index[callee] = next;
                    low[callee] = next;
                    next += 1;
                    stack.push(callee);
                    on_stack[callee] = true;
                    visiting.push((callee, calls[callee].iter().rev().copied().collect()));
                } else if on_stack[callee] {
                    low[unit] = low[unit].min(index[callee]);
                }
                continue;
            }
            visiting.pop();
            if let Some((parent, _)) = visiting.last() {
                low[*parent] = low[*parent].min(low[unit]);
            }
            if low[unit] == index[unit] {
                let mut group = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    group.push(member);
                    if member == unit {
                        break;
                    }
                }
                group.sort_unstable();
                groups.push(group);
            }
        }
    }
    groups
}

/// The units, grouped into cycles and ordered so that each group comes
/// after those it calls; what the graph leaves free goes by file, then
/// line (K3.3-K3.5).
fn bottom_up(units: &[Unit], calls: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let key = |unit: usize| (units[unit].file.as_str(), units[unit].line, unit);
    let groups = cycles(calls)
        .into_iter()
        .map(|mut group| {
            group.sort_by_key(|&unit| key(unit));
            group
        })
        .collect::<Vec<_>>();
    let mut group_of = vec![0; units.len()];
    for (number, group) in groups.iter().enumerate() {
        for &unit in group {
            group_of[unit] = number;
        }
    }
    // What each group calls, and who calls it, between groups.
    let mut waiting = vec![BTreeSet::new(); groups.len()];
    let mut callers = vec![BTreeSet::new(); groups.len()];
    for (caller, callees) in calls.iter().enumerate() {
        for &callee in callees {
            let (from, to) = (group_of[caller], group_of[callee]);
            if from != to {
                waiting[from].insert(to);
                callers[to].insert(from);
            }
        }
    }
    // The first member of a group, by file and line, is its place.
    let mut ready = (0..groups.len())
        .filter(|&group| waiting[group].is_empty())
        .map(|group| (key(groups[group][0]), group))
        .collect::<BTreeSet<_>>();
    let mut order = Vec::new();
    while let Some((_, group)) = ready.pop_first() {
        order.push(groups[group].clone());
        for &caller in &callers[group] {
            waiting[caller].remove(&group);
            if waiting[caller].is_empty() {
                ready.insert((key(groups[caller][0]), caller));
            }
        }
    }
    order
}

// --- The budget (K3.8, K3.9) ----------------------------------------------

/// A piece of code a part is made of: a symbol, a file, or a module.
#[derive(Debug, Clone)]
struct Piece {
    kind: String,
    name: String,
    file: String,
    lines: Option<(u32, u32)>,
    size: u32,
    /// For a module, its files.
    files: Vec<String>,
}

impl Piece {
    fn of(entry: &Entry) -> Self {
        Piece {
            kind: entry.kind.clone(),
            name: entry.name.clone(),
            file: entry.file.clone(),
            lines: entry.lines.as_deref().and_then(|lines| {
                let (first, last) = lines.split_once('-')?;
                Some((first.parse().ok()?, last.parse().ok()?))
            }),
            size: entry.size,
            files: entry.files.clone(),
        }
    }

    /// Whether the place `file:line` is in the piece.
    fn holds(&self, file: &str, line: u32) -> bool {
        match self.lines {
            Some((first, last)) => self.file == file && first <= line && line <= last,
            None => self.files.iter().any(|held| held == file),
        }
    }
}

/// The units a piece holds, the outermost ones, in the order of their
/// lines: the files of a module, the symbols of a file or of a symbol.
fn pieces_in(scan: &Scan, root: &Path, piece: &Piece) -> Vec<Piece> {
    if piece.lines.is_none() {
        return piece
            .files
            .iter()
            .map(|file| {
                let size = line_count(scan, root, file);
                Piece {
                    kind: "file".to_string(),
                    name: file.clone(),
                    file: file.clone(),
                    lines: Some((1, size.max(1))),
                    size,
                    files: Vec::new(),
                }
            })
            .collect();
    }
    let Some((first, last)) = piece.lines else {
        return Vec::new();
    };
    let inside = scan
        .symbols
        .iter()
        .filter(|symbol| {
            symbol.file == piece.file
                && first <= symbol.line
                && symbol.end_line <= last
                && (symbol.line, symbol.end_line) != (first, last)
        })
        .collect::<Vec<_>>();
    let mut outermost = inside
        .iter()
        .filter(|symbol| {
            !inside.iter().any(|other| {
                other.line <= symbol.line
                    && symbol.end_line <= other.end_line
                    && (other.line, other.end_line) != (symbol.line, symbol.end_line)
            })
        })
        .map(|symbol| Piece {
            kind: symbol.kind.name().to_string(),
            name: symbol.name.clone(),
            file: symbol.file.clone(),
            lines: Some((symbol.line, symbol.end_line)),
            size: symbol.end_line.saturating_sub(symbol.line) + 1,
            files: Vec::new(),
        })
        .collect::<Vec<_>>();
    outermost.sort_by_key(|piece| piece.lines);
    outermost.dedup_by_key(|piece| piece.lines);
    outermost
}

/// The external calls and the entrypoints in a piece, as entries give them.
fn contents(scan: &Scan, holds: impl Fn(&str, u32) -> bool) -> (Vec<String>, Vec<String>) {
    let external_calls = scan
        .external_calls
        .iter()
        .filter(|call| holds(&call.file, call.line))
        .map(|call| {
            format!(
                "{} {} ({}:{})",
                call.category.name(),
                call.destination.as_deref().unwrap_or(&call.library),
                call.file,
                call.line
            )
        })
        .collect();
    let entrypoints = scan
        .entrypoints
        .iter()
        .filter(
            |entrypoint| match (&entrypoint.function_file, entrypoint.function_line) {
                (Some(file), Some(line)) => holds(file, line),
                _ => holds(&entrypoint.file, entrypoint.line),
            },
        )
        .map(|entrypoint| {
            format!(
                "{} {} ({}:{})",
                entrypoint.kind.name(),
                entrypoint.name.as_deref().unwrap_or(&entrypoint.marker),
                entrypoint.file,
                entrypoint.line
            )
        })
        .collect();
    (external_calls, entrypoints)
}

/// Where the units of each entry are declared, by its number.
type Places = BTreeMap<usize, Vec<(String, u32)>>;

/// An entry for a piece, at the level of the entry it comes from. It rests
/// on the entries of `from` whose units are in its lines, and on those
/// outside `from` altogether, which `from` calls.
fn piece_entry(
    scan: &Scan,
    places: &Places,
    from: &Entry,
    piece: &Piece,
    kind: &str,
    name: String,
    members: Vec<String>,
) -> Entry {
    let (external_calls, entrypoints) = contents(scan, |file, line| piece.holds(file, line));
    let whole = Piece::of(from);
    let depends_on = from
        .depends_on
        .iter()
        .copied()
        .filter(|id| {
            let at = places.get(id).map(Vec::as_slice).unwrap_or_default();
            let inside = |piece: &Piece| at.iter().any(|(file, line)| piece.holds(file, *line));
            inside(piece) || !inside(&whole)
        })
        .collect();
    Entry {
        id: from.id,
        level: from.level,
        kind: kind.to_string(),
        name,
        file: piece.file.clone(),
        line: piece.lines.map_or(1, |(first, _)| first),
        lines: piece.lines.map(|(first, last)| format!("{first}-{last}")),
        size: piece.size,
        members,
        depends_on,
        external_calls,
        entrypoints,
        annotations: Vec::new(),
        oversize: false,
        places: Vec::new(),
        files: piece.files.clone(),
    }
}

/// `piece`, over the budget, split into parts of the units it holds; a
/// unit over the budget is split in turn, and one that holds none is
/// left whole, marked `oversize`.
fn split(
    scan: &Scan,
    root: &Path,
    places: &Places,
    from: &Entry,
    piece: &Piece,
    budget: u32,
    out: &mut Vec<Entry>,
) {
    let children = pieces_in(scan, root, piece);
    if children.is_empty() {
        let mut whole = piece_entry(
            scan,
            places,
            from,
            piece,
            &piece.kind,
            piece.name.clone(),
            Vec::new(),
        );
        if piece.name == from.name && piece.kind == from.kind {
            whole = from.clone();
        }
        whole.oversize = true;
        out.push(whole);
        return;
    }
    let mut run: Vec<Piece> = Vec::new();
    let mut parts = 0;
    let mut flush = |run: &mut Vec<Piece>, out: &mut Vec<Entry>| {
        if run.is_empty() {
            return;
        }
        parts += 1;
        let lines = match (
            run.first().and_then(|p| p.lines),
            run.last().and_then(|p| p.lines),
        ) {
            (Some((first, _)), Some((_, last))) => Some((first, last)),
            _ => None,
        };
        let part = Piece {
            kind: "part".to_string(),
            name: format!("{} part {parts}", piece.name),
            file: piece.file.clone(),
            lines,
            size: run.iter().map(|piece| piece.size).sum(),
            files: run
                .iter()
                .flat_map(|piece| piece.files.iter().cloned())
                .chain(
                    run.iter()
                        .filter(|piece| piece.kind == "file")
                        .map(|piece| piece.file.clone()),
                )
                .collect(),
        };
        let members = run.iter().map(|piece| piece.name.clone()).collect();
        out.push(piece_entry(
            scan,
            places,
            from,
            &part,
            "part",
            part.name.clone(),
            members,
        ));
        run.clear();
    };
    let mut size = 0;
    for child in children {
        if child.size > budget {
            flush(&mut run, out);
            size = 0;
            split(scan, root, places, from, &child, budget, out);
        } else {
            if size + child.size > budget {
                flush(&mut run, out);
                size = 0;
            }
            size += child.size;
            run.push(child);
        }
    }
    flush(&mut run, out);
}

/// The entries within the budget: consecutive entries of a level and a
/// file grouped into parts up to it, larger ones split. Each comes with
/// the numbers of the entries it stands for.
fn budgeted(
    scan: &Scan,
    root: &Path,
    entries: Vec<Entry>,
    budget: u32,
) -> Vec<(Vec<usize>, Entry)> {
    let places = entries
        .iter()
        .map(|entry| (entry.id, entry.places.clone()))
        .collect::<Places>();
    let mut out = Vec::new();
    let mut run: Vec<Entry> = Vec::new();
    let flush = |run: &mut Vec<Entry>, out: &mut Vec<(Vec<usize>, Entry)>| match run.len() {
        0 => {}
        1 => {
            let entry = run.remove(0);
            out.push((vec![entry.id], entry));
        }
        _ => {
            let ids = run.iter().map(|entry| entry.id).collect::<Vec<_>>();
            let first = &run[0];
            let span = run
                .iter()
                .map(|entry| Piece::of(entry).lines)
                .collect::<Option<Vec<_>>>()
                .map(|spans| {
                    let first = spans.iter().map(|(first, _)| *first).min().unwrap_or(1);
                    let last = spans.iter().map(|(_, last)| *last).max().unwrap_or(first);
                    format!("{first}-{last}")
                });
            let members = run
                .iter()
                .map(|entry| entry.name.clone())
                .collect::<Vec<_>>();
            let part = Entry {
                id: first.id,
                level: first.level,
                kind: "part".to_string(),
                name: members.join(", "),
                file: first.file.clone(),
                line: run
                    .iter()
                    .map(|entry| entry.line)
                    .min()
                    .unwrap_or(first.line),
                lines: span,
                size: run.iter().map(|entry| entry.size).sum(),
                members,
                depends_on: run
                    .iter()
                    .flat_map(|entry| entry.depends_on.iter().copied())
                    .filter(|id| !ids.contains(id))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                external_calls: run
                    .iter()
                    .flat_map(|entry| entry.external_calls.clone())
                    .collect(),
                entrypoints: run
                    .iter()
                    .flat_map(|entry| entry.entrypoints.clone())
                    .collect(),
                annotations: run
                    .iter()
                    .flat_map(|entry| entry.annotations.clone())
                    .collect(),
                oversize: false,
                places: run.iter().flat_map(|entry| entry.places.clone()).collect(),
                files: Vec::new(),
            };
            run.clear();
            out.push((ids, part));
        }
    };
    let mut size = 0;
    for entry in entries {
        if entry.size > budget {
            flush(&mut run, &mut out);
            size = 0;
            let mut parts = Vec::new();
            split(
                scan,
                root,
                &places,
                &entry,
                &Piece::of(&entry),
                budget,
                &mut parts,
            );
            out.extend(parts.into_iter().map(|part| (vec![entry.id], part)));
            continue;
        }
        let joins = run.first().is_some_and(|first| {
            first.level == entry.level
                && first.file == entry.file
                && entry.level < 4
                && size + entry.size <= budget
        });
        if !joins {
            flush(&mut run, &mut out);
            size = 0;
        }
        size += entry.size;
        run.push(entry);
    }
    flush(&mut run, &mut out);
    out
}
