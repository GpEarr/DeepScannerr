//! The plan of reading and documentation (docs/spec-knowledge-base.md,
//! K3): what to document, from the bottom up.

use std::fs;
use std::path::Path;

use deepscannerr_core::docplan::{self, Plan, PlanOptions};
use deepscannerr_core::scan;

/// A folder with these files, scanned.
fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, deepscannerr_core::Scan) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let scanned = scan(dir.path()).unwrap();
    (dir, scanned)
}

fn plan(dir: &Path, scanned: &deepscannerr_core::Scan, options: &PlanOptions) -> Plan {
    docplan::plan(scanned, dir, options).unwrap()
}

/// The names of the entries of one level, in the order of the plan.
fn names(plan: &Plan, level: u8) -> Vec<String> {
    plan.entries
        .iter()
        .filter(|entry| entry.level == level)
        .map(|entry| entry.name.clone())
        .collect()
}

#[test]
fn k3_3_a_function_comes_after_the_functions_it_calls() {
    let (dir, scanned) = project(&[(
        "app.py",
        "def top():\n    middle()\n\n\ndef middle():\n    bottom()\n\n\ndef bottom():\n    return 1\n",
    )]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    assert_eq!(names(&plan, 1), ["bottom", "middle", "top"]);
}

#[test]
fn k3_4_functions_that_call_each_other_are_one_cycle() {
    let (dir, scanned) = project(&[(
        "app.py",
        "def a():\n    b()\n\n\ndef b():\n    a()\n\n\ndef c():\n    a()\n\n\ndef d():\n    return 1\n",
    )]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let level = plan
        .entries
        .iter()
        .filter(|entry| entry.level == 1)
        .map(|entry| format!("{} {} {:?}", entry.kind, entry.name, entry.members))
        .collect::<Vec<_>>();
    assert_eq!(
        level,
        [r#"cycle a, b ["a", "b"]"#, "function c []", "function d []",]
    );
}

/// A small generator of numbers, the same for the same seed: the graphs of
/// the property test are random and repeatable.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        // A linear congruential generator (Knuth's MMIX constants).
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % bound as u64) as usize
    }
}

/// A Python project of `functions` functions spread over three files, each
/// calling a few others at random, cycles included.
fn random_project(seed: u64, functions: usize) -> Vec<(String, String)> {
    let mut random = Random(seed);
    let file = |function: usize| function % 3;
    let mut bodies = vec![Vec::new(); functions];
    let mut imports = vec![std::collections::BTreeSet::new(); 3];
    for (caller, body) in bodies.iter_mut().enumerate() {
        for _ in 0..random.below(4) {
            let callee = random.below(functions);
            if callee != caller {
                body.push(format!("    f{callee}()"));
                if file(callee) != file(caller) {
                    imports[file(caller)]
                        .insert(format!("from m{} import f{callee}", file(callee)));
                }
            }
        }
    }
    (0..3)
        .map(|module| {
            let mut text = imports[module]
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            text.push_str("\n\n");
            for (function, body) in bodies.iter().enumerate() {
                if file(function) == module {
                    text.push_str(&format!(
                        "\ndef f{function}():\n    pass\n{}\n\n",
                        body.join("\n")
                    ));
                }
            }
            (format!("m{module}.py"), text)
        })
        .collect()
}

#[test]
fn k3_property_outside_cycles_no_function_comes_before_one_it_calls() {
    for seed in 0..20 {
        let files = random_project(seed, 12 + seed as usize);
        let files = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect::<Vec<_>>();
        let (dir, scanned) = project(&files);
        let first = plan(dir.path(), &scanned, &PlanOptions::default());
        // The place of each function in the plan.
        let mut place = std::collections::BTreeMap::new();
        for (position, entry) in first.entries.iter().enumerate() {
            if entry.level != 1 {
                continue;
            }
            let members = match entry.members.is_empty() {
                true => vec![entry.name.clone()],
                false => entry.members.clone(),
            };
            for member in members {
                assert!(
                    place.insert(member.clone(), position).is_none(),
                    "seed {seed}: {member} is twice in the plan"
                );
            }
        }
        let declared = scanned
            .symbols
            .iter()
            .filter(|symbol| symbol.kind.name() == "function")
            .count();
        assert_eq!(place.len(), declared, "seed {seed}: every function once");
        let mut linked = 0;
        for edge in &scanned.calls {
            let caller = edge.caller.as_deref().unwrap();
            let callee = edge.callee.rsplit('.').next().unwrap();
            let (caller, callee) = (place[caller], place[callee]);
            assert!(
                callee <= caller,
                "seed {seed}: {} comes before {}, which it calls",
                edge.caller.as_deref().unwrap(),
                edge.callee
            );
            linked += 1;
        }
        assert!(linked > 0, "seed {seed}: the graph has calls");
        let again = plan(dir.path(), &scanned, &PlanOptions::default());
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&again).unwrap(),
            "seed {seed}: two plans are the same"
        );
    }
}

#[test]
fn k3_2_types_come_after_every_function_and_after_the_types_they_call() {
    let (dir, scanned) = project(&[(
        "app.py",
        "class Service:\n    def run(self):\n        return Store.save()\n\n\n\
         class Store:\n    @staticmethod\n    def save():\n        return 1\n",
    )]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let levels = plan
        .entries
        .iter()
        .map(|entry| format!("{} {}", entry.level, entry.name))
        .collect::<Vec<_>>();
    assert_eq!(levels[..2], ["1 save", "1 run"]);
    assert_eq!(names(&plan, 2), ["Store", "Service"]);
    // Each level after the one before.
    let order = plan
        .entries
        .iter()
        .map(|entry| entry.level)
        .collect::<Vec<_>>();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
}

#[test]
fn k3_2_files_come_after_the_types_and_after_the_files_they_call() {
    let (dir, scanned) = project(&[
        (
            "a.py",
            "from b import helper\n\n\ndef main():\n    helper()\n",
        ),
        ("b.py", "def helper():\n    return 1\n"),
        ("c.py", "X = 1\n"),
    ]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    assert_eq!(names(&plan, 3), ["b.py", "a.py", "c.py"]);
    let file = plan.entries.iter().find(|entry| entry.level == 3).unwrap();
    assert_eq!(
        (file.kind.as_str(), file.file.as_str(), file.line),
        ("file", "b.py", 1)
    );
}

#[test]
fn k3_2_python_folders_are_modules_after_the_folders_they_call() {
    let (dir, scanned) = project(&[
        (
            "app/main.py",
            "from lib.util import helper\n\n\ndef main():\n    helper()\n",
        ),
        ("lib/util.py", "def helper():\n    return 1\n"),
        ("setup.py", "X = 1\n"),
    ]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    // `.`, the root, is free and comes first by its path (K3.5).
    assert_eq!(names(&plan, 4), [".", "lib", "app"]);
    let module = plan
        .entries
        .iter()
        .find(|entry| entry.name == "lib")
        .unwrap();
    assert_eq!(
        (module.kind.as_str(), module.file.as_str()),
        ("module", "lib")
    );
}

#[test]
fn k3_2_a_crate_a_package_and_a_project_are_one_module_each() {
    let (dir, scanned) = project(&[
        (
            "core/Cargo.toml",
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\n",
        ),
        ("core/src/lib.rs", "pub fn one() -> u32 {\n    1\n}\n"),
        ("core/src/parse/mod.rs", "pub fn two() -> u32 {\n    2\n}\n"),
        ("web/package.json", "{\"name\": \"web\"}\n"),
        ("web/src/a.js", "function a() {\n  return 1;\n}\n"),
        ("web/lib/b.js", "function b() {\n  return 2;\n}\n"),
        (
            "api/Api.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n",
        ),
        (
            "api/Controllers/Home.cs",
            "class Home {\n  void Index() {}\n}\n",
        ),
        ("api/Models/User.cs", "class User {\n  void Save() {}\n}\n"),
    ]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    assert_eq!(names(&plan, 4), ["api", "core", "web"]);
}

#[test]
fn k3_7_each_entry_gives_its_lines_and_its_size() {
    let (dir, scanned) = project(&[
        (
            "app/main.py",
            "def a():\n    x = 1\n    return x\n\n\nclass B:\n    def c(self):\n        return 2\n",
        ),
        ("app/other.py", "Y = 1\nZ = 2\n"),
    ]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let sizes = plan
        .entries
        .iter()
        .map(|entry| {
            format!(
                "{} {} {} {}",
                entry.level,
                entry.name,
                entry.lines.as_deref().unwrap_or("-"),
                entry.size
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        sizes,
        [
            "1 a 1-3 3",
            "1 c 7-8 2",
            "2 B 6-8 3",
            "3 app/main.py 1-8 8",
            "3 app/other.py 1-2 2",
            "4 app - 10",
        ]
    );
}

#[test]
fn k3_7_each_entry_names_the_earlier_entries_it_rests_on() {
    let (dir, scanned) = project(&[
        (
            "app/main.py",
            "from app.util import helper\n\n\nclass B:\n    def c(self):\n        return helper()\n",
        ),
        ("app/util.py", "def helper():\n    return 1\n"),
    ]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let name = |id: usize| plan.entries[id - 1].name.clone();
    let rests = plan
        .entries
        .iter()
        .enumerate()
        .map(|(position, entry)| {
            assert_eq!(entry.id, position + 1);
            for &earlier in &entry.depends_on {
                assert!(earlier < entry.id, "{} rests on a later entry", entry.name);
            }
            let on = entry
                .depends_on
                .iter()
                .map(|&id| name(id))
                .collect::<Vec<_>>();
            format!("{}: {}", entry.name, on.join(" "))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rests,
        [
            "helper: ",
            "c: helper",
            "B: c",
            "app/util.py: helper",
            "app/main.py: B app/util.py",
            "app: app/util.py app/main.py",
        ]
    );
}

#[test]
fn k3_7_each_entry_gives_its_external_calls_and_the_entrypoints_that_run_it() {
    let (dir, scanned) = project(&[(
        "app.py",
        "import requests\nfrom flask import Flask\n\napp = Flask(__name__)\n\n\n\
         @app.route(\"/users\")\ndef users():\n    return load()\n\n\n\
         def load():\n    return requests.get(\"https://api.example.com/users\")\n",
    )]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let entry = |name: &str| {
        plan.entries
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
    };
    assert_eq!(
        entry("load").external_calls,
        ["http https://api.example.com/users (app.py:13)"]
    );
    assert!(entry("load").entrypoints.is_empty());
    assert!(entry("users").external_calls.is_empty());
    assert_eq!(entry("users").entrypoints, ["http_route /users (app.py:7)"]);
    // A file holds both.
    assert_eq!(
        entry("app.py").entrypoints,
        ["http_route /users (app.py:7)"]
    );
    assert_eq!(entry("app.py").external_calls.len(), 1);
}

#[test]
fn k3_6_a_folder_or_a_file_limits_the_plan_to_what_it_holds() {
    let files = [
        (
            "app/main.py",
            "from lib.util import helper\n\n\ndef main():\n    helper()\n",
        ),
        (
            "lib/util.py",
            "def helper():\n    return 1\n\n\ndef unused():\n    return 2\n",
        ),
        ("lib/more.py", "def more():\n    return 3\n"),
    ];
    let (dir, scanned) = project(&files);
    let scoped = |scope: &str| {
        let options = PlanOptions {
            scope: Some(scope.to_string()),
            ..PlanOptions::default()
        };
        plan(dir.path(), &scanned, &options)
            .entries
            .iter()
            .map(|entry| format!("{} {}", entry.level, entry.name))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        scoped("lib"),
        [
            "1 more",
            "1 helper",
            "1 unused",
            "3 lib/more.py",
            "3 lib/util.py",
            "4 lib",
        ]
    );
    // A file holds no folder: the module is left out.
    assert_eq!(
        scoped("lib/util.py"),
        ["1 helper", "1 unused", "3 lib/util.py"]
    );
    // The numbers and what an entry rests on stay within the plan.
    let options = PlanOptions {
        scope: Some("lib/util.py".to_string()),
        ..PlanOptions::default()
    };
    let plan = plan(dir.path(), &scanned, &options);
    assert_eq!(plan.entries[2].id, 3);
    assert_eq!(plan.entries[2].depends_on, [1, 2]);
}

#[test]
fn k3_6_an_entrypoint_limits_the_plan_to_what_it_reaches() {
    let (dir, scanned) = project(&[
        (
            "web/app.py",
            "from flask import Flask\nfrom web.store import load\n\napp = Flask(__name__)\n\n\n\
             @app.route(\"/users\")\ndef users():\n    return load()\n",
        ),
        (
            "web/store.py",
            "def load():\n    return 1\n\n\ndef unused():\n    return 2\n",
        ),
        ("tools/other.py", "def other():\n    return 3\n"),
    ]);
    let options = PlanOptions {
        scope: Some("/users".to_string()),
        ..PlanOptions::default()
    };
    let plan = plan(dir.path(), &scanned, &options);
    let names = plan
        .entries
        .iter()
        .map(|entry| format!("{} {}", entry.level, entry.name))
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "1 load",
            "1 users",
            "3 web/store.py",
            "3 web/app.py",
            "4 web"
        ]
    );
}

/// A COBOL program of three sections of four paragraphs of 20 lines each;
/// the paragraph `LONG-ONE` of the last section has `long` lines.
fn cobol_program(name: &str, long: usize) -> String {
    let mut text = format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. {name}.\n       \
         PROCEDURE DIVISION.\n"
    );
    for section in 1..=3 {
        text.push_str(&format!("       S{section} SECTION.\n"));
        for paragraph in 1..=4 {
            let (title, lines) = match (section, paragraph) {
                (3, 4) => ("LONG-ONE".to_string(), long),
                _ => (format!("P{section}-{paragraph}"), 19),
            };
            text.push_str(&format!("       {title}.\n"));
            for line in 0..lines {
                if line == 0 && paragraph < 4 {
                    // Each paragraph runs the next one.
                    let next = match (section, paragraph + 1) {
                        (3, 4) => "LONG-ONE".to_string(),
                        (section, next) => format!("P{section}-{next}"),
                    };
                    text.push_str(&format!("           PERFORM {next}.\n"));
                } else {
                    text.push_str(&format!("           DISPLAY \"{title} {line}\".\n"));
                }
            }
        }
    }
    text.push_str("           GOBACK.\n");
    text
}

#[test]
fn k3_2_a_paragraph_belongs_to_its_section_and_a_program_follows_its_sections() {
    let (dir, scanned) = project(&[("BIG.cbl", &cobol_program("BIG", 19))]);
    let plan = plan(dir.path(), &scanned, &PlanOptions::default());
    let name = |id: usize| plan.entries[id - 1].name.clone();
    let level_two = plan
        .entries
        .iter()
        .filter(|entry| entry.level == 2)
        .map(|entry| {
            let on = entry
                .depends_on
                .iter()
                .map(|&id| name(id))
                .collect::<Vec<_>>();
            format!("{} {}: {}", entry.kind, entry.name, on.join(" "))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        level_two,
        [
            "section S1: P1-4 P1-3 P1-2 P1-1",
            "section S2: P2-4 P2-3 P2-2 P2-1",
            "section S3: LONG-ONE P3-3 P3-2 P3-1",
            "program BIG: S1 S2 S3",
        ]
    );
}

/// An entry as the budget tests read it: kind, name, its members and
/// whether it is over the budget.
fn described(entry: &docplan::Entry) -> String {
    let mut text = format!("{} {}", entry.kind, entry.name);
    if !entry.members.is_empty() {
        text.push_str(&format!(" [{}]", entry.members.join(" ")));
    }
    if entry.oversize {
        text.push_str(" oversize");
    }
    text
}

#[test]
fn k3_8_k3_9_a_budget_groups_small_entries_and_splits_large_ones() {
    let (dir, scanned) = project(&[("BIG.cbl", &cobol_program("BIG", 150))]);
    let options = PlanOptions {
        budget: Some(100),
        ..PlanOptions::default()
    };
    let plan = plan(dir.path(), &scanned, &options);
    for entry in &plan.entries {
        assert!(
            entry.size <= 100 || entry.oversize,
            "{} has {} lines",
            entry.name,
            entry.size
        );
    }
    let level = |number: u8| {
        plan.entries
            .iter()
            .filter(|entry| entry.level == number)
            .map(described)
            .collect::<Vec<_>>()
    };
    // Consecutive paragraphs of the file, up to 100 lines a part.
    assert_eq!(
        level(1),
        [
            "part P1-4, P1-3, P1-2, P1-1, P2-4 [P1-4 P1-3 P1-2 P1-1 P2-4]",
            "part P2-3, P2-2, P2-1 [P2-3 P2-2 P2-1]",
            "paragraph LONG-ONE oversize",
            "part P3-3, P3-2, P3-1 [P3-3 P3-2 P3-1]",
        ]
    );
    // A section over the budget is split into its paragraphs, a program
    // into its sections.
    assert_eq!(
        level(2),
        [
            "section S1",
            "section S2",
            "part S3 part 1 [P3-1 P3-2 P3-3]",
            "paragraph LONG-ONE oversize",
            "part BIG part 1 [S1]",
            "part BIG part 2 [S2]",
            "part S3 part 1 [P3-1 P3-2 P3-3]",
            "paragraph LONG-ONE oversize",
        ]
    );
    // A part rests on the entries its lines hold, not on all of those of
    // what it was split from.
    let rests = |name: &str| {
        let part = plan
            .entries
            .iter()
            .find(|entry| entry.name == name)
            .unwrap();
        part.depends_on
            .iter()
            .map(|&id| plan.entries[id - 1].name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(rests("BIG part 1"), ["S1"]);
    assert_eq!(rests("BIG part 2"), ["S2"]);
    // Numbers stay in order, and an entry rests only on earlier ones.
    for (position, entry) in plan.entries.iter().enumerate() {
        assert_eq!(entry.id, position + 1);
        assert!(
            entry.depends_on.iter().all(|&id| id < entry.id),
            "{}",
            entry.name
        );
    }
}

#[test]
fn k3_6_a_cobol_program_limits_the_plan_to_what_it_holds() {
    let (dir, scanned) = project(&[
        ("BIG.cbl", &cobol_program("BIG", 19)),
        ("OTHER.cbl", &cobol_program("OTHER", 19)),
    ]);
    let options = PlanOptions {
        scope: Some("big".to_string()),
        ..PlanOptions::default()
    };
    let plan = plan(dir.path(), &scanned, &options);
    let files = plan
        .entries
        .iter()
        .map(|entry| entry.file.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(files, ["BIG.cbl"].into());
    assert_eq!(names(&plan, 1).len(), 12, "every paragraph of BIG");
    assert_eq!(names(&plan, 2), ["S1", "S2", "S3", "BIG"]);
    assert_eq!(names(&plan, 3), ["BIG.cbl"]);
}
