//! The flow of a function: what it does in order, with its branches, loops
//! and error handlers, and the functions of the project it goes into.
//!
//! The steps of each function are read from its syntax (see
//! [`crate::syntax::flow`]); here each call is given the function of the
//! project it reaches, by the rules of the call graph, and a flow is written
//! out as an outline or as a Mermaid flowchart.
//!
//! A flow shows what the code says and no more: a function passed to
//! another and called later is shown where it is written, and what a call
//! does inside a library is not shown at all.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use serde::Serialize;

use crate::Scan;
use crate::calls::{Certainty, Resolver, relative, without_extension};
use crate::external::ExternalCall;
use crate::precise::{ReadFunctions, SettledFunctions};
use crate::syntax::flow::Flow;
pub use crate::syntax::flow::{Arm, ExitKind, Step};

/// How far a flow follows the calls into other functions when the question
/// does not say.
pub const DEFAULT_DEPTH: usize = 1;

/// The deepest a flow follows the calls.
pub const MAX_DEPTH: usize = 5;

/// A function of the project that a call of a flow reaches.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Reach {
    /// The call, as the flow names it.
    pub callee: String,
    pub function: String,
    pub file: String,
    pub line: u32,
    pub certainty: Certainty,
}

/// The steps of one function of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FunctionFlow {
    pub file: String,
    /// The line the function is declared at. For a function written where
    /// it is passed, the line of the call that takes it; for the code of a
    /// file outside any function, the line it starts to run at.
    pub line: u32,
    /// The last line of the function.
    pub end_line: u32,
    /// The function, with its type when it has one; `None` for a function
    /// without a name and for the code outside any function.
    pub function: Option<String>,
    /// True for the code of a file outside any function.
    pub top_level: bool,
    pub steps: Vec<Step>,
    /// The functions of the project its calls reach, sorted by call.
    pub reaches: Vec<Reach>,
}

/// The calls of some steps, each with the line it is written at.
fn calls<'s>(steps: &'s [Step], found: &mut Vec<(&'s str, u32)>) {
    for step in steps {
        match step {
            Step::Call { callee, line, .. } => found.push((callee, *line)),
            Step::Branch { arms, .. } => {
                for arm in arms {
                    calls(&arm.steps, found);
                }
            }
            Step::Loop { steps, .. } => calls(steps, found),
            Step::Try {
                steps,
                handlers,
                finally,
                ..
            } => {
                calls(steps, found);
                for handler in handlers {
                    calls(&handler.steps, found);
                }
                calls(finally, found);
            }
            Step::Exit { .. } => {}
        }
    }
}

/// Gives the calls of every flow the functions of the project they reach.
/// The result is sorted by file and line.
pub(crate) fn resolve(files: &[(String, Vec<Flow>)], resolver: &Resolver) -> Vec<FunctionFlow> {
    let mut flows = Vec::new();
    for (file, found) in files {
        for flow in found {
            let function = (!flow.anonymous)
                .then(|| resolver.declared_at(file, flow.line))
                .flatten();
            let caller = function.map(|function| function.line);
            let mut written = Vec::new();
            calls(&flow.steps, &mut written);
            let mut called: Vec<&str> = written.into_iter().map(|(callee, _)| callee).collect();
            called.sort_unstable();
            called.dedup();
            let mut reaches = Vec::new();
            for callee in called {
                for (target, certainty) in resolver.reached(file, caller, callee) {
                    reaches.push(Reach {
                        callee: callee.to_string(),
                        function: resolver.qualified(target),
                        file: target.file.clone(),
                        line: target.line,
                        certainty,
                    });
                }
            }
            reaches.sort();
            flows.push(FunctionFlow {
                file: file.clone(),
                line: flow.line,
                end_line: flow.end_line,
                function: function.map(|function| resolver.qualified(function)),
                top_level: flow.top_level,
                steps: flow.steps.clone(),
                reaches,
            });
        }
    }
    flows.sort_by(|left, right| {
        (&left.file, left.line, left.function.is_none()).cmp(&(
            &right.file,
            right.line,
            right.function.is_none(),
        ))
    });
    flows
}

/// Gives the flows of the functions a compiler read in full what it says
/// their calls reach. For a call whose name the types settle, that takes
/// the place of what the syntax suggested; for the others it is added.
/// Functions without a name and the code outside functions stay as they
/// are. A reach the syntax gave to a function the compiler did not read
/// (one left out by a build constraint, for instance) stays as well.
pub(crate) fn relink(flows: &mut [FunctionFlow], settled: &SettledFunctions, read: &ReadFunctions) {
    for flow in flows.iter_mut().filter(|flow| flow.function.is_some()) {
        let Some(function) = settled.get(&(flow.file.clone(), flow.line)) else {
            continue;
        };
        let mut written = Vec::new();
        calls(&flow.steps, &mut written);
        written.sort_unstable();
        written.dedup();
        let mut reaches = std::mem::take(&mut flow.reaches);
        // The name a call ends with is the function or the method called.
        let name = |callee: &str| {
            let last = callee.rsplit('.').next().unwrap_or(callee);
            last.trim_end_matches("()").to_string()
        };
        // The open names are the declared names of the functions the
        // scan linked, as the call graph matches them: a constructor is
        // open as `__init__`, whatever the class is called.
        reaches.retain(|reach| {
            function.open.contains(&name(&reach.callee))
                || function.open.contains(&name(&reach.function))
                || read.get(&(reach.file.clone(), reach.line)) != Some(&function.unit)
        });
        let alone = |line: u32| written.iter().filter(|(_, at)| *at == line).count() == 1;
        for (callee, line) in &written {
            let (callee, line) = (*callee, *line);
            let mut found: Vec<_> = function
                .reached
                .get(&(line, name(callee)))
                .into_iter()
                .flatten()
                .collect();
            // A JavaScript module called as a whole, its default export, is
            // written by the path of its file: what the compiler says the
            // call at that line reaches in that file.
            if found.is_empty()
                && callee.starts_with('.')
                && let Some(target) = relative(&flow.file, without_extension(callee))
            {
                found = function
                    .reached
                    .iter()
                    .filter(|((at, _), _)| *at == line)
                    .flat_map(|(_, reached)| reached)
                    .filter(|reached| {
                        let path = without_extension(&reached.file);
                        path == target || path.strip_suffix("/index") == Some(target.as_str())
                    })
                    .collect();
            }
            // `super()`, or a call written by another name than the compiler
            // gives: what it says the only call of the line reaches.
            if found.is_empty() && alone(line) {
                found = function
                    .reached
                    .iter()
                    .filter(|((at, _), _)| *at == line)
                    .flat_map(|(_, reached)| reached)
                    .collect();
            }
            for reached in found {
                let known = reaches.iter_mut().find(|reach| {
                    reach.callee == callee
                        && reach.file == reached.file
                        && reach.line == reached.line
                });
                match known {
                    Some(reach) => reach.certainty = reach.certainty.min(reached.certainty),
                    None => reaches.push(Reach {
                        callee: callee.to_string(),
                        function: reached.function.clone(),
                        file: reached.file.clone(),
                        line: reached.line,
                        certainty: reached.certainty,
                    }),
                }
            }
        }
        reaches.sort();
        flow.reaches = reaches;
    }
}

/// The flow of the function declared at a line of a file; of what runs
/// there, when no function with a name is declared at that line.
pub fn find<'s>(scan: &'s Scan, file: &str, line: u32) -> Option<&'s FunctionFlow> {
    let start = scan
        .flows
        .partition_point(|flow| (flow.file.as_str(), flow.line) < (file, line));
    scan.flows[start..]
        .iter()
        .take_while(|flow| flow.file == file && flow.line == line)
        .min_by_key(|flow| flow.function.is_none())
}

/// A flow written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    /// True when the flow was cut to stay within the size asked for.
    pub truncated: bool,
    /// How many functions of the project the text goes into, the first one
    /// included.
    pub functions: usize,
}

/// What both ways of writing a flow look up.
struct Context<'s> {
    scan: &'s Scan,
    /// The external calls by file and line.
    external: HashMap<(&'s str, u32), Vec<&'s ExternalCall>>,
}

impl<'s> Context<'s> {
    fn new(scan: &'s Scan) -> Context<'s> {
        let mut external: HashMap<(&str, u32), Vec<&ExternalCall>> = HashMap::new();
        for call in &scan.external_calls {
            external
                .entry((call.file.as_str(), call.line))
                .or_default()
                .push(call);
        }
        Context { scan, external }
    }

    /// What a call leaves the program for: `http https://api.example.com`.
    fn leaves(&self, flow: &FunctionFlow, line: u32, callee: &str) -> Option<String> {
        let call = self
            .external
            .get(&(flow.file.as_str(), line))?
            .iter()
            .find(|call| call.symbol == callee || call.symbol.starts_with(callee))?;
        Some(match &call.destination {
            Some(destination) => format!("{} {destination}", call.category.name()),
            None => call.category.name().to_string(),
        })
    }

    /// The functions a call reaches, the ones that rest on the name alone
    /// left out.
    fn reached<'f>(&self, flow: &'f FunctionFlow, callee: &str) -> Vec<&'f Reach> {
        flow.reaches
            .iter()
            .filter(|reach| reach.callee == callee && reach.certainty != Certainty::Possible)
            .collect()
    }

    fn title(flow: &FunctionFlow) -> String {
        match &flow.function {
            Some(function) => format!("{function} ({}:{})", flow.file, flow.line),
            None => format!("{}:{}", flow.file, flow.line),
        }
    }
}

fn exit_word(kind: ExitKind) -> &'static str {
    match kind {
        ExitKind::Return => "return",
        ExitKind::Throw => "throw",
        ExitKind::Break => "break",
        ExitKind::Continue => "continue",
    }
}

struct Outline<'s> {
    context: Context<'s>,
    text: String,
    max_bytes: usize,
    truncated: bool,
    /// The functions already written out, so that each is written once.
    shown: HashSet<(&'s str, u32)>,
    /// The functions being written, to stop at a function that calls itself.
    open: Vec<(&'s str, u32)>,
}

impl<'s> Outline<'s> {
    fn line(&mut self, indent: usize, text: &str) {
        if self.truncated {
            return;
        }
        if self.text.len() + indent * 2 + text.len() + 1 > self.max_bytes {
            self.truncated = true;
            return;
        }
        let _ = writeln!(self.text, "{}{text}", "  ".repeat(indent));
    }

    fn function(&mut self, flow: &'s FunctionFlow, indent: usize, depth: usize) {
        self.shown.insert((&flow.file, flow.line));
        self.open.push((&flow.file, flow.line));
        self.steps(flow, &flow.steps, indent, depth);
        self.open.pop();
    }

    fn steps(&mut self, flow: &'s FunctionFlow, steps: &'s [Step], indent: usize, depth: usize) {
        for step in steps {
            match step {
                Step::Call {
                    line,
                    callee,
                    propagates,
                } => self.call(flow, *line, callee, *propagates, indent, depth),
                Step::Branch { subject, arms, .. } => {
                    match subject.as_deref() {
                        Some("") => self.line(indent, "switch:"),
                        Some(subject) => self.line(indent, &format!("switch {subject}:")),
                        None => {}
                    }
                    for (position, arm) in arms.iter().enumerate() {
                        let header = match (subject, position, arm.label.as_str()) {
                            (Some(_), _, label) => format!("{label}:"),
                            (None, _, "else") => "else:".to_string(),
                            (None, 0, label) => format!("if {label}:"),
                            (None, _, label) => format!("else if {label}:"),
                        };
                        let inner = indent + usize::from(subject.is_some());
                        self.line(inner, &header);
                        self.steps(flow, &arm.steps, inner + 1, depth);
                    }
                }
                Step::Loop { label, steps, .. } => {
                    match label.as_str() {
                        "loop" => self.line(indent, "loop:"),
                        label => self.line(indent, &format!("loop {label}:")),
                    }
                    self.steps(flow, steps, indent + 1, depth);
                }
                Step::Try {
                    steps,
                    handlers,
                    finally,
                    ..
                } => {
                    self.line(indent, "try:");
                    self.steps(flow, steps, indent + 1, depth);
                    for handler in handlers {
                        match handler.label.as_str() {
                            "" => self.line(indent, "on error:"),
                            label => self.line(indent, &format!("on error {label}:")),
                        }
                        self.steps(flow, &handler.steps, indent + 1, depth);
                    }
                    if !finally.is_empty() {
                        self.line(indent, "finally:");
                        self.steps(flow, finally, indent + 1, depth);
                    }
                }
                Step::Exit { kind, label, .. } => match (kind, label.as_str()) {
                    (ExitKind::Throw, label) if !label.is_empty() => self.line(indent, label),
                    _ => self.line(indent, exit_word(*kind)),
                },
            }
        }
    }

    fn call(
        &mut self,
        flow: &'s FunctionFlow,
        line: u32,
        callee: &str,
        propagates: bool,
        indent: usize,
        depth: usize,
    ) {
        // A COBOL statement says itself what it does: `PERFORM`, `CALL`.
        let stated = ["PERFORM ", "CALL ", "EXEC ", "COPY "]
            .iter()
            .any(|verb| callee.starts_with(verb));
        let mut written = if stated {
            callee.to_string()
        } else {
            format!("call {callee}")
        };
        if propagates {
            written.push_str(" (returns its error)");
        }
        if let Some(leaves) = self.context.leaves(flow, line, callee) {
            let _ = write!(written, "  [leaves the program: {leaves}]");
        }
        let reached = self.context.reached(flow, callee);
        let target = match reached.as_slice() {
            [] => None,
            [only] => {
                let _ = write!(
                    written,
                    "  -> {} ({}:{})",
                    only.function, only.file, only.line
                );
                find(self.context.scan, &only.file, only.line)
            }
            several => {
                let names = several
                    .iter()
                    .map(|reach| format!("{} ({}:{})", reach.function, reach.file, reach.line))
                    .collect::<Vec<_>>();
                let _ = write!(written, "  -> one of: {}", names.join(", "));
                None
            }
        };
        let Some(target) = target else {
            self.line(indent, &written);
            return;
        };
        let key = (target.file.as_str(), target.line);
        if self.open.contains(&key) {
            written.push_str(" (calls itself: already being followed)");
        } else if self.shown.contains(&key) {
            written.push_str(" (shown above)");
        } else if depth > 0 && !target.steps.is_empty() {
            self.line(indent, &written);
            self.function(target, indent + 1, depth - 1);
            return;
        }
        self.line(indent, &written);
    }
}

/// A flow as an outline: one step a line, what is inside a branch, a loop
/// or a function indented under it. Calls are followed into the functions
/// of the project for `depth` levels; the text is cut at `max_bytes`.
pub fn outline(scan: &Scan, start: &FunctionFlow, depth: usize, max_bytes: usize) -> Written {
    let mut outline = Outline {
        context: Context::new(scan),
        text: String::new(),
        max_bytes,
        truncated: false,
        shown: HashSet::new(),
        open: Vec::new(),
    };
    outline.line(0, &Context::title(start));
    if start.steps.is_empty() {
        outline.line(1, "(no call, branch or loop)");
    }
    outline.function(start, 1, depth.min(MAX_DEPTH));
    Written {
        text: outline.text,
        truncated: outline.truncated,
        functions: outline.shown.len(),
    }
}

/// Edges waiting for the node that comes next: where each starts and what
/// it says.
type Open = Vec<(String, Option<String>)>;

/// Text inside a Mermaid label.
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        // Mermaid writes a character it would read as syntax by its code.
        match character {
            '"' => escaped.push_str("#quot;"),
            '<' => escaped.push_str("#lt;"),
            '>' => escaped.push_str("#gt;"),
            '&' => escaped.push_str("#amp;"),
            '#' => escaped.push_str("#35;"),
            '|' => escaped.push_str("#124;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// A loop that only a `break` ends: `loop`, `for {`, `while (true)`.
fn is_endless(label: &str) -> bool {
    matches!(
        label,
        "loop" | "for" | "for (;;)" | "while (true)" | "while true" | "while True" | "while 1"
    )
}

/// One function drawn as a subgraph.
struct Drawing<'c, 's> {
    chart: &'c mut Chart<'s>,
    flow: &'s FunctionFlow,
    lines: Vec<String>,
    end: String,
    depth: usize,
}

/// Where `break` and `continue` go.
#[derive(Default)]
struct Around {
    head: Option<String>,
    breaks: Open,
}

struct Chart<'s> {
    context: Context<'s>,
    nodes: usize,
    max_nodes: usize,
    truncated: bool,
    /// The functions drawn or waiting to be, each with the node it starts at.
    starts: BTreeMap<(&'s str, u32), String>,
    waiting: Vec<(&'s FunctionFlow, usize)>,
    /// The links from a call to the function it goes into.
    links: Vec<String>,
}

impl<'s> Chart<'s> {
    fn id(&mut self) -> String {
        self.nodes += 1;
        format!("n{}", self.nodes)
    }

    /// The node a function starts at; the function is drawn later.
    fn start_of(&mut self, flow: &'s FunctionFlow, depth: usize) -> String {
        if let Some(start) = self.starts.get(&(flow.file.as_str(), flow.line)) {
            return start.clone();
        }
        let start = self.id();
        self.starts.insert((&flow.file, flow.line), start.clone());
        self.waiting.push((flow, depth));
        start
    }
}

impl<'s> Drawing<'_, 's> {
    fn node(&mut self, open: &str, label: &str, close: &str) -> String {
        let id = self.chart.id();
        self.lines
            .push(format!("    {id}{open}\"{}\"{close}", escaped(label)));
        id
    }

    fn join(&mut self, open: &Open, to: &str) {
        for (from, label) in open {
            self.lines.push(match label {
                Some(label) => format!("    {from} -->|\"{}\"| {to}", escaped(label)),
                None => format!("    {from} --> {to}"),
            });
        }
    }

    fn sequence(&mut self, steps: &'s [Step], mut open: Open, around: &mut Around) -> Open {
        for step in steps {
            // Nothing leads here: what follows a return is not drawn.
            if open.is_empty() {
                break;
            }
            if self.chart.nodes >= self.chart.max_nodes {
                if !self.chart.truncated {
                    self.chart.truncated = true;
                    let more = self.node("[", "… cut here", "]");
                    self.join(&open, &more);
                }
                return Vec::new();
            }
            open = match step {
                Step::Call {
                    line,
                    callee,
                    propagates,
                } => self.call(*line, callee, *propagates, open),
                Step::Branch {
                    subject: None,
                    arms,
                    ..
                } => {
                    let mut out = Open::new();
                    for arm in arms {
                        if arm.label == "else" {
                            out.extend(self.sequence(
                                &arm.steps,
                                std::mem::take(&mut open),
                                around,
                            ));
                        } else {
                            let test = self.node("{", &arm.label, "}");
                            self.join(&open, &test);
                            let yes = vec![(test.clone(), Some("yes".to_string()))];
                            out.extend(self.sequence(&arm.steps, yes, around));
                            open = vec![(test, Some("no".to_string()))];
                        }
                    }
                    out.extend(open);
                    out
                }
                Step::Branch {
                    subject: Some(subject),
                    arms,
                    exhaustive,
                    ..
                } => {
                    let label = match subject.as_str() {
                        "" => "which case",
                        subject => subject,
                    };
                    let test = self.node("{", label, "}");
                    self.join(&open, &test);
                    let mut out = Open::new();
                    for arm in arms {
                        let case = vec![(test.clone(), Some(arm.label.clone()))];
                        out.extend(self.sequence(&arm.steps, case, around));
                    }
                    if !exhaustive {
                        out.push((test, Some("no case".to_string())));
                    }
                    out
                }
                Step::Loop { label, steps, .. } => {
                    let head = self.node("{{", label, "}}");
                    self.join(&open, &head);
                    let mut inside = Around {
                        head: Some(head.clone()),
                        breaks: Open::new(),
                    };
                    let each = vec![(head.clone(), Some("each time".to_string()))];
                    let back = self.sequence(steps, each, &mut inside);
                    self.join(&back, &head);
                    let mut out = inside.breaks;
                    if !is_endless(label) {
                        out.push((head, Some("done".to_string())));
                    }
                    out
                }
                Step::Try {
                    steps,
                    handlers,
                    finally,
                    ..
                } => {
                    let tried = self.node("[/", "try", "/]");
                    self.join(&open, &tried);
                    let mut out = self.sequence(steps, vec![(tried.clone(), None)], around);
                    for handler in handlers {
                        let label = match handler.label.as_str() {
                            "" => "on error",
                            label => label,
                        };
                        let caught = self.node("[/", label, "/]");
                        self.lines
                            .push(format!("    {tried} -.->|\"error\"| {caught}"));
                        out.extend(self.sequence(&handler.steps, vec![(caught, None)], around));
                    }
                    if finally.is_empty() {
                        out
                    } else {
                        self.sequence(finally, out, around)
                    }
                }
                Step::Exit { kind, label, .. } => {
                    match kind {
                        ExitKind::Return => {
                            let end = self.end.clone();
                            self.join(&open, &end);
                        }
                        ExitKind::Throw => {
                            let label = match label.as_str() {
                                "" => "throw",
                                label => label,
                            };
                            let thrown = self.node("([", label, "])");
                            self.join(&open, &thrown);
                        }
                        ExitKind::Break => around.breaks.extend(open),
                        ExitKind::Continue => {
                            if let Some(head) = around.head.clone() {
                                self.join(&open, &head);
                            }
                        }
                    }
                    Open::new()
                }
            };
        }
        open
    }

    fn call(&mut self, line: u32, callee: &str, propagates: bool, open: Open) -> Open {
        let mut label = callee.to_string();
        if propagates {
            label.push_str(" ?");
        }
        let leaves = self.chart.context.leaves(self.flow, line, callee);
        let reached = self.chart.context.reached(self.flow, callee);
        let target = match reached.as_slice() {
            [only] => find(self.chart.context.scan, &only.file, only.line),
            _ => None,
        };
        let node = match (&leaves, target) {
            (Some(leaves), _) => {
                let label = format!("{label} · {leaves}");
                self.node("[(", &label, ")]")
            }
            (None, Some(_)) => self.node("[[", &label, "]]"),
            (None, None) => self.node("[", &label, "]"),
        };
        self.join(&open, &node);
        if let Some(target) = target {
            let key = (target.file.as_str(), target.line);
            let known = self.chart.starts.contains_key(&key);
            if known || (self.depth > 0 && !target.steps.is_empty()) {
                let start = self.chart.start_of(target, self.depth.saturating_sub(1));
                self.chart.links.push(format!("  {node} -.-> {start}"));
            }
        }
        vec![(node, None)]
    }
}

/// A flow as a Mermaid flowchart: one subgraph for each function of the
/// project it goes into, for `depth` levels of calls. Drawing stops at
/// `max_nodes` nodes.
pub fn mermaid(scan: &Scan, start: &FunctionFlow, depth: usize, max_nodes: usize) -> Written {
    let mut chart = Chart {
        context: Context::new(scan),
        nodes: 0,
        max_nodes,
        truncated: false,
        starts: BTreeMap::new(),
        waiting: Vec::new(),
        links: Vec::new(),
    };
    chart.start_of(start, depth.min(MAX_DEPTH));
    let mut text = String::from("flowchart TD\n");
    let mut functions = 0;
    while !chart.waiting.is_empty() {
        let (flow, depth) = chart.waiting.remove(0);
        if chart.nodes >= chart.max_nodes {
            chart.truncated = true;
        }
        functions += 1;
        let begin = chart.starts[&(flow.file.as_str(), flow.line)].clone();
        let end = chart.id();
        let cut = chart.truncated;
        let mut drawing = Drawing {
            chart: &mut chart,
            flow,
            lines: Vec::new(),
            end: end.clone(),
            depth,
        };
        let mut around = Around::default();
        let open = if cut {
            vec![(begin.clone(), Some("not drawn".to_string()))]
        } else {
            drawing.sequence(&flow.steps, vec![(begin.clone(), None)], &mut around)
        };
        drawing.join(&open, &end);
        let lines = drawing.lines;
        let _ = writeln!(
            text,
            "  subgraph g{functions}[\"{}\"]",
            escaped(&Context::title(flow))
        );
        let _ = writeln!(text, "    {begin}([\"start\"])");
        for line in lines {
            let _ = writeln!(text, "{line}");
        }
        let _ = writeln!(text, "    {end}([\"end\"])");
        text.push_str("  end\n");
    }
    for link in &chart.links {
        let _ = writeln!(text, "{link}");
    }
    Written {
        text,
        truncated: chart.truncated,
        functions,
    }
}
