//! What a source file declares, imports and calls, read from its syntax alone.
//!
//! Every format but SQL is parsed with tree-sitter; the grammars are compiled
//! into the executable. SQL is read by a scanner of its own (see [`sql`]),
//! because no grammar holds across the dialects an audit meets.
//!
//! Nothing here knows which calls leave the program: this module only names
//! what is called. A call is named by where its first identifier comes from,
//! so `rq.get(…)` after `import requests as rq` is `requests.get`. The names
//! are matched against the rule catalog elsewhere.

use serde::{Deserialize, Serialize};

use crate::discovery::Format;

mod bash;
mod cobol;
mod cobol_flow;
mod csharp;
pub(crate) mod decide;
mod engine;
pub(crate) mod flow;
mod go;
mod java;
mod javascript;
pub(crate) mod jcl;
mod powershell;
mod python;
mod rust;
pub(crate) mod sql;

/// Source files larger than this are not parsed.
pub(crate) const MAX_SOURCE_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Interface,
    Enum,
    Trait,
    /// A module, namespace or package.
    Module,
    Table,
    View,
    Procedure,
    Trigger,
    /// A COBOL program.
    Program,
    /// A section of the procedure division of a COBOL program.
    Section,
    /// A paragraph of a COBOL program.
    Paragraph,
}

impl SymbolKind {
    pub fn name(self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Class => "class",
            SymbolKind::Struct => "struct",
            SymbolKind::Interface => "interface",
            SymbolKind::Enum => "enum",
            SymbolKind::Trait => "trait",
            SymbolKind::Module => "module",
            SymbolKind::Table => "table",
            SymbolKind::View => "view",
            SymbolKind::Procedure => "procedure",
            SymbolKind::Trigger => "trigger",
            SymbolKind::Program => "program",
            SymbolKind::Section => "section",
            SymbolKind::Paragraph => "paragraph",
        }
    }
}

/// Something a file declares.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Declared {
    pub line: u32,
    /// The last line of the declaration; the first one when it is not known.
    pub end_line: u32,
    pub kind: SymbolKind,
    pub name: String,
    /// The type a function or a method belongs to.
    pub container: Option<String>,
    /// The types a class is declared to extend, named as the file names
    /// them.
    pub bases: Vec<String>,
    /// Whether the module exports it as its default: `export default`,
    /// `module.exports =`.
    pub default: bool,
}

impl SymbolKind {
    /// Something that holds methods.
    pub(crate) fn is_type(self) -> bool {
        matches!(
            self,
            SymbolKind::Class
                | SymbolKind::Struct
                | SymbolKind::Interface
                | SymbolKind::Enum
                | SymbolKind::Trait
        )
    }

    /// Something that can be called.
    pub(crate) fn is_callable(self) -> bool {
        matches!(
            self,
            SymbolKind::Function
                | SymbolKind::Method
                | SymbolKind::Procedure
                | SymbolKind::Trigger
                | SymbolKind::Program
                | SymbolKind::Section
                | SymbolKind::Paragraph
        )
    }
}

/// A module, package or file that a file imports.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Imported {
    pub line: u32,
    pub module: String,
    /// The import brings in types only (`import type { A } from 'm'`), so
    /// no code of the module is reached.
    pub type_only: bool,
}

/// Names a JavaScript or TypeScript module passes on from another module:
/// `export * from './b'`, `export { a, b as c } from './b'`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Reexported {
    pub module: String,
    /// Each name the module exports with the name it has in `module`;
    /// `None` for every name but the default one.
    pub names: Option<Vec<(String, String)>>,
}

/// The value of an argument, as far as the file itself tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// Written in full in the file.
    Text(String),
    /// Starts with this text; the rest is computed when the program runs.
    Prefix(String),
    /// Read from the environment variable or configuration key of this name.
    Environment(String),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Argument {
    /// Set for a keyword argument, a named parameter or a command option.
    pub name: Option<String>,
    pub value: Value,
    /// True when the value was followed through a constant of the file.
    pub inferred: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    pub line: u32,
    /// What is called, named from the import or the type it starts at.
    pub callee: String,
    /// True when the name was followed through a variable of the file.
    pub inferred: bool,
    pub arguments: Vec<Argument>,
    /// The names of the calls whose argument list holds this call, the
    /// innermost first: in `when(client.get(uri))`, `client.get` is
    /// enclosed by `when`. Only the parsers of tree-sitter fill it.
    pub enclosed_by: Vec<String>,
}

/// Something that may hand a function to a framework: a decorator, an
/// annotation or an attribute on a declaration, or a call that is passed a
/// string or a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hook {
    /// Where its arguments start: in a chain of calls written one per line,
    /// the line of this call and not the one the chain starts at.
    pub line: u32,
    /// For a call: the line the call itself is reported at.
    pub call: u32,
    /// The decorator, annotation, attribute or call, as the file names it.
    pub name: String,
    /// The strings written among its arguments, in order, each with the
    /// name of its argument when it has one.
    pub texts: Vec<(Option<String>, String)>,
    /// For a decorator, annotation or attribute: its arguments as written.
    pub written: String,
    /// For a call: the names passed as arguments, in order, each with the
    /// name of its argument when it has one.
    pub passed: Vec<(Option<String>, String)>,
    /// For a call: how many of its arguments are functions written in place.
    pub inline: usize,
    /// For a call: how many arguments it has.
    pub arguments: usize,
    /// For a call: where its arguments start and end in the file, in bytes.
    pub span: (usize, usize),
    /// For a decorator, annotation or attribute: the line of what it marks.
    pub marks: Option<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct Facts {
    pub symbols: Vec<Declared>,
    pub imports: Vec<Imported>,
    pub reexports: Vec<Reexported>,
    pub calls: Vec<Call>,
    pub hooks: Vec<Hook>,
    /// The line of the first statement that runs when the file is started
    /// as a program, in the languages where the syntax tells.
    pub starts: Option<u32>,
    /// The steps of each function, in the languages parsed with
    /// tree-sitter.
    pub flows: Vec<flow::Flow>,
    /// In the richer mode only (K6): the decisions of each flow, in the order of `flows`.
    pub decisions: Vec<Vec<decide::RawDecision>>,
    /// Namespaces whose members are usable without a prefix.
    pub wildcards: Vec<String>,
    /// Line of the first syntax error, when the file has any.
    pub error_line: Option<u32>,
    /// The tables and files each statement reads or writes (K5).
    pub accesses: Vec<crate::data::Seen>,
    /// The datasets the steps of a job give their programs by DD name.
    pub datasets: Vec<crate::data::Dataset>,
    /// Code of another language written in the file and run by it:
    /// `node <<EOF`, `python -c "…"`.
    pub embedded: Vec<Embedded>,
}

/// Code of another language written in a file, at its own lines: the lines
/// before it are empty, so what is read in it keeps the lines of the file.
#[derive(Debug, Clone)]
pub(crate) struct Embedded {
    pub format: Format,
    pub text: String,
}

impl Embedded {
    /// `code` written from line `first` of the file.
    pub(crate) fn at(format: Format, first: u32, code: &str) -> Embedded {
        let mut text = "\n".repeat(first.saturating_sub(1) as usize);
        text.push_str(code);
        Embedded { format, text }
    }
}

/// Reads the facts of one source file. `sql_patterns` are the keyword
/// sequences to report as calls in SQL, upper-case.
pub(crate) fn analyse(format: Format, path: &str, source: &str, sql_patterns: &[String]) -> Facts {
    let mut facts = match format {
        Format::Python => engine::analyse(&python::Python, source),
        Format::JavaScript => {
            engine::analyse(&javascript::JavaScript::for_path(path, false), source)
        }
        Format::TypeScript => {
            engine::analyse(&javascript::JavaScript::for_path(path, true), source)
        }
        Format::Go => {
            let mut facts = engine::analyse(&go::Go, source);
            let used = go::used_members(source, &facts.calls);
            facts.calls.extend(used);
            facts
        }
        Format::Java => engine::analyse(&java::Java, source),
        Format::CSharp => engine::analyse(&csharp::CSharp, source),
        Format::Rust => {
            let mut facts = engine::analyse(&rust::Rust, source);
            // The calls written among the arguments of a macro.
            if let Some((opened, lines, macros)) = rust::opened_macros(source) {
                let known = facts
                    .calls
                    .iter()
                    .map(|call| (call.line, call.callee.clone()))
                    .collect::<std::collections::HashSet<_>>();
                let inner = engine::analyse(&rust::Rust, &opened);
                facts.calls.extend(inner.calls.into_iter().filter(|call| {
                    lines.contains(&call.line)
                        && !known.contains(&(call.line, call.callee.clone()))
                        && !macros
                            .iter()
                            .any(|name| call.callee.rsplit("::").next() == Some(name.as_str()))
                }));
            }
            facts
        }
        Format::Bash => bash::analyse(source),
        Format::PowerShell => powershell::analyse(source),
        Format::Sql => sql::analyse(source, sql_patterns),
        Format::Cobol => cobol::analyse(source),
        Format::Jcl => jcl::analyse(source),
        Format::Csd => jcl::analyse_definitions(source),
    };
    facts.symbols.sort();
    facts.symbols.dedup();
    facts.imports.sort();
    facts.imports.dedup();
    facts.reexports.sort();
    facts.reexports.dedup();
    facts.wildcards.sort();
    facts.wildcards.dedup();
    facts
        .calls
        .sort_by(|left, right| (left.line, &left.callee).cmp(&(right.line, &right.callee)));
    facts
}

/// The flows of one source file with the decisions of each, read in the
/// richer mode of the flow readers (K6). Nothing for a format whose flow
/// is not read.
pub(crate) fn decisions(
    format: Format,
    path: &str,
    source: &str,
) -> Vec<(flow::Flow, Vec<decide::RawDecision>)> {
    let facts = match format {
        Format::Python => engine::analyse_with(&python::Python, source, true),
        Format::JavaScript => {
            engine::analyse_with(&javascript::JavaScript::for_path(path, false), source, true)
        }
        Format::TypeScript => {
            engine::analyse_with(&javascript::JavaScript::for_path(path, true), source, true)
        }
        Format::Go => engine::analyse_with(&go::Go, source, true),
        Format::Java => engine::analyse_with(&java::Java, source, true),
        Format::CSharp => engine::analyse_with(&csharp::CSharp, source, true),
        Format::Rust => engine::analyse_with(&rust::Rust, source, true),
        Format::Cobol => cobol::analyse_with(source, true),
        Format::Bash | Format::PowerShell | Format::Sql | Format::Jcl | Format::Csd => {
            return Vec::new();
        }
    };
    facts.flows.into_iter().zip(facts.decisions).collect()
}

/// One line per fact, for compact assertions in tests.
#[cfg(test)]
pub(crate) fn render(facts: &Facts) -> Vec<String> {
    let value = |argument: &Argument| {
        let text = match &argument.value {
            Value::Text(text) => format!("\"{text}\""),
            Value::Prefix(text) => format!("\"{text}\"…"),
            Value::Environment(name) => format!("env:{name}"),
            Value::Unknown => "?".to_string(),
        };
        let name = argument
            .name
            .as_ref()
            .map(|name| format!("{name}="))
            .unwrap_or_default();
        let inferred = if argument.inferred { "~" } else { "" };
        format!("{name}{inferred}{text}")
    };
    let mut lines = Vec::new();
    for symbol in &facts.symbols {
        lines.push(format!(
            "{} {} {}",
            symbol.line,
            symbol.kind.name(),
            symbol.name
        ));
    }
    for import in &facts.imports {
        let kind = if import.type_only {
            "import type"
        } else {
            "import"
        };
        lines.push(format!("{} {kind} {}", import.line, import.module));
    }
    for wildcard in &facts.wildcards {
        lines.push(format!("wildcard {wildcard}"));
    }
    for call in &facts.calls {
        let arguments = call.arguments.iter().map(value).collect::<Vec<_>>();
        let inferred = if call.inferred { "~" } else { "" };
        lines.push(format!(
            "{} call {inferred}{}({})",
            call.line,
            call.callee,
            arguments.join(", ")
        ));
    }
    if let Some(line) = facts.error_line {
        lines.push(format!("error at {line}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::external::Catalog;

    /// Compares the facts of a sample with the ones recorded next to it.
    /// Run the tests with `UPDATE_FACTS=1` to record them again after a
    /// change that is meant to alter them, and review the difference.
    fn check(name: &str, format: Format) {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/syntax");
        let source = std::fs::read_to_string(directory.join(name)).unwrap();
        let patterns = Catalog::builtin().sql_patterns();
        let mut facts = render(&analyse(format, name, &source, &patterns)).join("\n");
        facts.push('\n');
        let recorded = directory.join(format!("{name}.facts"));
        if std::env::var_os("UPDATE_FACTS").is_some() {
            std::fs::write(&recorded, &facts).unwrap();
        }
        assert_eq!(facts, std::fs::read_to_string(&recorded).unwrap(), "{name}");
    }

    #[test]
    fn python() {
        check("sample.py", Format::Python);
    }

    #[test]
    fn typescript() {
        check("sample.ts", Format::TypeScript);
    }

    #[test]
    fn go() {
        check("sample.go", Format::Go);
    }

    #[test]
    fn java() {
        check("Sample.java", Format::Java);
    }

    #[test]
    fn csharp() {
        check("Sample.cs", Format::CSharp);
    }

    #[test]
    fn rust() {
        check("sample.rs", Format::Rust);
    }

    #[test]
    fn bash() {
        check("sample.sh", Format::Bash);
    }

    #[test]
    fn powershell() {
        check("sample.ps1", Format::PowerShell);
    }

    #[test]
    fn sql() {
        check("sample.sql", Format::Sql);
    }

    #[test]
    fn cobol() {
        check("sample.cbl", Format::Cobol);
    }

    #[test]
    fn jcl() {
        check("sample.jcl", Format::Jcl);
    }

    #[test]
    fn cics_definitions() {
        check("sample.csd", Format::Csd);
    }

    /// The imports of a TypeScript source, as the render prints them.
    fn typescript_imports(source: &str) -> Vec<String> {
        let facts = analyse(Format::TypeScript, "a.ts", source, &[]);
        render(&facts)
            .into_iter()
            .filter(|line| line.contains(" import"))
            .collect()
    }

    #[test]
    fn type_only_imports_are_marked() {
        for source in [
            "import type {X} from 'm';",
            "import type X from 'm';",
            "import type * as N from 'm';",
            "import {type A, type B} from 'm';",
        ] {
            assert_eq!(typescript_imports(source), ["1 import type m"], "{source}");
        }
        for source in [
            "import X, {type Y} from 'm';",
            "import {type A, b} from 'm';",
            "import 'm';",
            "import {} from 'm';",
            "import * as N from 'm';",
        ] {
            assert_eq!(typescript_imports(source), ["1 import m"], "{source}");
        }
    }

    #[test]
    fn a_type_only_import_still_brings_its_names() {
        let facts = analyse(
            Format::TypeScript,
            "a.ts",
            "import type {X} from 'm';\nnew X();\n",
            &[],
        );
        assert!(facts.calls.iter().any(|call| call.callee == "m.X"));
    }

    /// The names of the calls enclosing each URI construction of a Java file.
    fn enclosing(imports: &str, body: &str) -> Vec<Vec<String>> {
        let source = format!("{imports}\nclass T {{ void f() {{ {body} }} }}\n");
        let facts = analyse(Format::Java, "T.java", &source, &[]);
        facts
            .calls
            .iter()
            .filter(|call| call.callee.ends_with("URI"))
            .map(|call| call.enclosed_by.clone())
            .collect()
    }

    #[test]
    fn a_call_knows_the_calls_whose_arguments_enclose_it() {
        let wildcard = "import static org.mockito.Mockito.*;";
        assert_eq!(
            enclosing(wildcard, "when(client.get(new URI(\"x\")));"),
            vec![vec!["client.get".to_string(), "when".to_string()]]
        );
        assert_eq!(
            enclosing(wildcard, "verify(m).get(new URI(\"x\"));"),
            vec![vec!["verify().get".to_string()]]
        );
        assert_eq!(
            enclosing(wildcard, "URI u = new URI(\"x\"); when(m).thenReturn(u);"),
            vec![Vec::<String>::new()]
        );
        assert_eq!(
            enclosing(
                "import static org.mockito.Mockito.verify;",
                "verify(m).get(new URI(\"x\"));"
            ),
            vec![vec!["org.mockito.Mockito.verify().get".to_string()]]
        );
    }

    #[test]
    fn a_file_with_a_syntax_error_still_gives_what_is_readable() {
        let facts = analyse(
            Format::Python,
            "broken.py",
            "import requests\ndef f(:\n    pass\nrequests.get('https://a.example/')\n",
            &[],
        );
        assert_eq!(facts.error_line, Some(2));
        assert!(facts.calls.iter().any(|call| call.callee == "requests.get"));
    }

    #[test]
    fn a_java_method_called_bare_is_not_the_type_a_variable_of_its_name_holds() {
        let source = "import java.net.URL;\nimport static java.util.Objects.requireNonNull;\nclass T {\n  URL url() { URL url = loader.getResource(name); return url; }\n  Object a() { return Resources.asByteSource(url()); }\n  Object b(Object o) { return requireNonNull(o); }\n}\n";
        let facts = analyse(Format::Java, "T.java", source, &[]);
        let callees: Vec<_> = facts
            .calls
            .iter()
            .map(|call| call.callee.as_str())
            .collect();
        assert!(callees.contains(&"url"), "{callees:?}");
        assert!(!callees.contains(&"java.net.URL"), "{callees:?}");
        // A name an import brings in is still followed.
        assert!(
            callees.contains(&"java.util.Objects.requireNonNull"),
            "{callees:?}"
        );
    }

    #[test]
    fn powershell_commands_refused_while_their_parameters_are_bound_never_run() {
        let source = "{ Test-Connection $h -BufferSize -1 } |\n    Should -Throw -ErrorId \"ParameterArgumentValidationError,X\"\n{ Start-Job -PSVersion 2.0 } | Should -Throw -ErrorId 'ParameterBindingFailed,X'\n{ Invoke-WebRequest $u } | Should -Throw -ErrorId 'WebCmdletWebResponseException,X'\n{ Invoke-WebRequest $u; Test-Connection $h -Count -1 } | Should -Throw -ErrorId 'ParameterArgumentValidationError'\nIt 'x' { Test-Connection $h -Count -1 }\n{ Invoke-RestMethod @params } | Should -Throw -ErrorId \"WebCmdletAllowUnencryptedAuthenticationRequiredException,X\"\n{ Invoke-RestMethod -Uri $u -Token $t } | Should -Throw -ErrorId 'WebCmdletAuthenticationConflictException,X'\n";
        let facts = analyse(Format::PowerShell, "a.Tests.ps1", source, &[]);
        let calls: Vec<_> = facts
            .calls
            .iter()
            .filter(|call| call.callee != "should" && call.callee != "it")
            .map(|call| (call.line, call.callee.as_str()))
            .collect();
        assert_eq!(
            calls,
            [
                (4, "invoke-webrequest"),
                (5, "invoke-webrequest"),
                (5, "test-connection"),
                (6, "test-connection"),
            ]
        );
    }

    #[test]
    fn an_sql_option_set_to_a_word_is_an_argument() {
        let facts = analyse(
            Format::Sql,
            "s.sql",
            "CREATE SUBSCRIPTION s CONNECTION 'host=db' PUBLICATION p WITH (connect = false, slot_name = NONE);\n",
            &["CREATE SUBSCRIPTION".to_string()],
        );
        let call = &facts.calls[0];
        let arguments: Vec<_> = call
            .arguments
            .iter()
            .map(|argument| match &argument.value {
                Value::Text(text) => format!("{}={text}", argument.name.as_deref().unwrap_or("")),
                _ => String::new(),
            })
            .collect();
        assert_eq!(
            arguments,
            ["connection=host=db", "connect=false", "slot_name=none"]
        );
    }

    #[test]
    fn a_bare_whatif_switch_is_given_as_true() {
        let facts = analyse(
            Format::PowerShell,
            "a.ps1",
            "Restart-Computer -ComputerName srv -WhatIf\n",
            &[],
        );
        let call = &facts.calls[0];
        assert!(
            call.arguments
                .iter()
                .any(|argument| argument.name.as_deref() == Some("whatif")
                    && matches!(&argument.value, Value::Text(text) if text == "$true"))
        );
    }
}
