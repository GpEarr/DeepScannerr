//! The decisions of a function, as the flow readers give them in their richer mode (K6): every if, switch, match, IF and EVALUATE, with what its condition reads and what each of its branches does. Read again from the file when get_decisions asks; never kept by the scan.

use serde::Serialize;

use super::flow::{ExitKind, Step};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    If,
    Switch,
    Match,
    Evaluate,
}

/// A way out, inside a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exit {
    pub line: u32,
    pub kind: ExitKind,
    /// What is raised, for a throw.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// A piece of the text of a condition: code as written, or what a string holds between its quotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Code(String),
    Literal(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RawCondition {
    pub pieces: Vec<Piece>,
    /// The data names it reads, in order, once each.
    pub reads: Vec<String>,
}

impl RawCondition {
    /// What is left when no condition holds.
    pub(crate) fn otherwise() -> RawCondition {
        RawCondition {
            pieces: vec![Piece::Code("else".to_string())],
            reads: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawArm {
    pub line: u32,
    /// The first and the last line of what the branch holds.
    pub lines: (u32, u32),
    pub condition: RawCondition,
    pub assigns: Vec<String>,
    pub calls: Vec<String>,
    pub exits: Vec<Exit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawDecision {
    pub line: u32,
    pub kind: DecisionKind,
    /// How many decisions of the same flow hold it in a branch.
    pub depth: usize,
    /// What a switch, a match or an EVALUATE looks at.
    pub subject: Option<RawCondition>,
    pub arms: Vec<RawArm>,
    pub exhaustive: bool,
    /// K6.3: names that may be declared in a copybook included with REPLACING, sorted.
    pub as_written: Vec<String>,
}

pub(crate) fn push_once(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

/// What a case is for, with its strings kept: the pieces up to the sign that
/// starts its body.
pub(crate) fn cut_case(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut result = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Code(code) => {
                if let Some(position) = case_end(&code) {
                    result.push(Piece::Code(code[..position].to_string()));
                    break;
                }
                result.push(Piece::Code(code));
            }
            literal => result.push(literal),
        }
    }
    if let Some(Piece::Code(code)) = result.last_mut() {
        let trimmed = code.trim_end().trim_end_matches('{').trim_end().to_string();
        *code = trimmed;
    }
    if matches!(result.last(), Some(Piece::Code(code)) if code.is_empty()) {
        result.pop();
    }
    result
}

/// The earliest byte position in a piece of code where a case body starts.
fn case_end(code: &str) -> Option<usize> {
    let mut found = Vec::new();
    if let Some(position) = code.find('\n') {
        found.push(position);
    }
    for (position, _) in code.match_indices(':') {
        let before = code[..position].ends_with(':');
        let after = &code[position + 1..];
        // `::` is a path and `:=` an assignment.
        if !before && !after.starts_with(':') && !after.starts_with('=') {
            found.push(position);
            break;
        }
    }
    for arrow in ["=>", "->"] {
        if let Some(position) = code.find(arrow) {
            found.push(position);
        }
    }
    found.into_iter().min()
}

/// What a function reads and calls below these steps: the names of its
/// calls, once each, and how it is left, not counting the breaks of loops
/// written inside it.
pub(crate) fn effects(steps: &[Step], calls: &mut Vec<String>, exits: &mut Vec<Exit>) {
    gather(steps, false, calls, exits);
}

fn gather(steps: &[Step], in_loop: bool, calls: &mut Vec<String>, exits: &mut Vec<Exit>) {
    for step in steps {
        match step {
            Step::Call { callee, .. } => push_once(calls, callee.clone()),
            Step::Exit { line, kind, label } => {
                if !(in_loop && matches!(kind, ExitKind::Break | ExitKind::Continue)) {
                    exits.push(Exit {
                        line: *line,
                        kind: *kind,
                        label: label.clone(),
                    });
                }
            }
            Step::Branch { arms, .. } => {
                for arm in arms {
                    gather(&arm.steps, in_loop, calls, exits);
                }
            }
            Step::Loop { steps, .. } => gather(steps, true, calls, exits),
            Step::Try {
                steps,
                handlers,
                finally,
                ..
            } => {
                gather(steps, in_loop, calls, exits);
                for handler in handlers {
                    gather(&handler.steps, in_loop, calls, exits);
                }
                gather(finally, in_loop, calls, exits);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::flow::{Flow, Step};
    use crate::syntax::{Format, decisions};

    fn code(text: &str) -> Piece {
        Piece::Code(text.to_string())
    }

    fn literal(text: &str) -> Piece {
        Piece::Literal(text.to_string())
    }

    fn cased(pieces: Vec<Piece>) -> String {
        cut_case(pieces)
            .iter()
            .map(|piece| match piece {
                Piece::Code(code) => code.clone(),
                Piece::Literal(_) => "\"…\"".to_string(),
            })
            .collect()
    }

    #[test]
    fn a_case_is_cut_where_its_body_starts_as_flow_case_does() {
        assert_eq!(cased(vec![code("case 1: p(); break;")]), "case 1");
        assert_eq!(cased(vec![code("default:")]), "default");
        assert_eq!(
            cased(vec![code("Shape::Circle { r } => area(r),")]),
            "Shape::Circle { r }"
        );
        assert_eq!(cased(vec![code("case m := <-ch:")]), "case m := <-ch");
        assert_eq!(cased(vec![code("_ => S()")]), "_");
    }

    #[test]
    fn a_case_keeps_its_strings_and_stops_at_the_arrow() {
        assert_eq!(
            cut_case(vec![code("case "), literal("a:b"), code(" -> x();")]),
            [code("case "), literal("a:b")]
        );
        assert_eq!(
            cased(vec![code("case "), literal("a:b"), code(" -> x();")]),
            "case \"…\""
        );
    }

    #[test]
    fn a_string_that_spans_two_lines_is_a_literal_and_none_of_it_is_code() {
        assert_eq!(
            cut_case(vec![
                code("case "),
                literal("line one\nline two"),
                code(": run();")
            ]),
            [code("case "), literal("line one\nline two")]
        );
    }

    fn exit(line: u32, kind: ExitKind) -> Step {
        Step::Exit {
            line,
            kind,
            label: String::new(),
        }
    }

    fn call(callee: &str) -> Step {
        Step::Call {
            line: 1,
            callee: callee.to_string(),
            propagates: false,
        }
    }

    #[test]
    fn the_calls_of_a_branch_are_listed_once_each_in_order() {
        let steps = [call("b"), call("a"), call("b")];
        let (mut calls, mut exits) = (Vec::new(), Vec::new());
        effects(&steps, &mut calls, &mut exits);
        assert_eq!(calls, ["b", "a"]);
        assert!(exits.is_empty());
    }

    #[test]
    fn a_return_or_a_throw_in_a_loop_leaves_the_branch_but_a_break_does_not() {
        let steps = [
            exit(1, ExitKind::Break),
            Step::Loop {
                line: 2,
                label: String::new(),
                steps: vec![
                    exit(3, ExitKind::Break),
                    exit(4, ExitKind::Continue),
                    exit(5, ExitKind::Return),
                    exit(6, ExitKind::Throw),
                ],
            },
        ];
        let (mut calls, mut exits) = (Vec::new(), Vec::new());
        effects(&steps, &mut calls, &mut exits);
        let found: Vec<(u32, ExitKind)> = exits.iter().map(|exit| (exit.line, exit.kind)).collect();
        // The break written directly in the branch leaves it.
        assert_eq!(
            found,
            [
                (1, ExitKind::Break),
                (5, ExitKind::Return),
                (6, ExitKind::Throw)
            ]
        );
    }

    // What the flow readers give in the richer mode.

    fn read(format: Format, path: &str, source: &str) -> Vec<(Flow, Vec<RawDecision>)> {
        decisions(format, path, source)
    }

    /// The decisions of the first function with a name.
    fn function(format: Format, path: &str, source: &str) -> Vec<RawDecision> {
        read(format, path, source)
            .into_iter()
            .find(|(flow, _)| !flow.top_level && !flow.anonymous)
            .unwrap_or_else(|| panic!("no function in {source}"))
            .1
    }

    /// The code of a condition as the answer shows it: what its strings hold is not code.
    fn code_of(condition: &RawCondition) -> String {
        condition
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                Piece::Code(code) => Some(code.as_str()),
                Piece::Literal(_) => None,
            })
            .collect()
    }

    fn texts(condition: &RawCondition) -> String {
        condition
            .pieces
            .iter()
            .map(|piece| match piece {
                Piece::Code(code) => code.clone(),
                Piece::Literal(text) => format!("\u{ab}{text}\u{bb}"),
            })
            .collect()
    }

    /// The lines and depths of the Branch steps, in preorder.
    fn walk(steps: &[Step], depth: usize, found: &mut Vec<(u32, usize)>) {
        for step in steps {
            match step {
                Step::Branch { line, arms, .. } => {
                    found.push((*line, depth));
                    for arm in arms {
                        walk(&arm.steps, depth + 1, found);
                    }
                }
                Step::Loop { steps, .. } => walk(steps, depth, found),
                Step::Try {
                    steps,
                    handlers,
                    finally,
                    ..
                } => {
                    walk(steps, depth, found);
                    for handler in handlers {
                        walk(&handler.steps, depth, found);
                    }
                    walk(finally, depth, found);
                }
                _ => {}
            }
        }
    }

    /// Every flow of the file gives its decisions in the order and at the
    /// depth of its Branch steps. Returns the decisions of the flows.
    fn in_order(format: Format, path: &str, source: &str) -> Vec<Vec<RawDecision>> {
        let flows = read(format, path, source);
        assert!(!flows.is_empty(), "no flow in {source}");
        flows
            .into_iter()
            .map(|(flow, raws)| {
                let mut expected = Vec::new();
                walk(&flow.steps, 0, &mut expected);
                let found: Vec<(u32, usize)> =
                    raws.iter().map(|raw| (raw.line, raw.depth)).collect();
                assert_eq!(found, expected, "flow at line {} of {source}", flow.line);
                raws
            })
            .collect()
    }

    const PYTHON: &str = r#"def price(status, items):
    if status == "A":
        self.total = 0
        log(status)
        return 1
    elif status == "B":
        pass
    else:
        pass
"#;

    #[test]
    fn python_gives_an_if_with_its_branches_reads_assigns_calls_and_exits() {
        let found = function(Format::Python, "a.py", PYTHON);
        assert_eq!(found.len(), 1);
        let decision = &found[0];
        assert_eq!(decision.kind, DecisionKind::If);
        assert_eq!(decision.line, 2);
        assert_eq!(decision.depth, 0);
        assert!(decision.exhaustive);
        assert_eq!(decision.arms.len(), 3);
        let first = &decision.arms[0];
        assert_eq!(texts(&first.condition), "status == \u{ab}A\u{bb}");
        assert_eq!(first.condition.reads, ["status"]);
        assert_eq!(first.assigns, ["self.total"]);
        assert_eq!(first.calls, ["log"]);
        assert_eq!(
            first.exits,
            [Exit {
                line: 5,
                kind: ExitKind::Return,
                label: String::new()
            }]
        );
        assert_eq!(
            texts(&decision.arms[1].condition),
            "status == \u{ab}B\u{bb}"
        );
        assert_eq!(texts(&decision.arms[2].condition), "else");
        assert!(decision.arms[2].condition.reads.is_empty());
    }

    #[test]
    fn python_gives_a_match_with_the_names_its_subject_reads() {
        let found = function(
            Format::Python,
            "a.py",
            "def route(cmd):\n    match cmd.kind:\n        case \"go\":\n            run()\n        case _:\n            stop()\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::Match);
        let subject = found[0].subject.as_ref().unwrap();
        assert_eq!(subject.reads, ["cmd.kind"]);
        assert_eq!(found[0].arms.len(), 2);
        assert_eq!(found[0].arms[0].calls, ["run"]);
        // A case reads no names.
        assert!(found[0].arms[0].condition.reads.is_empty());
        assert!(found[0].exhaustive);
    }

    #[test]
    fn javascript_gives_a_switch_with_a_default() {
        let found = function(
            Format::JavaScript,
            "a.js",
            "function f(x) {\n  switch (x) {\n    case 'a':\n      go();\n      break;\n    default:\n      stop();\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::Switch);
        assert!(found[0].exhaustive);
        assert_eq!(found[0].subject.as_ref().unwrap().reads, ["x"]);
        assert_eq!(found[0].arms.len(), 2);
        assert_eq!(texts(&found[0].arms[0].condition), "case \u{ab}a\u{bb}");
        assert_eq!(found[0].arms[0].calls, ["go"]);
        assert_eq!(found[0].arms[1].calls, ["stop"]);
        // The break of a case ends the case: it is not what the case does
        // beyond it, but it is a way out written directly in the branch.
    }

    #[test]
    fn typescript_gives_an_if_inside_a_method() {
        let found = function(
            Format::TypeScript,
            "a.ts",
            "class A {\n  run(n: number) {\n    if (n > 1) {\n      this.n = 2;\n    }\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::If);
        assert_eq!(found[0].arms[0].condition.reads, ["n"]);
        assert_eq!(found[0].arms[0].assigns, ["this.n"]);
        assert!(!found[0].exhaustive);
    }

    #[test]
    fn go_reads_the_condition_and_not_the_initializer_of_an_if() {
        let found = function(
            Format::Go,
            "a.go",
            "package a\n\nfunc f(a int) {\n\tif err := g(); err != nil {\n\t\treturn\n\t}\n\tswitch a {\n\tcase 1:\n\t\th()\n\tdefault:\n\t\tk()\n\t}\n}\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, DecisionKind::If);
        assert_eq!(found[0].arms[0].condition.reads, ["err"]);
        assert_eq!(found[1].kind, DecisionKind::Switch);
        assert_eq!(found[1].subject.as_ref().unwrap().reads, ["a"]);
        assert!(found[1].exhaustive);
        // A case names nothing it reads when the switch has a subject.
        assert!(found[1].arms[0].condition.reads.is_empty());
    }

    #[test]
    fn go_reads_each_case_of_a_switch_that_looks_at_nothing() {
        let found = function(
            Format::Go,
            "a.go",
            "package a\n\nfunc f(amount, limit int) {\n\tswitch {\n\tcase amount > limit:\n\t\ta()\n\tcase amount < 0:\n\t\tb()\n\t}\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].subject.is_none());
        assert_eq!(found[0].arms[0].condition.reads, ["amount", "limit"]);
        assert_eq!(found[0].arms[1].condition.reads, ["amount"]);
    }

    #[test]
    fn a_go_select_is_no_decision_but_an_if_inside_it_is_listed_at_depth_zero() {
        let found = function(
            Format::Go,
            "a.go",
            "package a\n\nfunc w(ch chan int, ok bool) {\n\tselect {\n\tcase m := <-ch:\n\t\tif ok {\n\t\t\tuse(m)\n\t\t}\n\t}\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::If);
        assert_eq!(found[0].depth, 0);
        assert_eq!(found[0].line, 6);
    }

    #[test]
    fn java_reads_the_receiver_and_the_arguments_of_a_call_but_not_what_is_called() {
        let found = function(
            Format::Java,
            "A.java",
            "class A {\n  double rate;\n  void f(Order order, int limit) {\n    if (order.getTotal() > limit) {\n      this.rate = 2;\n    }\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].arms[0].condition.reads, ["order", "limit"]);
        assert_eq!(found[0].arms[0].assigns, ["this.rate"]);
    }

    #[test]
    fn java_gives_what_a_switch_rule_assigns() {
        let found = function(
            Format::Java,
            "A.java",
            "class A {\n  double rate;\n  void g(int k) {\n    switch (k) {\n      case 1 -> this.rate = 2;\n      default -> this.rate = 3;\n    }\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::Switch);
        assert_eq!(found[0].arms[0].assigns, ["this.rate"]);
        assert_eq!(found[0].arms[1].assigns, ["this.rate"]);
    }

    #[test]
    fn csharp_gives_a_switch_expression_and_reads_what_an_is_pattern_looks_at() {
        let found = function(
            Format::CSharp,
            "A.cs",
            "class A {\n  string F(int k) {\n    var r = k switch {\n      1 => \"a\",\n      _ => \"b\"\n    };\n    return r;\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, DecisionKind::Switch);
        assert_eq!(found[0].subject.as_ref().unwrap().reads, ["k"]);
        let found = function(
            Format::CSharp,
            "A.cs",
            "class A {\n  void F(object x) {\n    if (x is Foo f) {\n      Go();\n    }\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].arms[0].condition.reads, ["x"]);
    }

    #[test]
    fn rust_gives_a_match_and_an_if_let_reads_the_value_and_not_the_pattern() {
        let found = function(
            Format::Rust,
            "a.rs",
            "fn f(opt: Option<i32>, kind: K) {\n    if let Some(x) = opt {\n        use_it(x);\n    }\n    match kind {\n        K::A => a(),\n        _ => b(),\n    }\n}\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, DecisionKind::If);
        assert_eq!(found[0].arms[0].condition.reads, ["opt"]);
        assert_eq!(found[1].kind, DecisionKind::Match);
        assert_eq!(found[1].subject.as_ref().unwrap().reads, ["kind"]);
        assert!(found[1].exhaustive);
    }

    #[test]
    fn no_string_leaves_through_a_name_that_is_read_or_assigned() {
        let python = function(
            Format::Python,
            "a.py",
            "def f(cfg, d):\n    if cfg[\"PLACEHOLDER\"].enabled == 1:\n        d[\"PLACEHOLDER\"].x = 1\n",
        );
        let javascript = function(
            Format::JavaScript,
            "a.js",
            "function f(cfg, d) {\n  if (cfg[\"PLACEHOLDER\"].enabled == 1) {\n    d[\"PLACEHOLDER\"].x = 1;\n  }\n}\n",
        );
        for found in [python, javascript] {
            assert_eq!(found.len(), 1);
            let arm = &found[0].arms[0];
            assert_eq!(arm.condition.reads, ["cfg"]);
            assert_eq!(arm.assigns, ["d"]);
            for name in arm.condition.reads.iter().chain(&arm.assigns) {
                assert!(!name.contains("PLACEHOLDER"));
            }
        }
    }

    #[test]
    fn a_string_after_a_verbatim_string_a_raw_string_or_a_regex_stays_hidden() {
        let cases = [
            (
                Format::CSharp,
                "A.cs",
                r##"class A {
  void F(string path, string user) {
    if (path == @"C:\temp\" || user == "PLACEHOLDERSEVEN") {
      Go();
    }
  }
}
"##,
                "PLACEHOLDERSEVEN",
            ),
            (
                Format::Rust,
                "a.rs",
                r##"fn f(s: &str) {
    if s == r#"a"b"# || s == "PLACEHOLDERRUST" {
        go();
    }
}
"##,
                "PLACEHOLDERRUST",
            ),
            (
                Format::JavaScript,
                "a.js",
                r##"function f(x, y) {
  if (/"/.test(x) && y === "PLACEHOLDERJS") {
    go();
  }
}
"##,
                "PLACEHOLDERJS",
            ),
        ];
        for (format, path, source, placeholder) in cases {
            let found = function(format, path, source);
            assert_eq!(found.len(), 1, "{path}");
            let condition = &found[0].arms[0].condition;
            assert!(
                !code_of(condition).contains(placeholder),
                "{path}: {}",
                code_of(condition)
            );
            assert!(
                condition
                    .pieces
                    .contains(&Piece::Literal(placeholder.to_string())),
                "{path}"
            );
        }
    }

    #[test]
    fn a_case_label_holding_a_regex_with_a_quote_keeps_its_string_out_of_the_text() {
        let found = function(
            Format::JavaScript,
            "a.js",
            "function f(k) {\n  switch (k) {\n    case /\"/:\n      a();\n      break;\n    case \"PLACEHOLDERCASE\":\n      b();\n      break;\n  }\n}\n",
        );
        assert_eq!(found.len(), 1);
        let arm = &found[0].arms[1].condition;
        assert!(
            !code_of(arm).contains("PLACEHOLDERCASE"),
            "{}",
            code_of(arm)
        );
        assert!(
            arm.pieces
                .contains(&Piece::Literal("PLACEHOLDERCASE".to_string()))
        );
    }

    // K6.4: the order of the decisions is the order of the Branch steps.

    #[test]
    fn python_gives_the_decisions_in_the_order_of_the_steps() {
        let flows = in_order(
            Format::Python,
            "a.py",
            "def f(a, b):\n    if a:\n        x()\n        if b:\n            y()\n    else:\n        z()\n",
        );
        let found = &flows[0];
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].depth, found[1].depth), (0, 1));
        // The outer branch lists what the inner one calls too.
        assert_eq!(found[0].arms[0].calls, ["x", "y"]);
        assert_eq!(found[1].arms[0].calls, ["y"]);
    }

    #[test]
    fn python_gives_the_else_of_a_try_before_its_handlers() {
        let flows = in_order(
            Format::Python,
            "a.py",
            "def f(x):\n    try:\n        a()\n    except E:\n        if x:\n            b()\n    else:\n        if x:\n            c()\n",
        );
        let lines: Vec<u32> = flows[0].iter().map(|raw| raw.line).collect();
        assert_eq!(lines, [8, 5]);
    }

    #[test]
    fn the_other_languages_give_the_decisions_in_the_order_of_the_steps() {
        let javascript = in_order(
            Format::JavaScript,
            "a.js",
            "function f(a, b) {\n  if (a) {\n    x();\n    if (b) {\n      y();\n    }\n  } else {\n    z();\n  }\n}\n",
        );
        assert_eq!(javascript[0].len(), 2);
        in_order(
            Format::TypeScript,
            "a.ts",
            "function f(a: boolean, b: boolean) {\n  if (a) {\n    if (b) {\n      y();\n    }\n  } else if (b) {\n    z();\n  }\n}\n",
        );
        let go = in_order(
            Format::Go,
            "a.go",
            "package a\n\nfunc f(a, b bool) {\n\tif a {\n\t\tx()\n\t\tif b {\n\t\t\ty()\n\t\t}\n\t} else {\n\t\tz()\n\t}\n}\n",
        );
        assert_eq!(go[0].len(), 2);
        let java = in_order(
            Format::Java,
            "A.java",
            "class A {\n  void f(boolean a, boolean b, int k) {\n    if (a) {\n      x();\n      switch (k) {\n        case 1 -> y();\n        default -> z();\n      }\n    } else if (b) {\n      z();\n    }\n  }\n}\n",
        );
        // The if with its else if is one decision, the switch another.
        assert_eq!(java[0].len(), 2);
        let csharp = in_order(
            Format::CSharp,
            "A.cs",
            "class A {\n  void F(bool a, bool b) {\n    if (a) {\n      X();\n      if (b) {\n        Y();\n      }\n    } else {\n      Z();\n    }\n  }\n}\n",
        );
        assert_eq!(csharp[0].len(), 2);
        let rust = in_order(
            Format::Rust,
            "a.rs",
            "fn f(a: bool, b: bool) {\n    if a {\n        x();\n        if b {\n            y();\n        }\n    } else {\n        z();\n    }\n}\n",
        );
        assert_eq!(rust[0].len(), 2);
    }

    #[test]
    fn a_decision_inside_a_condition_comes_first_and_keeps_the_depth_of_its_sibling() {
        let flows = in_order(
            Format::Rust,
            "a.rs",
            "fn f(kind: K) {\n    if match kind {\n        K::A => true,\n        _ => false,\n    } {\n        go();\n    }\n}\n",
        );
        let found = &flows[0];
        let kinds: Vec<DecisionKind> = found.iter().map(|raw| raw.kind).collect();
        assert_eq!(kinds, [DecisionKind::Match, DecisionKind::If]);
        assert_eq!((found[0].depth, found[1].depth), (0, 0));
    }

    #[test]
    fn an_elif_whose_condition_holds_a_decision_is_in_the_order_of_the_steps() {
        let flows = in_order(
            Format::Rust,
            "a.rs",
            "fn f(a: bool, k: K) {\n    if a {\n        one();\n    } else if match k {\n        K::A => true,\n        _ => false,\n    } {\n        two();\n    }\n}\n",
        );
        let kinds: Vec<DecisionKind> = flows[0].iter().map(|raw| raw.kind).collect();
        // The if with its else if, and the match the else if holds.
        assert_eq!(kinds.len(), 2);
        assert!(kinds.contains(&DecisionKind::Match));
        assert!(kinds.contains(&DecisionKind::If));
    }

    #[test]
    fn a_format_whose_flow_is_not_read_gives_nothing() {
        assert!(read(Format::Bash, "a.sh", "if [ a ]; then b; fi\n").is_empty());
    }

    // COBOL.

    /// Fixed-format source: each line starts at the area A of column 8.
    fn fixed(lines: &[&str]) -> String {
        lines
            .iter()
            .map(|line| format!("       {line}\n"))
            .collect()
    }

    const HEAD: [&str; 4] = [
        "IDENTIFICATION DIVISION.",
        "PROGRAM-ID. PAYCALC.",
        "DATA DIVISION.",
        "WORKING-STORAGE SECTION.",
    ];

    fn program(declarations: &[&str], procedure: &[&str]) -> String {
        let mut lines: Vec<&str> = HEAD.to_vec();
        lines.extend_from_slice(declarations);
        lines.push("PROCEDURE DIVISION.");
        lines.extend_from_slice(procedure);
        fixed(&lines)
    }

    /// The decisions of the flow that starts at `line`.
    fn flow_at(source: &str, line: u32) -> Vec<RawDecision> {
        read(Format::Cobol, "PAYCALC.cbl", source)
            .into_iter()
            .find(|(flow, _)| flow.line == line)
            .unwrap_or_else(|| panic!("no flow at line {line}"))
            .1
    }

    const PAYCALC: [&str; 14] = [
        "100-MAIN.",
        "    IF WS-CODE = 'A'",
        "        MOVE 1 TO WS-RATE",
        "    ELSE",
        "        COMPUTE WS-RATE ROUNDED = WS-BASE * 2",
        "    END-IF",
        "    EVALUATE TRUE",
        "        WHEN WS-AMT > 100",
        "            SET WS-BIG TO TRUE",
        "            PERFORM 200-LOG",
        "        WHEN OTHER",
        "            GOBACK",
        "    END-EVALUATE.",
        "200-LOG.",
    ];

    fn paycalc() -> String {
        let mut procedure = PAYCALC.to_vec();
        procedure.push("    DISPLAY 'X'.");
        program(
            &["01  WS-CODE  PIC X.", "01  WS-RATE  PIC 9(3)."],
            &procedure,
        )
    }

    #[test]
    fn cobol_gives_an_if_and_an_evaluate_with_what_each_branch_does() {
        let source = paycalc();
        // 100-MAIN is the eighth line.
        let found = flow_at(&source, 8);
        assert_eq!(found.len(), 2);

        let first = &found[0];
        assert_eq!(first.kind, DecisionKind::If);
        assert_eq!(first.line, 9);
        assert_eq!(first.depth, 0);
        assert!(first.exhaustive);
        assert_eq!(texts(&first.arms[0].condition), "WS-CODE = \u{ab}A\u{bb}");
        assert_eq!(first.arms[0].condition.reads, ["WS-CODE"]);
        assert_eq!(first.arms[0].assigns, ["WS-RATE"]);
        assert_eq!(texts(&first.arms[1].condition), "else");
        assert_eq!(first.arms[1].assigns, ["WS-RATE"]);

        let second = &found[1];
        assert_eq!(second.kind, DecisionKind::Evaluate);
        assert_eq!(texts(second.subject.as_ref().unwrap()), "TRUE");
        assert!(second.subject.as_ref().unwrap().reads.is_empty());
        assert_eq!(second.arms[0].condition.reads, ["WS-AMT"]);
        assert_eq!(second.arms[0].assigns, ["WS-BIG"]);
        assert_eq!(second.arms[0].calls, ["PERFORM 200-LOG"]);
        assert_eq!(
            second.arms[1].exits,
            [Exit {
                line: 19,
                kind: ExitKind::Return,
                label: String::new()
            }]
        );
        assert!(second.exhaustive);
    }

    #[test]
    fn the_decisions_of_a_cobol_program_are_those_of_its_paragraphs_in_the_order_of_its_flow() {
        let source = program(
            &["01  WS-A PIC 9."],
            &[
                "100-A.",
                "    IF WS-A = 1 MOVE 1 TO WS-B END-IF.",
                "200-B.",
                "    IF WS-C = 2 MOVE 2 TO WS-D END-IF.",
            ],
        );
        let flows = in_order(Format::Cobol, "PAYCALC.cbl", &source);
        // The program, then the two paragraphs.
        let counts: Vec<usize> = flows.iter().map(Vec::len).collect();
        assert_eq!(counts, [2, 1, 1]);
        let program: Vec<u32> = flows[0].iter().map(|raw| raw.line).collect();
        assert_eq!(program, [flows[1][0].line, flows[2][0].line]);
    }

    #[test]
    fn the_flows_of_the_richer_mode_are_the_flows_of_the_scan() {
        let cobol = paycalc();
        let samples = [
            (Format::Cobol, "A.cbl", cobol.as_str()),
            (Format::Python, "a.py", PYTHON),
            (
                Format::Rust,
                "a.rs",
                "fn f(k: K) { match k { K::A => a(), _ => b() } }\n",
            ),
            (
                Format::Go,
                "a.go",
                "package a\nfunc f(a int) {\n\tswitch a {\n\tcase 1:\n\t\th()\n\t}\n}\n",
            ),
        ];
        for (format, path, source) in samples {
            let scanned = crate::syntax::analyse(format, path, source, &[]).flows;
            let richer: Vec<Flow> = read(format, path, source)
                .into_iter()
                .map(|(flow, _)| flow)
                .collect();
            assert_eq!(scanned, richer, "{path}");
        }
    }

    #[test]
    fn cobol_verbs_give_the_names_they_assign() {
        let source = program(
            &[],
            &[
                "100-MAIN.",
                "    IF WS-A = 1",
                "        ADD 1 TO WS-X",
                "        ADD WS-A WS-B GIVING WS-C",
                "        SUBTRACT WS-A FROM WS-D",
                "        DIVIDE WS-A BY WS-B GIVING WS-Q REMAINDER WS-R",
                "        MOVE WS-A TO WS-M1 WS-M2",
                "        INITIALIZE WS-REC",
                "    END-IF.",
            ],
        );
        let found = flow_at(&source, 6);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].arms[0].assigns,
            [
                "WS-X", "WS-C", "WS-D", "WS-Q", "WS-R", "WS-M1", "WS-M2", "WS-REC"
            ]
        );
    }

    #[test]
    fn a_reserved_word_after_a_name_ends_the_names_a_verb_assigns() {
        let source = program(
            &[],
            &[
                "100-MAIN.",
                "    IF WS-A = 1",
                "        INITIALIZE WS-REC REPLACING ALPHANUMERIC DATA BY SPACES",
                "        INITIALIZE WS-REC2 WITH FILLER",
                "    END-IF.",
            ],
        );
        let found = flow_at(&source, 6);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].arms[0].assigns, ["WS-REC", "WS-REC2"]);
    }

    #[test]
    fn a_move_or_a_set_inside_embedded_sql_is_no_assignment() {
        let source = program(
            &[],
            &[
                "100-MAIN.",
                "    IF WS-A = 1",
                "        EXEC SQL",
                "            UPDATE T SET X = :WS-X",
                "        END-EXEC",
                "        MOVE 1 TO WS-Z",
                "    END-IF.",
            ],
        );
        let found = flow_at(&source, 6);
        assert_eq!(found[0].arms[0].assigns, ["WS-Z"]);
    }

    #[test]
    fn cobol_reads_the_names_of_a_condition_and_not_its_words() {
        let source = program(
            &[],
            &[
                "100-MAIN.",
                "    IF WS-TAB(IDX) = 1 AND EIBRESP = DFHRESP(NORMAL)",
                "        AND FUNCTION UPPER-CASE(WS-NAME) = 'X'",
                "        AND WS-STR(WS-I:WS-N) NOT = SPACES",
                "        MOVE 1 TO WS-Z",
                "    END-IF.",
            ],
        );
        let found = flow_at(&source, 6);
        assert_eq!(
            found[0].arms[0].condition.reads,
            [
                "WS-TAB", "IDX", "EIBRESP", "WS-NAME", "WS-STR", "WS-I", "WS-N"
            ]
        );
    }

    #[test]
    fn a_cobol_phrase_and_a_search_are_no_decisions_but_what_they_hold_is_listed() {
        let source = program(
            &[],
            &[
                "100-MAIN.",
                "    READ CUST-FILE",
                "        AT END",
                "            IF WS-A = 1 MOVE 1 TO WS-B END-IF",
                "    END-READ.",
                "200-FIND.",
                "    IF WS-A = 1",
                "        SEARCH WS-T",
                "            AT END MOVE 0 TO WS-K",
                "            WHEN WS-K = 2",
                "                IF WS-B = 3 MOVE 1 TO WS-C END-IF",
                "        END-SEARCH",
                "    END-IF.",
            ],
        );
        let phrase = flow_at(&source, 6);
        assert_eq!(phrase.len(), 1);
        assert_eq!((phrase[0].kind, phrase[0].depth), (DecisionKind::If, 0));
        assert_eq!(phrase[0].line, 9);

        let search = flow_at(&source, 11);
        let found: Vec<(DecisionKind, usize)> =
            search.iter().map(|raw| (raw.kind, raw.depth)).collect();
        assert_eq!(found, [(DecisionKind::If, 0), (DecisionKind::If, 1)]);
    }

    const COPYBOOK: [&str; 2] = [
        "COPY CUSTREC REPLACING ==:P:== BY ==WS==.",
        "01  WS-LOCAL PIC X.",
    ];

    const TYPED: [&str; 4] = [
        "    05  WS-SUB PIC 9.",
        "        88  WS-SUB-ON VALUE 1.",
        "01  WS-TAB OCCURS 5 INDEXED BY WS-IX PIC X.",
        "FD  OUT-FILE.",
    ];

    const TESTED: [&str; 7] = [
        "100-MAIN.",
        "    IF WS-CUST-ID = 1 AND WS-LOCAL = 'A' AND WS-SUB-ON",
        "        AND SQLCODE = 0 AND EIBCALEN = 0 AND WS-TAB(WS-IX) = 'X'",
        "        MOVE 1 TO WS-LOCAL",
        "        MOVE 2 TO WS-CUST-NAME",
        "        MOVE 3 TO RETURN-CODE",
        "    END-IF.",
    ];

    fn with_copy(copy: &str) -> String {
        let mut declarations = vec![copy, COPYBOOK[1]];
        declarations.extend_from_slice(&TYPED);
        program(&declarations, &TESTED)
    }

    #[test]
    fn a_name_the_file_does_not_declare_is_as_written_when_a_copy_replaces() {
        let source = with_copy(COPYBOOK[0]);
        let found = flow_at(&source, 12);
        assert_eq!(found.len(), 1);
        // Declared names (levels 01, 05, 88, INDEXED BY, FD) and registers
        // are never there.
        assert_eq!(found[0].as_written, ["WS-CUST-ID", "WS-CUST-NAME"]);
    }

    #[test]
    fn a_plain_copy_gives_no_name_as_written() {
        let source = with_copy("COPY CUSTREC.");
        let found = flow_at(&source, 12);
        assert_eq!(found.len(), 1);
        assert!(found[0].as_written.is_empty());
    }
}
