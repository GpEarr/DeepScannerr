//! The precise level of the call graph for T-SQL: the SQL files read by
//! ScriptDom, the T-SQL parser of Microsoft, run on a .NET SDK. Tests skip
//! themselves when the machine has no SDK, or no ScriptDom among the
//! packages of NuGet.

use std::fs;
use std::path::{Path, PathBuf};

use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::dotnet_installation;
use deepscannerr_core::{CallLevel, Scan, doctor, scan_at_level};

const SAVE: &str = "\
CREATE PROCEDURE dbo.SaveOrder
    @id INT
AS
BEGIN
    EXEC dbo.LogIt @id;
    EXEC ('EXEC dbo.Audit 1');
    EXEC sp_executesql N'EXEC dbo.Audit @x', N'@x INT', @x = 2;
    SELECT dbo.Total(@id) FROM dbo.Lines(@id);
END
GO
CREATE PROCEDURE dbo.LogIt @id INT AS
    INSERT INTO dbo.Log VALUES (@id);
GO
";

const OTHERS: &str = "\
CREATE PROCEDURE dbo.Audit @x INT AS SELECT 1;
GO
CREATE FUNCTION dbo.Total (@id INT) RETURNS INT AS BEGIN RETURN 1 END
GO
CREATE FUNCTION dbo.Lines (@id INT) RETURNS TABLE AS RETURN (SELECT 1 AS a)
GO
";

// Not T-SQL: PostgreSQL.
const POSTGRES: &str = "\
CREATE FUNCTION dbo.later() RETURNS void AS $$ BEGIN PERFORM 1; END $$ LANGUAGE plpgsql;
CREATE PROCEDURE dbo.run() AS $$ BEGIN CALL dbo.later(); END $$ LANGUAGE plpgsql;
";

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn precise() -> CallLevel {
    CallLevel::Precise {
        programs: doctor::program_directories(),
        java_home: None,
        dotnet_root: doctor::dotnet_root(),
        typescript: None,
        mypy: None,
    }
}

fn have_sdk() -> bool {
    let found = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no .NET SDK, 6 or later, in DOTNET_ROOT or PATH");
    }
    found
}

/// The global packages folder of NuGet, when it has ScriptDom.
fn nuget_with_scriptdom() -> Option<PathBuf> {
    let nuget = Caches::from_environment().nuget_packages?;
    let found = fs::read_dir(nuget.join("microsoft.sqlserver.transactsql.scriptdom"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|version| version.path().join("lib").is_dir());
    if !found {
        eprintln!("skipped: no microsoft.sqlserver.transactsql.scriptdom in the NuGet folder");
    }
    found.then_some(nuget)
}

fn scan(root: &Path, nuget: Option<PathBuf>) -> Scan {
    let caches = Caches {
        nuget_packages: nuget,
        ..Caches::none()
    };
    scan_at_level(root, &caches, &Catalog::builtin(), None, &precise())
        .unwrap()
        .0
}

/// `5 DBO.LOGIT (db/save.sql:11) exact compiler`.
fn from(scan: &Scan, caller: &str) -> Vec<String> {
    scan.calls
        .iter()
        .filter(|edge| edge.caller.as_deref() == Some(caller))
        .map(|edge| {
            format!(
                "{} {} ({}:{}) {} {}",
                edge.line,
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name(),
                edge.resolved_by.name()
            )
        })
        .collect()
}

fn precise_warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .filter(|warning| warning.starts_with("precise call graph"))
        .collect()
}

#[test]
fn the_tsql_parser_links_the_calls_of_dynamic_sql_and_of_table_functions() {
    if !have_sdk() {
        return;
    }
    let Some(nuget) = nuget_with_scriptdom() else {
        return;
    };
    let dir = folder(&[
        ("db/save.sql", SAVE),
        ("db/others.sql", OTHERS),
        ("pg/run.sql", POSTGRES),
    ]);
    let scan = scan(dir.path(), Some(nuget));
    // The text of `EXEC (...)` and of `sp_executesql` is read too, and a
    // function that returns a table, which the syntax does not tell.
    assert_eq!(
        from(&scan, "DBO.SAVEORDER"),
        [
            "5 DBO.LOGIT (db/save.sql:11) exact compiler",
            "6 DBO.AUDIT (db/others.sql:1) exact compiler",
            "8 DBO.LINES (db/others.sql:5) exact compiler",
            "8 DBO.TOTAL (db/others.sql:3) exact compiler",
        ]
    );
    // PostgreSQL is not T-SQL: its calls keep the links read from the
    // syntax.
    assert_eq!(
        from(&scan, "DBO.RUN"),
        ["2 DBO.LATER (pg/run.sql:1) exact syntax"]
    );
    let precise = scan.precise.as_ref().unwrap();
    assert_eq!(precise.languages, ["sql"]);
    assert!(
        precise.toolchains[0]
            .version
            .as_deref()
            .is_some_and(|version| version.starts_with("ScriptDom ")),
        "{:?}",
        precise.toolchains
    );
    assert_eq!(precise.modules[0].packages, 3);
    assert_eq!(precise.modules[0].failed_packages, ["pg/run.sql"]);
    assert_eq!(precise.toolchains[0].edges, 4);
    let warnings = precise_warnings(&scan);
    assert!(
        warnings.iter().any(|warning| warning.contains(
            "1 of 3 SQL files are not T-SQL the parser of Microsoft can read, the first \
             pg/run.sql (line 1:"
        )),
        "{warnings:?}"
    );
}

#[test]
fn without_scriptdom_the_calls_keep_the_links_read_from_the_syntax() {
    if !have_sdk() {
        return;
    }
    let dir = folder(&[("db/save.sql", SAVE), ("db/others.sql", OTHERS)]);
    let scan = scan(dir.path(), None);
    assert!(
        scan.calls
            .iter()
            .all(|edge| edge.resolved_by.name() == "syntax"),
        "{:?}",
        from(&scan, "DBO.SAVEORDER")
    );
    let warnings = precise_warnings(&scan);
    assert!(
        warnings.iter().any(|warning| warning.contains(
            "the T-SQL parser of Microsoft needs the NuGet package \
             microsoft.sqlserver.transactsql.scriptdom, for .NET"
        ) && warning
            .contains("which is not in the global packages folder of NuGet")
            && warning.ends_with("SQL calls are linked from the syntax only")),
        "{warnings:?}"
    );
}
