use std::fs;
use std::path::Path;

use deepscannerr_core::external::{Catalog, Evidence, ExternalCall};
use deepscannerr_core::{Scan, report, scan, scan_using};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// One line per external call: where, what kind, what and where to.
fn lines(calls: &[ExternalCall]) -> Vec<String> {
    calls
        .iter()
        .map(|call| {
            format!(
                "{}:{} {} {} {} {} -> {} [{}]",
                call.file,
                call.line,
                call.category.name(),
                call.evidence.name(),
                call.origin.name(),
                call.symbol,
                call.destination.as_deref().unwrap_or("?"),
                call.destination_state.name(),
            )
        })
        .collect()
}

fn scanned(files: &[(&str, &str)]) -> Scan {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        write(dir.path(), path, content);
    }
    scan(dir.path()).unwrap()
}

#[test]
fn each_of_the_ten_formats_reports_its_external_calls() {
    let scan = scanned(&[
        (
            "app.py",
            "import requests\nrequests.get(\"https://py.example.com/a\")\n",
        ),
        (
            "app.js",
            "const axios = require('axios');\naxios.post(\"https://js.example.com/b\");\n",
        ),
        (
            "app.ts",
            "import { Client } from 'pg';\nnew Client({ connectionString: \"postgres://u:pw@ts.example.com/db\" });\n",
        ),
        (
            "main.go",
            "package main\nimport \"net/http\"\nfunc main() { http.Get(\"https://go.example.com/c\") }\n",
        ),
        (
            "App.java",
            "import java.sql.DriverManager;\nclass App { void f() throws Exception {\n  DriverManager.getConnection(\"jdbc:mysql://java.example.com/db\");\n} }\n",
        ),
        (
            "App.cs",
            "using System.Net.Sockets;\nclass App { void F() {\n  var c = new TcpClient(\"cs.example.com\", 443);\n} }\n",
        ),
        (
            "main.rs",
            "use std::process::Command;\nfn main() {\n    Command::new(\"rsync\").spawn();\n}\n",
        ),
        (
            "run.sh",
            "#!/bin/sh\nscp build.tgz deploy@sh.example.com:/srv/\n",
        ),
        (
            "run.ps1",
            "Send-MailMessage -SmtpServer \"ps.example.com\" -To \"a@b.c\"\n",
        ),
        (
            "run.sql",
            "EXEC sp_addlinkedserver @server = N'X', @datasrc = N'sql.example.com';\n",
        ),
    ]);

    assert_eq!(scan.warnings, []);
    assert_eq!(
        lines(&scan.external_calls),
        [
            "App.cs:3 socket call inferred TcpClient -> cs.example.com [resolved]",
            "App.java:3 database call extracted java.sql.DriverManager.getConnection -> jdbc:mysql://java.example.com/db [resolved]",
            "app.js:2 http call extracted axios.post -> https://js.example.com/b [resolved]",
            "app.py:2 http call extracted requests.get -> https://py.example.com/a [resolved]",
            "app.ts:2 database call extracted pg.Client -> postgres://u:***@ts.example.com/db [resolved]",
            "main.go:3 http call extracted net/http.Get -> https://go.example.com/c [resolved]",
            "main.rs:3 process call extracted std::process::Command::new -> rsync [resolved]",
            "run.ps1:1 mail call extracted send-mailmessage -> ps.example.com [resolved]",
            "run.sh:2 file_transfer call extracted scp -> deploy@sh.example.com:/srv/ [resolved]",
            "run.sql:1 database call extracted SP_ADDLINKEDSERVER -> sql.example.com [resolved]",
        ]
    );
}

#[test]
fn a_destination_computed_at_run_time_is_marked_and_never_guessed() {
    let scan = scanned(&[(
        "client.py",
        "import requests
         BASE = \"https://api.example.com\"
         def load(session, item, url):
         \x20   requests.get(url)
         \x20   requests.get(BASE + \"/items/\" + item)
         \x20   requests.get(BASE + \"/health\")
",
    )]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "client.py:4 http call extracted requests.get -> ? [unresolved]",
            "client.py:5 http call inferred requests.get -> https://api.example.com/items/ [partial]",
            "client.py:6 http call inferred requests.get -> https://api.example.com/health [resolved]",
        ]
    );
}

#[test]
fn a_destination_read_by_key_is_looked_up_in_the_configuration_files() {
    let code = "import os, requests
requests.get(os.environ[\"API_URL\"])
";

    let unset = scanned(&[("app.py", code)]);
    assert_eq!(
        lines(&unset.external_calls),
        ["app.py:2 http call extracted requests.get -> ? [unresolved]"]
    );
    assert_eq!(
        unset.external_calls[0].detail.as_deref(),
        Some("read from API_URL, which no configuration file sets")
    );

    let set = scanned(&[
        ("app.py", code),
        (".env", "API_URL=https://api.example.com/v2\n"),
    ]);
    assert_eq!(
        lines(&set.external_calls),
        [
            ".env:1 http configuration extracted API_URL -> https://api.example.com/v2 [resolved]",
            "app.py:2 http call inferred requests.get -> https://api.example.com/v2 [resolved]",
        ]
    );
    assert_eq!(
        set.external_calls[1].detail.as_deref(),
        Some("value of API_URL in .env:1")
    );

    let ambiguous = scanned(&[
        ("app.py", code),
        (".env", "API_URL=https://api.example.com/v2\n"),
        (".env.staging", "API_URL=https://staging.example.com/v2\n"),
    ]);
    let call = ambiguous
        .external_calls
        .iter()
        .find(|call| call.file == "app.py")
        .unwrap();
    assert_eq!(call.destination, None);
    assert_eq!(
        call.detail.as_deref(),
        Some("read from API_URL, set to 2 different values in .env, .env.staging")
    );
}

#[test]
fn dotnet_code_finds_its_connection_string_in_the_settings() {
    let scan = scanned(&[
        (
            "Repo.cs",
            "using Microsoft.Data.SqlClient;
             class Repo {
             \x20 void Open(IConfiguration configuration) {
             \x20   var c = new SqlConnection(configuration.GetConnectionString(\"Main\"));
             \x20 }
             }
",
        ),
        (
            "appsettings.json",
            "{
  \"ConnectionStrings\": {
    \"Main\": \"Server=sql.internal;Database=app;User Id=svc;Password=hunter2;\"
  }
}
",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "Repo.cs:4 database call inferred SqlConnection -> Server=sql.internal;Database=app;User Id=svc;Password=***; [resolved]",
            "appsettings.json:3 database configuration extracted Main -> Server=sql.internal;Database=app;User Id=svc;Password=***; [resolved]",
        ]
    );
}

#[test]
fn no_secret_reaches_the_scan_result() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "db.py",
        "import psycopg2
psycopg2.connect(\"postgres://app:hunter2@db.internal/orders\")
",
    );
    write(
        dir.path(),
        "deploy.sh",
        "curl -H \"Authorization: Bearer hunter2token\" \"https://api.example.com/deploy?api_key=hunter2key\"
sqlplus scott/hunter2@orcl
",
    );
    write(
        dir.path(),
        "config/app.properties",
        "db.url=jdbc:postgresql://db.internal/app?user=svc&password=hunter2
broker=amqp://guest:hunter2@mq.internal/
",
    );

    let scan = scan(dir.path()).unwrap();

    assert_eq!(
        lines(&scan.external_calls),
        [
            "config/app.properties:1 database configuration extracted db.url -> jdbc:postgresql://db.internal/app?user=svc&password=*** [resolved]",
            "config/app.properties:2 queue configuration extracted broker -> amqp://guest:***@mq.internal/ [resolved]",
            "db.py:2 database call extracted psycopg2.connect -> postgres://app:***@db.internal/orders [resolved]",
            "deploy.sh:1 http call extracted curl -> https://api.example.com/deploy?api_key=*** [resolved]",
            "deploy.sh:2 database call extracted sqlplus -> scott/***@orcl [resolved]",
        ]
    );
    let json = serde_json::to_string(&scan).unwrap();
    assert!(!json.contains("hunter2"), "{json}");
}

#[test]
fn a_name_stands_for_what_its_own_function_binds_it_to() {
    // `client` is two different things in two functions, and nothing the
    // file tells in a third.
    let scan = scanned(&[(
        "app.py",
        "import requests\nimport smtplib\n\n\ndef fetch():\n    client = requests.Session()\n    \
         client.get(\"https://a.example.com/x\")\n\n\ndef mail():\n    \
         client = smtplib.SMTP(\"mail.internal\")\n    client.noop()\n\n\n\
         def other(factory):\n    client = factory.make()\n    \
         client.get(\"https://b.example.com/y\")\n",
    )]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "app.py:6 http call extracted requests.Session -> ? [unresolved]",
            "app.py:7 http call inferred requests.Session.get -> https://a.example.com/x [resolved]",
            "app.py:11 mail call extracted smtplib.SMTP -> mail.internal [resolved]",
            // What `factory.make()` returns is not known: the use of a
            // client of a library the file imports is matched by its name.
            "app.py:17 http call inferred client.get -> https://b.example.com/y [resolved]",
        ]
    );
}

#[test]
fn a_library_imported_and_never_called_is_reported_once_as_an_import() {
    let scan = scanned(&[
        (
            "mailer.py",
            "import smtplib
import boto3
from smtplib import SMTP

def later():
    pass
",
        ),
        (
            "used.py",
            "import smtplib
smtplib.SMTP(\"mail.internal\")
",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "mailer.py:1 mail import extracted smtplib -> ? [unresolved]",
            "mailer.py:2 cloud import extracted boto3 -> ? [unresolved]",
            "used.py:2 mail call extracted smtplib.SMTP -> mail.internal [resolved]",
        ]
    );
}

#[test]
fn a_copy_between_local_paths_is_not_reported() {
    let scan = scanned(&[(
        "backup.sh",
        "rsync -a /data/ /backup/
rsync -a /data/ backup@vault.internal:/data/
cp a b
",
    )]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "backup.sh:2 file_transfer call extracted rsync -> backup@vault.internal:/data/ [resolved]"
        ]
    );
}

#[test]
fn rules_of_the_user_are_applied_with_the_default_ones() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app.py",
        "import requests
from acme import bus
bus.publish(\"x\", topic=\"orders.eu\")
requests.get(\"https://a.example.com/\")
",
    );
    let catalog = Catalog::builtin()
        .extended_with(
            "[[rule]]
id = \"acme-bus\"
languages = [\"python\"]
category = \"queue\"
library = \"Acme bus\"
modules = [\"acme.bus\"]
call = [{ names = [\"publish\"], keyword = [\"topic\"] }]
",
        )
        .unwrap();

    let scan = scan_using(dir.path(), &catalog).unwrap();

    assert_eq!(
        lines(&scan.external_calls),
        [
            "app.py:3 queue call extracted acme.bus.publish -> orders.eu [resolved]",
            "app.py:4 http call extracted requests.get -> https://a.example.com/ [resolved]",
        ]
    );
    assert_eq!(scan.external_calls[0].library, "Acme bus");
    assert_eq!(scan.external_calls[0].rule, "acme-bus");
}

#[test]
fn rules_are_never_read_from_the_scanned_directory() {
    // A repository cannot switch off what the audit looks for.
    let scan = scanned(&[
        (
            "app.py",
            "import requests
requests.get(\"https://a.example.com/\")
",
        ),
        (
            "rules.toml",
            "[[rule]]
id = \"python-requests\"
languages = [\"python\"]
category = \"http\"
library = \"x\"
",
        ),
        (
            ".deepscannerr/rules.toml",
            "[[rule]]
id = \"python-requests\"
",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        ["app.py:2 http call extracted requests.get -> https://a.example.com/ [resolved]"]
    );
}

#[test]
fn a_file_that_cannot_be_fully_read_is_a_warning_not_a_silence() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "broken.py",
        "import requests
def f(:
    pass
requests.get(\"https://a.example.com/\")
",
    );
    write(dir.path(), "huge.js", &" ".repeat(5 * 1024 * 1024 + 1));

    let scan = scan(dir.path()).unwrap();

    let warnings = scan
        .warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        warnings,
        [
            "broken.py: syntax not understood at line 2; the external calls found in it may be incomplete",
            "huge.js: not analysed, larger than 5 MiB",
        ]
    );
    // What could be read of the broken file is still reported.
    assert_eq!(
        lines(&scan.external_calls),
        ["broken.py:4 http call extracted requests.get -> https://a.example.com/ [resolved]"]
    );
}

#[test]
fn a_script_saved_as_utf16_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let script =
        "Invoke-WebRequest -Uri \"https://ps.example.com/setup.exe\" -OutFile setup.exe\r\n";
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(script.encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(dir.path().join("install.ps1"), bytes).unwrap();

    let scan = scan(dir.path()).unwrap();

    assert_eq!(
        lines(&scan.external_calls),
        [
            "install.ps1:1 http call extracted invoke-webrequest -> https://ps.example.com/setup.exe [resolved]"
        ]
    );
}

#[test]
fn the_scan_is_the_same_every_time() {
    let dir = tempfile::tempdir().unwrap();
    for index in 0..40 {
        write(
            dir.path(),
            &format!("pkg{}/mod{index}.py", index % 7),
            &format!(
                "import requests
class C{index}:
    def f(self):
        requests.get(\"https://h{index}.example.com/\")
"
            ),
        );
    }
    write(
        dir.path(),
        ".env",
        "A=https://a.example.com\nB=redis://cache.internal:6379\n",
    );

    let first = serde_json::to_string(&scan(dir.path()).unwrap()).unwrap();
    for _ in 0..3 {
        assert_eq!(
            first,
            serde_json::to_string(&scan(dir.path()).unwrap()).unwrap()
        );
    }
}

#[test]
fn bug3_a_web_address_in_configuration_is_reported_only_where_it_is_a_destination() {
    let scan = scanned(&[
        // Kept: keys and contexts that name where the program connects.
        (
            "config/app.yml",
            "service:\n  apiUrl: https://billing.internal/api\nregistry: https://npm.internal/\nnotes: https://wiki.internal/page\ncache: redis://cache.internal:6379\n",
        ),
        (
            "appsettings.json",
            "{\n  \"baseServiceUri\": {\n    \"identity\": \"https://identity.internal\"\n  },\n  \"title\": \"https://example.com\"\n}\n",
        ),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  test:\n    steps:\n      - run: git clone https://git.internal/tests.git\n",
        ),
        (".env", "SERVICE=https://svc.internal\n"),
        // Not kept: data, documentation and links for people to follow.
        (
            "deploy/sponsors.yml",
            "sponsors:\n  - avatarUrl: https://avatars.example.com/u/1\n    html_url: https://github.com/someone\n    thumb_url: https://img.example.com/1.png\n",
        ),
        (
            "docs/en/data/people.yml",
            "people:\n  - login: someone\n    url: https://github.com/someone\n",
        ),
        (
            ".github/ISSUE_TEMPLATE/config.yml",
            "contact_links:\n  - name: Support\n    url: https://stackoverflow.com/tags/app\n",
        ),
        (
            "crates/cli/config.schema.json",
            "{\n  \"properties\": {\n    \"url\": {\n      \"description\": \"See https://docs.example.com/config\",\n      \"$id\": \"https://example.com/url\"\n    }\n  }\n}\n",
        ),
        (
            "src/main/resources/attributes.properties",
            "url-gradle-docs=https://docs.gradle.org\nhomepage=https://example.com\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            ".env:1 http configuration extracted SERVICE -> https://svc.internal [resolved]",
            ".github/workflows/ci.yml:4 file_transfer call extracted git clone -> https://git.internal/tests.git [resolved]",
            "appsettings.json:3 http configuration extracted identity -> https://identity.internal [resolved]",
            "config/app.yml:2 http configuration extracted service.apiUrl -> https://billing.internal/api [resolved]",
            "config/app.yml:3 http configuration extracted registry -> https://npm.internal/ [resolved]",
            "config/app.yml:5 database configuration extracted cache -> redis://cache.internal:6379 [resolved]",
        ]
    );
}

#[test]
fn bug3_b_building_a_request_or_an_address_is_a_weaker_evidence_than_sending_it() {
    let scan = scanned(&[
        (
            "main.go",
            "package main\n\nimport \"net/http\"\n\nfunc main() {\n\treq, _ := http.NewRequest(\"GET\", \"https://api.example.com/v1\", nil)\n\thttp.DefaultClient.Do(req)\n}\n",
        ),
        (
            "fake_test.go",
            "package main\n\nimport \"k8s.io/client-go/dynamic/fake\"\n\nvar client = fake.NewSimpleDynamicClient(nil)\n",
        ),
        (
            "Links.java",
            "import java.net.URI;\n\nclass Links {\n    URI home = URI.create(\"https://example.com/home\");\n}\n",
        ),
        (
            "Values.java",
            "import java.net.URL;\nimport java.net.InetAddress;\n\nclass Values {\n    URL url;\n    InetAddress address;\n}\n",
        ),
        (
            "Db.cs",
            "using Microsoft.Data.SqlClient;\n\nclass Db {\n    void Open() {\n        var builder = new SqlConnectionStringBuilder(\"Server=db.internal;Database=app\");\n        var address = System.Net.IPAddress.Parse(\"10.0.0.1\");\n    }\n}\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "Db.cs:5 database construction inferred SqlConnectionStringBuilder -> Server=db.internal;Database=app [resolved]",
            "Db.cs:6 socket construction extracted System.Net.IPAddress.Parse -> 10.0.0.1 [resolved]",
            "Links.java:4 http construction extracted java.net.URI.create -> https://example.com/home [resolved]",
            "Values.java:1 http import extracted java.net.URL -> ? [unresolved]",
            "Values.java:2 socket import extracted java.net.InetAddress -> ? [unresolved]",
            "main.go:6 http construction extracted net/http.NewRequest -> https://api.example.com/v1 [resolved]",
            "main.go:7 http call extracted net/http.DefaultClient.Do -> ? [unresolved]",
        ]
    );
    let counts = report::summary(&scan).external_calls_by_category;
    let constructions = counts.iter().map(|counts| counts.constructions);
    assert_eq!(constructions.sum::<usize>(), 4);
}

#[test]
fn bug3_c_powershell_commands_that_stay_on_the_machine_are_not_reported() {
    // `gh auth` is reported again: `gh auth login` and `gh auth status` reach GitHub.
    let scan = scanned(&[
        (
            "Engine.cs",
            "using System.Management.Automation;\n\nclass Engine {\n}\n",
        ),
        (
            "tasks.ps1",
            "Get-Process -Name pwsh\nGet-Service -Name spooler\nGet-Process -ComputerName srv01.internal\nInvoke-Expression $code\niex \"Get-Date\"\nAdd-Type -TypeDefinition $source\n$token = gh auth token\ngh release create v1\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "tasks.ps1:3 rpc call extracted get-process -> srv01.internal [resolved]",
            "tasks.ps1:7 cloud call extracted gh -> auth [resolved]",
            "tasks.ps1:8 cloud call extracted gh -> release [resolved]",
        ]
    );
}

#[test]
fn bug3_d_sql_that_declares_or_reads_locally_is_not_a_call() {
    // A foreign server or table with no host is reported again, its
    // destination unknown: the server it names may be remote.
    let scan = scanned(&[(
        "setup.sql",
        "CREATE EXTENSION file_fdw;\n\
         CREATE SERVER files FOREIGN DATA WRAPPER file_fdw;\n\
         CREATE FOREIGN TABLE words (word text) SERVER files OPTIONS (filename '/usr/share/dict/words');\n\
         ALTER FUNCTION dblink_connect_u(text) OWNER TO admin;\n\
         CREATE SERVER remote FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host 'db.internal', dbname 'app');\n\
         SELECT dblink_connect('host=db2.internal dbname=app');\n",
    )]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "setup.sql:2 database call extracted CREATE SERVER -> ? [unresolved]",
            "setup.sql:3 database call extracted CREATE FOREIGN TABLE -> ? [unresolved]",
            "setup.sql:5 database call extracted CREATE SERVER -> db.internal [resolved]",
            "setup.sql:6 database call extracted DBLINK_CONNECT -> host=db2.internal dbname=app [resolved]",
        ]
    );
}

#[test]
fn bug4_a_go_requests_of_a_test_with_httptest_are_reported_with_a_note() {
    let scan = scanned(&[
        (
            "handler_test.go",
            "package main\n\nimport (\n\t\"net/http\"\n\t\"net/http/httptest\"\n)\n\nfunc check(ctx context.Context) {\n\treq, _ := http.NewRequest(\"GET\", \"/orders\", nil)\n\treq2, _ := http.NewRequestWithContext(ctx, \"GET\", \"/orders\", nil)\n\treq3 := httptest.NewRequest(\"GET\", \"/orders\", nil)\n\tclient := &http.Client{Transport: fake{}}\n\thttp.Get(\"https://api.example.com/health\")\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport \"net/http\"\n\nfunc main() {\n\treq, _ := http.NewRequest(\"GET\", \"https://api.example.com/v1\", nil)\n}\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "handler_test.go:12 http construction extracted net/http.Client -> ? [unresolved]",
            "handler_test.go:13 http call extracted net/http.Get -> https://api.example.com/health [resolved]",
            "main.go:6 http construction extracted net/http.NewRequest -> https://api.example.com/v1 [resolved]",
        ]
    );
    let client = &scan.external_calls[0];
    assert!(
        client
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("net/http/httptest")),
        "{client:?}"
    );
}

#[test]
fn bug4_b_csharp_clients_of_a_test_host_are_reported_with_a_note() {
    let scan = scanned(&[
        (
            "OrdersTests.cs",
            "using Xunit;\nusing System.Net.Http;\nusing Microsoft.AspNetCore.Mvc.Testing;\n\nclass OrdersTests {\n    WebApplicationFactory<Program> factory;\n    async void Run() {\n        var client = factory.CreateClient();\n        await client.GetAsync(\"/orders\");\n        var request = new HttpRequestMessage(HttpMethod.Get, \"/orders\");\n        var other = new HttpClient();\n    }\n}\n",
        ),
        (
            "ServerTests.cs",
            "using System.Net.Http;\nusing Microsoft.AspNetCore.TestHost;\n\nclass ServerTests {\n    async void Run(TestServer server) {\n        await server.CreateClient().GetAsync(\"/orders\");\n    }\n}\n",
        ),
        (
            "Gateway.cs",
            "using System.Net.Http;\n\nclass Gateway {\n    async void Run() {\n        await new HttpClient().GetAsync(\"https://api.example.com/x\");\n    }\n}\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "Gateway.cs:5 http call inferred HttpClient -> ? [unresolved]",
            "Gateway.cs:5 http call inferred HttpClient.GetAsync -> https://api.example.com/x [resolved]",
            "OrdersTests.cs:8 http construction inferred WebApplicationFactory.CreateClient -> ? [unresolved]",
            "OrdersTests.cs:9 http call inferred client.GetAsync -> /orders [resolved]",
            "OrdersTests.cs:10 http call inferred HttpRequestMessage -> /orders [resolved]",
            "OrdersTests.cs:11 http call inferred HttpClient -> ? [unresolved]",
            "ServerTests.cs:6 http construction inferred TestServer.CreateClient -> ? [unresolved]",
            "ServerTests.cs:6 http call inferred TestServer.CreateClient().GetAsync -> /orders [resolved]",
        ]
    );
    for call in &scan.external_calls {
        let noted = call.detail.as_deref().is_some_and(|detail| {
            detail.contains("Microsoft.AspNetCore.Mvc.Testing")
                || detail.contains("Microsoft.AspNetCore.TestHost")
        });
        assert_eq!(noted, call.file != "Gateway.cs", "{call:?}");
    }
}

#[test]
fn bug4_c_a_rule_of_the_user_can_name_modules_that_make_an_entry_doubtful() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a.py",
        "from acme import bus\nbus.publish(\"x\", topic=\"orders.eu\")\n",
    );
    write(
        dir.path(),
        "b.py",
        "from acme import bus\nimport acme.testing\nbus.publish(\"x\", topic=\"orders.us\")\n",
    );
    let catalog = Catalog::builtin()
        .extended_with(
            "[[rule]]\nid = \"acme-bus\"\nlanguages = [\"python\"]\ncategory = \"queue\"\nlibrary = \"Acme bus\"\nmodules = [\"acme.bus\"]\ncall = [{ names = [\"publish\"], keyword = [\"topic\"], maybe_local_if_imports = [\"acme.testing\"] }]\n",
        )
        .unwrap();

    let scan = scan_using(dir.path(), &catalog).unwrap();

    assert_eq!(
        lines(&scan.external_calls),
        [
            "a.py:2 queue call extracted acme.bus.publish -> orders.eu [resolved]",
            "b.py:3 queue call extracted acme.bus.publish -> orders.us [resolved]",
        ]
    );
    assert_eq!(scan.external_calls[0].detail, None);
    assert_eq!(
        scan.external_calls[1].detail.as_deref(),
        Some("may stay inside the process: the file imports acme.testing")
    );
}

const MOCKITO_IMPORTS: &str = "import static org.mockito.BDDMockito.given;\nimport static org.mockito.Mockito.*;\nimport java.net.URI;\nimport org.springframework.web.client.RestTemplate;\n";

fn java_class(imports: &str, body: &str) -> String {
    format!(
        "{imports}\nclass Gateway {{\n    RestTemplate rest;\n    void f() throws Exception {{\n{body}\n    }}\n}}\n"
    )
}

#[test]
fn bug4_d_calls_written_inside_a_mockito_stub_are_not_reported() {
    let stubbed = [
        "        given(rest.getForObject(new URI(\"https://stub.example.com/a\"), String.class));",
        "        when(rest.getForObject(eq(new URI(\"https://when.example.com\")), eq(String.class)));",
        "        verify(rest).getForObject(new URI(\"https://verify.example.com\"), String.class);",
        "        doReturn(\"x\").when(rest).getForObject(new URI(\"https://doreturn.example.com\"), String.class);",
    ]
    .join("\n");
    let plain = "        rest.getForObject(\"https://api.example.com/x\", String.class);";
    let scan = scanned(&[
        (
            "Mixed.java",
            &java_class(MOCKITO_IMPORTS, &format!("{stubbed}\n{plain}")),
        ),
        ("Stubs.java", &java_class(MOCKITO_IMPORTS, &stubbed)),
        (
            "Own.java",
            &java_class(
                "import org.springframework.web.client.RestTemplate;\n",
                "        when(rest.getForObject(\"https://api.example.com/y\", String.class));",
            ),
        ),
        (
            "Assert.java",
            &java_class(
                MOCKITO_IMPORTS,
                "        then(x).isEqualTo(rest.getForObject(\"https://api.example.com/z\", String.class));",
            ),
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "Assert.java:3 http import extracted java.net.URI -> ? [unresolved]",
            "Assert.java:9 http call inferred org.springframework.web.client.RestTemplate.getForObject -> https://api.example.com/z [resolved]",
            "Mixed.java:13 http call inferred org.springframework.web.client.RestTemplate.getForObject -> https://api.example.com/x [resolved]",
            "Own.java:6 http call inferred org.springframework.web.client.RestTemplate.getForObject -> https://api.example.com/y [resolved]",
        ]
    );
}

#[test]
fn bug4_e_databases_inside_the_process_are_not_reported_but_servers_are() {
    let jdbc = |name: &str, url: &str| {
        (
            format!("{name}.java"),
            format!(
                "import java.sql.DriverManager;\n\nclass {name} {{\n    void f() throws Exception {{\n        DriverManager.getConnection(\"{url}\");\n    }}\n}}\n"
            ),
        )
    };
    let embedded = [
        ("H2Mem", "jdbc:h2:mem:test"),
        ("H2File", "jdbc:h2:file:./db"),
        ("HsqlMem", "jdbc:hsqldb:mem:x"),
        ("DerbyMem", "jdbc:derby:memory:db;create=true"),
        ("Sqlite", "jdbc:sqlite:app.db"),
    ]
    .map(|(name, url)| jdbc(name, url));
    let remote = [
        ("Postgres", "jdbc:postgresql://pg.example.com/app"),
        ("DerbyServer", "jdbc:derby://db.example.com:1527/app"),
    ]
    .map(|(name, url)| jdbc(name, url));
    let mut files = Vec::new();
    for (path, text) in embedded.iter().chain(&remote) {
        files.push((path.as_str(), text.as_str()));
    }
    files.push((
        "application-test.properties",
        "spring.datasource.url=jdbc:h2:mem:testdb;DB_CLOSE_DELAY=-1\n",
    ));
    files.push((
        "application.properties",
        "spring.datasource.url=jdbc:postgresql://db.example.com/app\n",
    ));
    let scan = scanned(&files);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "DerbyServer.java:5 database call extracted java.sql.DriverManager.getConnection -> jdbc:derby://db.example.com:1527/app [resolved]",
            "Postgres.java:5 database call extracted java.sql.DriverManager.getConnection -> jdbc:postgresql://pg.example.com/app [resolved]",
            "application.properties:1 database configuration extracted spring.datasource.url -> jdbc:postgresql://db.example.com/app [resolved]",
        ]
    );
}

#[test]
fn bug4_f_sqlite_is_not_reported_in_any_language_and_remote_engines_are() {
    let scan = scanned(&[
        (
            "files.py",
            "import sqlite3\n\nsqlite3.connect(\"orders.db\")\nsqlite3.connect(\":memory:\")\n",
        ),
        (
            "engines.py",
            "from sqlalchemy import create_engine\n\ncreate_engine(\"sqlite:///app.db\")\ncreate_engine(\"postgresql://db.example.com/app\")\n",
        ),
        (
            "Context.cs",
            "using Microsoft.EntityFrameworkCore;\nusing Microsoft.Data.Sqlite;\n\nclass Context {\n    void F(DbContextOptionsBuilder options) {\n        options.UseSqlite(\"Data Source=app.db\");\n        options.UseInMemoryDatabase(\"t\");\n        var c = new SqliteConnection(\"Data Source=:memory:\");\n    }\n}\n",
        ),
        (
            "Remote.cs",
            "using Microsoft.EntityFrameworkCore;\n\nclass Remote {\n    void F(DbContextOptionsBuilder options) {\n        options.UseNpgsql(\"Host=db.example.com\");\n    }\n}\n",
        ),
        (
            "local.js",
            "const Database = require('better-sqlite3');\nconst db = new Database(\"app.db\");\n",
        ),
        (
            "pool.rs",
            "use sqlx::SqlitePool;\n\nfn count(pool: &SqlitePool) {}\n",
        ),
        (
            "diesel.rs",
            "use diesel::prelude::*;\n\nfn open() {\n    let c = SqliteConnection::establish(\"app.db\");\n}\n",
        ),
        (
            "diesel_sqlite.rs",
            "use diesel::prelude::*;\nuse diesel::sqlite::SqliteConnection;\n\nfn open() {\n    let c = SqliteConnection::establish(\"app.db\");\n}\n",
        ),
        (
            "cache.rs",
            "use rusqlite::Connection;\n\nfn open() {\n    let c = Connection::open(\"cache.db\");\n}\n",
        ),
        (
            "duck.rs",
            "use duckdb::Connection;\n\nfn open() {\n    let c = Connection::open(\"x.duckdb\");\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport (\n\t\"database/sql\"\n\t_ \"github.com/mattn/go-sqlite3\"\n)\n\nfunc open() {\n\tsql.Open(\"sqlite3\", \":memory:\")\n}\n",
        ),
        (
            "remote.go",
            "package main\n\nimport \"database/sql\"\n\nfunc open() {\n\tsql.Open(\"postgres\", \"postgres://db.example.com/app\")\n}\n",
        ),
        (
            "whole.rs",
            "use sqlx::sqlite;\n\nfn f(p: &sqlite::SqlitePool) {}\n",
        ),
        ("glob.rs", "use diesel::sqlite::*;\n\nfn f() {}\n"),
        (
            "PgPool.rs",
            "use sqlx::PgPool;\n\nfn count(pool: &PgPool) {}\n",
        ),
        (
            "Only.cs",
            "using Microsoft.EntityFrameworkCore;\n\nclass Only {}\n",
        ),
    ]);

    // Only the remote engines, and the imports of drivers with no call.
    assert_eq!(
        lines(&scan.external_calls),
        [
            "Only.cs:1 database import extracted Microsoft.EntityFrameworkCore -> ? [unresolved]",
            "PgPool.rs:1 database import extracted sqlx::PgPool -> ? [unresolved]",
            "Remote.cs:5 database call inferred DbContextOptionsBuilder.UseNpgsql -> Host=db.example.com [resolved]",
            "duck.rs:4 database call extracted duckdb::Connection::open -> x.duckdb [resolved]",
            "engines.py:4 database call extracted sqlalchemy.create_engine -> postgresql://db.example.com/app [resolved]",
            "remote.go:6 database call extracted database/sql.Open -> postgres://db.example.com/app [resolved]",
        ]
    );
}

#[test]
fn bug4_g_a_computer_cmdlet_needs_another_computer() {
    let scan = scanned(&[
        (
            "tasks.ps1",
            "Restart-Computer -Force\n\
             Restart-Computer -ComputerName localhost\n\
             Restart-Computer 'LOCALHOST'\n\
             Stop-Computer -ComputerName .\n\
             Get-Process -ComputerName 127.0.0.1\n\
             Get-Service -ComputerName '::1'\n\
             Rename-Computer -NewName web02\n\
             Add-Computer -DomainName corp.example.com -ComputerName $env:COMPUTERNAME\n\
             Get-WmiObject Win32_Service -ComputerName \"$env:COMPUTERNAME\"\n\
             Get-Process -ComputerName:localhost\n\
             Restart-Computer -ComputerName srv01\n\
             Restart-Computer srv02\n\
             Restart-Computer -ComputerName 'srv04.example.com'\n\
             Stop-Computer -ComputerName $ComputerName\n\
             Get-Service -ComputerName localhost, srv05\n\
             Rename-Computer -ComputerName srv06 -NewName web02\n\
             Restart-Computer -ComputerName \"$env:COMPUTERNAME-standby\"\n",
        ),
        (
            "setup.sql",
            "CREATE SERVER local_fdw FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host 'localhost', port '5433');\n\
             CREATE SERVER app_fdw FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host 'localhost', dbname 'app');\n",
        ),
        (
            "secrets.ps1",
            "Invoke-Sqlcmd -ConnectionString 'Server=db.internal;Password=hunter2'\n",
        ),
    ]);

    let reported = lines(&scan.external_calls);
    assert_eq!(
        reported,
        [
            "secrets.ps1:1 database call extracted invoke-sqlcmd -> Server=db.internal;Password=*** [resolved]",
            "setup.sql:1 database call extracted CREATE SERVER -> localhost [resolved]",
            "setup.sql:2 database call extracted CREATE SERVER -> localhost [resolved]",
            "tasks.ps1:11 rpc call extracted restart-computer -> srv01 [resolved]",
            "tasks.ps1:12 rpc call extracted restart-computer -> srv02 [resolved]",
            "tasks.ps1:13 rpc call extracted restart-computer -> srv04.example.com [resolved]",
            "tasks.ps1:14 rpc call extracted stop-computer -> ? [unresolved]",
            "tasks.ps1:15 rpc call extracted get-service -> srv05 [resolved]",
            "tasks.ps1:16 rpc call extracted rename-computer -> srv06 [resolved]",
            "tasks.ps1:17 rpc call extracted restart-computer -> ? [unresolved]",
        ]
    );
    // A script parameter is not this machine: the name it is read from.
    let parameter = scan
        .external_calls
        .iter()
        .find(|call| call.file == "tasks.ps1" && call.line == 14)
        .unwrap();
    assert!(
        parameter
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("computername")),
        "{:?}",
        parameter.detail
    );
    assert!(!reported.iter().any(|line| line.contains("hunter2")));
    assert!(!format!("{:?}", scan.external_calls).contains("hunter2"));
}

#[test]
fn bug4_h_a_drive_on_a_local_root_is_not_a_remote_share() {
    let scan = scanned(&[(
        "drives.ps1",
        "New-PSDrive -Name T -PSProvider FileSystem -Root TestDrive:\\\n\
         New-PSDrive -Name T2 -PSProvider FileSystem -Root 'TestDrive:\\data'\n\
         New-PSDrive -Name L -PSProvider FileSystem -Root 'C:\\Orders'\n\
         New-PSDrive -Name H -PSProvider Registry -Root HKLM:\\Software\\App\n\
         New-PSDrive -Name E -PSProvider Environment -Root Env:\n\
         New-PSDrive -Name R -PSProvider FileSystem -Root 'data\\archive'\n\
         New-PSDrive -Name U -PSProvider Registry -Root Registry::HKEY_USERS\n\
         New-PSDrive T3 FileSystem 'TestDrive:\\x'\n\
         New-PSDrive -Name S -PSProvider FileSystem -Root \\\\srv\\share\n\
         New-PSDrive -Name F -PSProvider FileSystem -Root 'FileSystem::\\\\files.internal\\data'\n\
         New-PSDrive -Name V -PSProvider FileSystem -Root $share\n\
         New-PSDrive -Name P -PSProvider FileSystem -Root \"\\\\$server\\data\"\n\
         New-PSDrive S2 FileSystem \\\\srv2\\share\n\
         New-SmbMapping -LocalPath X: -RemotePath \\\\files.internal\\public\n\
         New-SmbMapping -LocalPath Y: -RemotePath 'D:\\local'\n",
    )]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "drives.ps1:9 file_transfer call extracted new-psdrive -> \\\\srv\\share [resolved]",
            "drives.ps1:10 file_transfer call extracted new-psdrive -> FileSystem::\\\\files.internal\\data [resolved]",
            "drives.ps1:11 file_transfer call extracted new-psdrive -> ? [unresolved]",
            "drives.ps1:12 file_transfer call extracted new-psdrive -> \\\\ [partial]",
            "drives.ps1:13 file_transfer call extracted new-psdrive -> \\\\srv2\\share [resolved]",
            "drives.ps1:14 file_transfer call extracted new-smbmapping -> \\\\files.internal\\public [resolved]",
        ]
    );
}

#[test]
fn bug4_i_a_powershell_host_in_csharp_is_not_a_process() {
    let scan = scanned(&[
        (
            "Engine.cs",
            "using System.Management.Automation;\n\
             using System.Management.Automation.Runspaces;\n\
             \n\
             class Engine {\n\
                 void Local(string script) {\n\
                     PowerShell.Create().AddCommand(\"Get-Date\").Invoke();\n\
                     PowerShell.Create().AddScript(script);\n\
                     var space = RunspaceFactory.CreateRunspace();\n\
                 }\n\
                 void Remote(string keyPath) {\n\
                     var web = new WSManConnectionInfo(new Uri(\"http://ops.example.com:5985/wsman\"));\n\
                     var ssh = new SSHConnectionInfo(\"admin\", \"srv03\", keyPath);\n\
                 }\n\
             }\n",
        ),
        (
            "Git.cs",
            "using CliWrap;\n\nclass Git {\n    void Run() {\n        Cli.Wrap(\"git\");\n    }\n}\n",
        ),
    ]);

    assert_eq!(
        lines(&scan.external_calls),
        [
            "Engine.cs:11 rpc construction inferred WSManConnectionInfo -> ? [unresolved]",
            "Engine.cs:12 rpc construction inferred SSHConnectionInfo -> srv03 [resolved]",
            "Git.cs:5 process call inferred Cli.Wrap -> git [resolved]",
        ]
    );
}

#[test]
fn bug4_j_a_construction_on_this_machine_is_not_reported() {
    let body = [
        "        new URL(\"file:///tmp/a.jar\");",
        "        URI.create(\"/nested/path\");",
        "        URI.create(\"https://api.x\");",
        "        new InetSocketAddress(0);",
        "        new InetSocketAddress(port);",
        "        new InetSocketAddress(\"0.0.0.0\", 8080);",
        "        new InetSocketAddress(\"::\", 8080);",
        "        new InetSocketAddress(\"db.internal\", 5432);",
        "        InetAddress.getByName(\"10.0.0.5\");",
        "        InetAddress.getByName(\"0.0.0.0\");",
        "        InetAddress.getByName(\"db.internal\");",
        "        InetAddress.getByName(host);",
        "        URI.create(\"file:\" + name);",
        "        URI.create(path);",
    ]
    .join("\n");
    let imports = "import java.net.URI;\nimport java.net.URL;\nimport java.net.InetAddress;\nimport java.net.InetSocketAddress;";
    let java = java_class(imports, &body);
    let scan = scanned(&[("Gateway.java", &java)]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            "Gateway.java:10 http construction extracted java.net.URI.create -> https://api.x [resolved]",
            "Gateway.java:15 socket construction extracted java.net.InetSocketAddress -> db.internal [resolved]",
            "Gateway.java:16 socket construction extracted java.net.InetAddress.getByName -> 10.0.0.5 [resolved]",
            "Gateway.java:18 socket call extracted java.net.InetAddress.getByName -> db.internal [resolved]",
            "Gateway.java:19 socket call extracted java.net.InetAddress.getByName -> ? [unresolved]",
            "Gateway.java:20 http construction extracted java.net.URI.create -> file: [partial]",
            "Gateway.java:21 http construction extracted java.net.URI.create -> ? [unresolved]",
        ]
    );
}

#[test]
fn bug4_j_the_local_drop_is_generic() {
    let scan = scanned(&[(
        "main.go",
        "package main\n\nimport \"net/http\"\n\nfunc f() {\n\thttp.NewRequest(\"GET\", \"/orders\", nil)\n\thttp.NewRequest(\"GET\", \"https://api.x/orders\", nil)\n}\n",
    )]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            "main.go:7 http construction extracted net/http.NewRequest -> https://api.x/orders [resolved]"
        ]
    );
}

#[test]
fn bug4_k_the_address_where_the_service_answers_is_not_reported() {
    let scan = scanned(&[
        (
            "docker-compose.yml",
            "services:\n  web:\n    environment:\n      - VIRTUAL_HOST=shop.example.com\n      - LETSENCRYPT_HOST=shop.example.com\n      - GF_SERVER_ROOT_URL=https://grafana.example.com/\n      - ASPNETCORE_URLS=http://+:8080\n      - UPSTREAM_URL=https://api.example.com/v1\n",
        ),
        (
            "Properties/launchSettings.json",
            "{\n  \"profiles\": {\n    \"web\": {\n      \"applicationUrl\": \"https://dev.example.com:5001;http://localhost:5000\"\n    }\n  }\n}\n",
        ),
        (
            ".env",
            "SITE_URL=https://www.example.com\nAPI_URL=https://api2.example.com\n",
        ),
        ("mkdocs.yml", "site_url: https://docs.example.com/\n"),
    ]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            ".env:2 http configuration extracted API_URL -> https://api2.example.com [resolved]",
            "docker-compose.yml:8 http configuration extracted services.web.environment.UPSTREAM_URL -> https://api.example.com/v1 [resolved]",
        ]
    );
}

#[test]
fn bug4_l_a_url_that_echo_prints_is_not_reported() {
    let scan = scanned(&[(
        ".github/workflows/ci.yml",
        "jobs:\n  build:\n    steps:\n      - run: echo https://x.example.com/printed\n      - run: curl https://y.example.com/reached\n      - pwsh: Write-Host \"See https://w.example.com\"\n      - run: echo postgres://db.example.com/app\n      - run: |\n          echo \"Deployed to https://z.example.com\"\n          curl -fsS https://v.example.com/health\n          echo https://u.example.com | xargs curl\n          echo \"registry=https://npm.example.com/\" >> .npmrc\n",
    )]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            ".github/workflows/ci.yml:5 http call extracted curl -> https://y.example.com/reached [resolved]",
            ".github/workflows/ci.yml:7 database configuration extracted jobs.build.steps.run -> postgres://db.example.com/app [resolved]",
            ".github/workflows/ci.yml:10 http call extracted curl -> https://v.example.com/health [resolved]",
            ".github/workflows/ci.yml:11 http configuration extracted  -> https://u.example.com [resolved]",
            ".github/workflows/ci.yml:11 http call extracted curl -> ? [unresolved]",
            ".github/workflows/ci.yml:12 http configuration extracted  -> https://npm.example.com/ [resolved]",
        ]
    );
}

#[test]
fn bug4_m_release_text_is_for_people_but_other_blocks_are_not() {
    let scan = scanned(&[
        (
            ".github/workflows/release.yml",
            "jobs:\n  release:\n    steps:\n      - uses: softprops/action-gh-release@v2\n        with:\n          body: |\n            Full changelog: https://github.com/o/r/compare/v1...v2\n\n            Download from https://dl.example.com/v2\n        url: https://deploy.example.com/hook\n",
        ),
        (
            "config.yml",
            "release_notes: https://example.com/notes\nchangelog: https://example.com/changes\n",
        ),
        (
            "k8s/map.yml",
            "data:\n  nginx.conf: |\n    proxy_pass http://backend.internal:8080;\n",
        ),
    ]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            ".github/workflows/release.yml:10 http configuration extracted jobs.release.steps.url -> https://deploy.example.com/hook [resolved]",
            "k8s/map.yml:3 http configuration extracted  -> http://backend.internal:8080 [resolved]",
        ]
    );
}

#[test]
fn bug4_n_an_import_of_java_lang_is_not_evidence() {
    let scan = scanned(&[(
        "A.java",
        "import static java.lang.System.arraycopy;\nclass A { void f(int[] a, int[] b) { arraycopy(a, 0, b, 0, 1); System.arraycopy(a, 0, b, 0, 1); } }\n",
    )]);
    assert_eq!(lines(&scan.external_calls), Vec::<String>::new());
    let scan = scanned(&[(
        "B.java",
        "class B { void f() throws Exception { new ProcessBuilder(\"ls\").start(); } }\n",
    )]);
    let found = lines(&scan.external_calls);
    assert!(!found.is_empty(), "{found:?}");
    assert!(
        found.iter().all(|line| line.contains(" process ")),
        "{found:?}"
    );
    let scan = scanned(&[(
        "C.java",
        "import java.lang.ProcessBuilder;\nclass C { void f() throws Exception { new ProcessBuilder(\"ls\").start(); } }\n",
    )]);
    let found = lines(&scan.external_calls);
    assert!(!found.is_empty(), "{found:?}");
    assert!(
        found.iter().all(|line| !line.starts_with("C.java:1 ")),
        "{found:?}"
    );
}

#[test]
fn bug4_o_client_go_apply_configurations_reach_nothing() {
    let scan = scanned(&[(
        "main.go",
        "package main\nimport corev1 \"k8s.io/client-go/applyconfigurations/core/v1\"\nfunc main() { _ = corev1.Pod(\"a\", \"b\") }\n",
    )]);
    assert_eq!(lines(&scan.external_calls), Vec::<String>::new());
    let scan = scanned(&[(
        "main.go",
        "package main\nimport \"k8s.io/client-go/kubernetes\"\nfunc main() { _ = kubernetes.Foo }\n",
    )]);
    let found = lines(&scan.external_calls);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("main.go:2 "), "{found:?}");
}

#[test]
fn bug4_p_a_type_only_import_is_not_evidence() {
    for source in [
        "import type { AxiosInstance } from 'axios';\n",
        "import { type AxiosInstance } from 'axios';\n",
    ] {
        let scan = scanned(&[("a.ts", source)]);
        assert_eq!(
            lines(&scan.external_calls),
            Vec::<String>::new(),
            "{source}"
        );
    }
    let scan = scanned(&[("a.ts", "import axios from 'axios';\n")]);
    assert_eq!(lines(&scan.external_calls).len(), 1);
    // An earlier type import does not hide a later value import.
    let scan = scanned(&[(
        "a.ts",
        "import type { X } from 'axios';\nimport axios from 'axios';\n",
    )]);
    let found = lines(&scan.external_calls);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("a.ts:2 "), "{found:?}");
}

#[test]
fn bug4_q_grpc_loaders_read_proto_files_only() {
    let scan = scanned(&[(
        "a.js",
        "const protoLoader = require('@grpc/proto-loader');\nprotoLoader.loadSync('a.proto');\n",
    )]);
    assert_eq!(lines(&scan.external_calls), Vec::<String>::new());
    let scan = scanned(&[(
        "b.js",
        "const grpc = require('@grpc/grpc-js');\nconst protoLoader = require('@grpc/proto-loader');\nconst def = protoLoader.loadSync('a.proto');\ngrpc.loadPackageDefinition(def);\n",
    )]);
    let found = lines(&scan.external_calls);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("b.js:4 ") && found[0].contains(" rpc "),
        "{found:?}"
    );
    let scan = scanned(&[(
        "c.js",
        "const grpc = require('@grpc/grpc-js');\nconst c = new grpc.Client('orders.example.com:50051', creds);\n",
    )]);
    let found = lines(&scan.external_calls);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(" rpc ") && found[0].contains("orders.example.com"),
        "{found:?}"
    );
}

#[test]
fn v10_10_each_use_of_a_client_is_reported_even_when_it_is_made_elsewhere() {
    let scan = scanned(&[
        (
            "store.go",
            "package store\n\nimport (\n\t\"context\"\n\t\"database/sql\"\n)\n\nfunc (s *S) Purge(ctx context.Context) error {\n\tconn := s.conn(ctx)\n\t_, err := conn.ExecContext(ctx, \"DELETE FROM chunks\")\n\treturn err\n}\n",
        ),
        (
            "search.js",
            "const redis = require('redis');\nconst db = redis.createClient();\ndb.sadd('ferret', 'tobi');\napp.get('/search', search);\nfunction search(req, res) { db.smembers(req.query.q, () => {}); }\n",
        ),
    ]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            "search.js:2 database call extracted redis.createClient -> ? [unresolved]",
            "search.js:3 database call inferred db.sadd -> ? [unresolved]",
            "search.js:5 database call inferred db.smembers -> ? [unresolved]",
            "store.go:10 database call inferred conn.ExecContext -> ? [unresolved]",
        ]
    );
}

#[test]
fn v11_2_a_call_on_an_object_with_no_name_or_an_ambiguous_one_is_kept() {
    let scan = scanned(&[
        (
            "pool.py",
            "import requests\n\ndef f(clients, a, b):\n    clients[0].post(\"/x\")\n    (a or b).post(\"/y\")\n    return \"\".join([])\n",
        ),
        (
            "pool.go",
            "package store\n\nimport \"github.com/jackc/pgx/v5/pgxpool\"\n\nfunc A(b *First) { b.w.pool.Exec(ctx, \"SELECT 1\") }\nfunc B() { b := one(); b = Second{}; b = Third{}; b.pool.Exec(ctx, \"SELECT 2\") }\nvar p *pgxpool.Pool\n",
        ),
    ]);
    let found = lines(&scan.external_calls);
    for place in ["pool.py:4 ", "pool.py:5 ", "pool.go:5 ", "pool.go:6 "] {
        assert!(
            found.iter().any(|line| line.starts_with(place)),
            "{place}: {found:?}"
        );
    }
    assert!(!found.iter().any(|line| line.starts_with("pool.py:6 ")));
}

#[test]
fn v11_2_a_library_named_in_full_counts_as_imported() {
    let scan = scanned(&[(
        "get.rs",
        "fn f(url: &str) -> R {\n    let client = reqwest::blocking::Client::builder().build().context(\"x\")?;\n    client.get(url).send()\n}\n",
    )]);
    let found = lines(&scan.external_calls);
    assert!(
        found.iter().any(|line| line.starts_with("get.rs:3 http ")),
        "{found:?}"
    );
}

#[test]
fn v11_2_a_method_that_communicates_on_what_a_client_gave_back_is_reported() {
    // A method the register does not know: a newer version may have it.
    let scan = scanned(&[(
        "load.py",
        "from github import Github\n\ng = Github()\nrepo = g.get_repo(\"a/b\")\nreadme = repo.get_something_new()\nprint(repo.name.title())\n",
    )]);
    let call = scan
        .external_calls
        .iter()
        .find(|call| call.line == 5)
        .unwrap();
    assert_eq!(call.symbol, "repo.get_something_new");
    assert!(call.detail.as_deref().unwrap().contains("gives back"));
    assert!(!scan.external_calls.iter().any(|call| call.line == 6));
}

#[test]
fn v11_2_the_interfaces_of_the_project_name_the_remote_calls() {
    let scan = scanned(&[
        (
            "api/inbox.proto",
            "service Inbox {\n  rpc SubscribeTaildropInbox(Req) returns (stream Res);\n  rpc Get(Req) returns (Res);\n}\n",
        ),
        (
            "aidl/IManager.aidl",
            "interface IManager {\n  int getUsers();\n}\n",
        ),
        (
            "cmd.go",
            "package main\n\nfunc f(client daemon.InboxClient) {\n\tstream, err := client.SubscribeTaildropInbox(ctx, nil)\n\tstream.Recv()\n\tclient.Get(ctx, nil)\n}\n",
        ),
        (
            "other.go",
            "package main\n\nfunc g() { cache.Get(ctx, nil) }\n",
        ),
        (
            "Config.java",
            "import a.b.IManager;\nclass Config {\n  int users() { return Holder.getService().getUsers(); }\n}\n",
        ),
    ]);
    assert_eq!(
        lines(&scan.external_calls),
        [
            "Config.java:3 rpc call inferred Holder.getService().getUsers -> ? [unresolved]",
            "cmd.go:4 rpc call inferred daemon.InboxClient.SubscribeTaildropInbox -> ? [unresolved]",
            "cmd.go:5 rpc call inferred stream.Recv -> ? [unresolved]",
            "cmd.go:6 rpc call inferred daemon.InboxClient.Get -> ? [unresolved]",
        ]
    );
}

#[test]
fn v11_2_shell_templates_open_connections_and_named_clients_are_reported() {
    let scan = scanned(&[
        (
            "run.mjs",
            "const out = await $`git fetch origin`;\n$('#menu').show();\n",
        ),
        (
            "Dao.java",
            "import java.sql.Connection;\nclass Dao {\n  void f(Connection connection) {\n    runner.tables(connection, 1);\n    Dao d = new Dao(connection);\n  }\n}\n",
        ),
        (
            "Pay.java",
            "class Pay {\n  void f() {\n    HttpUtil.post(url, body);\n    httpServletRequest.getSession();\n  }\n}\n",
        ),
    ]);
    assert_eq!(
        lines(&scan.external_calls)
            .iter()
            .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>(),
        [
            "Dao.java:4 database",
            "Pay.java:3 http",
            "run.mjs:1 process"
        ]
    );
}

#[test]
fn v11_2_a_command_held_in_a_variable_or_an_array_is_reported() {
    let scan = scanned(&[
        (
            "get.sh",
            "if has curl; then DL=\"curl -fsSL\"; else DL=\"wget -qO-\"; fi\n$DL \"$1\"\nCMD=(docker run)\nCMD+=(\"$image\")\n\"${CMD[@]}\"\nK=\"$(command -v kubectl)\"\n$K get pods\nS=\"some text\"\n",
        ),
        (
            "appveyor.yml",
            "install:\n  - ps: Install-Product node 20\n  - sh: |\n      curl https://a.example\n  - npm install\n",
        ),
        (
            "Dockerfile",
            "FROM scratch\nRUN mkdir /x && \\\n    # tools\n    apk update && \\\n    apk add curl\n",
        ),
        (
            "docker-compose.yml",
            "services:\n  db:\n    image: postgres:16\n    icon: https://a.example/logo.png\n",
        ),
    ]);
    let found = lines(&scan.external_calls);
    let mut places = found
        .iter()
        .map(|line| line.split(' ').next().unwrap().to_string())
        .collect::<Vec<_>>();
    places.dedup();
    assert_eq!(
        places,
        [
            "Dockerfile:4",
            "Dockerfile:5",
            "appveyor.yml:2",
            "appveyor.yml:4",
            "appveyor.yml:5",
            "docker-compose.yml:3",
            "get.sh:2",
            "get.sh:5",
            "get.sh:7",
        ]
    );
    for command in ["curl", "wget"] {
        assert!(
            found
                .iter()
                .any(|line| line.starts_with("get.sh:2 ") && line.contains(command))
        );
    }
}

#[test]
fn v11_2_names_that_tell_the_library_need_no_import() {
    let scan = scanned(&[
        (
            "Dao.java",
            "class Dao {\n  void f() {\n    helper.stmt().executeQuery(sql);\n    userRepository.save(user);\n    list.save(user);\n  }\n}\n",
        ),
        (
            "common.py",
            "def f(session):\n    url = 'https://a.example/hosts.json'\n    session.get(url)\n    log.info('https://a.example')\n",
        ),
    ]);
    let found = lines(&scan.external_calls)
        .iter()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            "Dao.java:3 database",
            "Dao.java:4 database",
            "common.py:3 http"
        ]
    );
}

#[test]
fn v11_2_code_the_grammar_does_not_understand_hides_no_call() {
    let scan = scanned(&[(
        "Tiles.cs",
        "using System.Net;\nclass A {\n  I Get(string uri, bool async) {\n    if (!async)\n    {\n      return this.Download(uri);\n    }\n    lock (this.queue) { this.images[uri] = null; }\n    return null;\n  }\n  void Begin() {\n    var request = (HttpWebRequest)WebRequest.Create(uri);\n    // WebRequest.Create(comment);\n    request.BeginGetResponse(r => { });\n  }\n}\n",
    )]);
    let found = lines(&scan.external_calls)
        .iter()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>();
    assert_eq!(found, ["Tiles.cs:12 http", "Tiles.cs:14 http"]);
}

#[test]
fn v11_2_ansible_tasks_eval_and_blocks_of_commands_are_reported() {
    let scan = scanned(&[
        (
            "roles/x/tasks/main.yml",
            "- name: Remove the server\n  openstack.cloud.server:\n    state: absent\n- name: Fetch\n  get_url:\n    dest: /tmp\n- name: Copy\n  copy:\n    src: a\n",
        ),
        (
            "ci.yml",
            "steps:\n  - uses: x/y\n    with:\n      pre_compile: |\n        npm i\n      description: |\n        npm i\n",
        ),
        ("ping.sh", "eval \"bash <(curl -sL a.example) -P\"\n"),
        (
            "undo.ps1",
            "([wmiclass]\"Win32_Process\").Create($command) | Out-Null\n",
        ),
        ("live.js", "wx.request({ url: base })\nWXAPI.goods(1)\n"),
    ]);
    let mut found = lines(&scan.external_calls)
        .iter()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>();
    found.dedup();
    assert_eq!(
        found,
        [
            "ci.yml:5 http",
            "live.js:1 http",
            "live.js:2 http",
            "ping.sh:1 http",
            "ping.sh:1 process",
            "roles/x/tasks/main.yml:2 cloud",
            "roles/x/tasks/main.yml:5 http",
            "undo.ps1:1 process",
        ]
    );
}

/// Calls written from memory, not read from the packages, of the libraries
/// that also work inside the process: the register lists only the names of
/// theirs that communicate, so it could lack some.
#[test]
fn well_known_calls_of_the_mixed_libraries_are_all_reported() {
    for (file, text) in [
        (
            "a.py",
            include_str!("../../../benchmarks/libraries/known_calls.py"),
        ),
        (
            "b.ts",
            include_str!("../../../benchmarks/libraries/known_calls.ts"),
        ),
    ] {
        let scan = scanned(&[(file, text)]);
        let reported = scan
            .external_calls
            .iter()
            .filter(|call| call.evidence != Evidence::Import)
            .map(|call| call.line)
            .collect::<Vec<_>>();
        let missed = (1..)
            .zip(text.lines())
            .filter(|(_, line)| !line.starts_with("import") && !line.starts_with("from"))
            .filter(|(number, _)| !reported.contains(number))
            .collect::<Vec<_>>();
        assert!(missed.is_empty(), "{missed:?}");
    }
}

/// The same for the compiled languages: each part of the files is a program
/// that uses one library, and the lines that communicate end in `// !`.
#[test]
fn well_known_calls_of_the_compiled_languages_are_all_reported() {
    for (name, text) in [
        (
            "go",
            include_str!("../../../benchmarks/libraries/known_calls.go"),
        ),
        (
            "rs",
            include_str!("../../../benchmarks/libraries/known_calls.rs"),
        ),
        (
            "java",
            include_str!("../../../benchmarks/libraries/known_calls.java"),
        ),
        (
            "cs",
            include_str!("../../../benchmarks/libraries/known_calls.cs"),
        ),
    ] {
        let files = text
            .split("// ---\n")
            .enumerate()
            .map(|(number, part)| {
                let head = if name == "go" { "package main\n" } else { "\n" };
                (format!("m{number}.{name}"), format!("{head}{part}"))
            })
            .collect::<Vec<_>>();
        let scan = scanned(
            &files
                .iter()
                .map(|(file, text)| (file.as_str(), text.as_str()))
                .collect::<Vec<_>>(),
        );
        let mut expected = 0;
        for (file, text) in &files {
            for (number, line) in (1..).zip(text.lines()) {
                if !line.ends_with("// !") {
                    continue;
                }
                expected += 1;
                assert!(
                    scan.external_calls.iter().any(|call| {
                        call.evidence != Evidence::Import
                            && call.line == number
                            && call.file == *file
                    }),
                    "{file}:{number} {line}"
                );
            }
        }
        assert!(expected > 50);
    }
}
