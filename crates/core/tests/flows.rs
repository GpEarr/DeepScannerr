use std::path::Path;

use deepscannerr_core::query::{self, FlowFormat, FlowKey, MAX_PAGE_BYTES};
use deepscannerr_core::{Scan, scan};
use serde_json::{Value, json};

fn sample() -> Scan {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/flows");
    scan(&root).unwrap()
}

/// A flow of the sample, written out without a limit worth the name.
fn written(key: Value) -> Result<String, String> {
    let key: FlowKey = serde_json::from_value(key).map_err(|error| error.to_string())?;
    query::flow_written(&sample(), &key, 1 << 20, 500)
        .map(|(_, _, written)| written.text)
        .map_err(|error| error.0)
}

/// The flow of the one function of a file, alone.
fn outline_of(function: &str, file: &str) -> String {
    written(json!({"name": function, "path": file, "depth": 0})).unwrap()
}

#[test]
fn an_entrypoint_is_followed_into_the_functions_it_calls() {
    let flow = written(json!({"entrypoint": "POST /orders/<order_id>", "depth": 2})).unwrap();

    // Each function is written out once; one that calls itself is not
    // followed again; a call that leaves the program says where to.
    assert_eq!(
        flow,
        "\
         pay (shop/app.py:10)\n\
         \x20 call shop.repo.Repo\n\
         \x20 call shop.repo.Repo.find  -> Repo.find (shop/repo.py:2)\n\
         \x20   call self.load  -> Repo.load (shop/repo.py:5)\n\
         \x20     return\n\
         \x20   return\n\
         \x20 if order is None:\n\
         \x20   return\n\
         \x20 if order.token == \"…\":\n\
         \x20   call shop.repo.audit  -> audit (shop/repo.py:12)\n\
         \x20     call print\n\
         \x20 loop for line in order.lines:\n\
         \x20   if not line.valid:\n\
         \x20     continue\n\
         \x20   call charge  -> charge (shop/app.py:29)\n\
         \x20     call requests.post  [leaves the program: http https://pay.example.com/charge]\n\
         \x20     if response.status_code == 503 and attempt < 3:\n\
         \x20       call charge  -> charge (shop/app.py:29) (calls itself: already being followed)\n\
         \x20       return\n\
         \x20     call shop.repo.audit  -> audit (shop/repo.py:12) (shown above)\n\
         \x20     return\n\
         \x20 try:\n\
         \x20   call shop.repo.Repo.save  -> Repo.save (shop/repo.py:8)\n\
         \x20     call audit  -> audit (shop/repo.py:12) (shown above)\n\
         \x20 on error IOError as error:\n\
         \x20   call shop.repo.audit  -> audit (shop/repo.py:12) (shown above)\n\
         \x20   raise\n\
         \x20 return\n\
        "
    );
    // The string a condition compares with is not shown.
    assert!(!flow.contains("s3cr3t"));
}

#[test]
fn depth_says_how_far_calls_are_followed() {
    let alone = written(json!({"name": "charge", "depth": 0})).unwrap();
    assert_eq!(
        alone,
        "\
         charge (shop/app.py:29)\n\
         \x20 call requests.post  [leaves the program: http https://pay.example.com/charge]\n\
         \x20 if response.status_code == 503 and attempt < 3:\n\
         \x20   call charge  -> charge (shop/app.py:29) (calls itself: already being followed)\n\
         \x20   return\n\
         \x20 call shop.repo.audit  -> audit (shop/repo.py:12)\n\
         \x20 return\n\
        "
    );
    // One level when nothing is said.
    let one = written(json!({"name": "pay"})).unwrap();
    assert!(one.contains("    call self.load  -> Repo.load (shop/repo.py:5)\n    return\n"));
    assert!(!one.contains("(shop/repo.py:5)\n      return"));
}

#[test]
fn the_code_of_a_file_run_as_a_program_has_a_flow() {
    assert_eq!(
        written(json!({"entrypoint": "main", "path": "shop"})).unwrap(),
        "\
         shop/app.py:37\n\
         \x20 call flask.Flask\n\
         \x20 call flask.Flask.route\n\
         \x20 if __name__ == \"…\":\n\
         \x20   call flask.Flask.run\n\
        "
    );
}

/// `elif` is one more arm, the `else` of a loop runs after it, and the `else` of a
/// `try` belongs to what is tried.
#[test]
fn python_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("f", "a.py"),
        "\
         f (a.py:1)\n\
         \x20 call a\n\
         \x20 if a(x):\n\
         \x20   call b\n\
         \x20 else if c:\n\
         \x20   call d\n\
         \x20 else:\n\
         \x20   call e\n\
         \x20 call g\n\
         \x20 loop for i in g():\n\
         \x20   call h\n\
         \x20 call z\n\
         \x20 loop while k():\n\
         \x20   call k\n\
         \x20   break\n\
         \x20 try:\n\
         \x20   call m\n\
         \x20   call n\n\
         \x20 on error (ValueError, KeyError) as error:\n\
         \x20   call Other\n\
         \x20   raise Other(\"…\") from error\n\
         \x20 finally:\n\
         \x20   call o\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call p\n\
         \x20   case _:\n\
         \x20     call q\n\
         \x20 call open\n\
         \x20 call r\n\
         \x20 return\n\
        "
    );
}

/// What the condition of a `do … while` calls is called after the body.
#[test]
fn typescript_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("f", "a.ts"),
        "\
         f (a.ts:1)\n\
         \x20 call a\n\
         \x20 if a(x):\n\
         \x20   call b\n\
         \x20 else if c:\n\
         \x20   call d\n\
         \x20 else:\n\
         \x20   call e\n\
         \x20 call g\n\
         \x20 loop for (const i of g()):\n\
         \x20   call h\n\
         \x20 loop for (let i = 0; i < 3; i++):\n\
         \x20   continue\n\
         \x20 loop while (k()):\n\
         \x20   call k\n\
         \x20   break\n\
         \x20 loop do while m():\n\
         \x20   call l\n\
         \x20   call m\n\
         \x20 try:\n\
         \x20   call n\n\
         \x20 on error error:\n\
         \x20   call Error\n\
         \x20   throw new Error(\"…\")\n\
         \x20 finally:\n\
         \x20   call o\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call p\n\
         \x20   default:\n\
         \x20     call q\n\
         \x20 call r\n\
         \x20 return\n\
        "
    );
}

/// A switch on a value, on a type, and a `select`.
#[test]
fn go_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("f", "a.go"),
        "\
         f (a.go:3)\n\
         \x20 call a\n\
         \x20 if err != nil:\n\
         \x20   return\n\
         \x20 else if c:\n\
         \x20   call d\n\
         \x20 else:\n\
         \x20   call e\n\
         \x20 call g\n\
         \x20 loop for i := range g():\n\
         \x20   call h\n\
         \x20 loop for:\n\
         \x20   break\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call p\n\
         \x20   default:\n\
         \x20     call q\n\
         \x20 switch y:\n\
         \x20   case int:\n\
         \x20     call s\n\
         \x20 switch:\n\
         \x20   case m := <-ch:\n\
         \x20     call t\n\
         \x20   default:\n\
         \x20 call u\n\
         \x20 return\n\
        "
    );
}

/// A try with resources, and both ways of writing a `switch`.
#[test]
fn java_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("f", "A.java"),
        "\
         A.f (A.java:2)\n\
         \x20 call a\n\
         \x20 if a(x):\n\
         \x20   call b\n\
         \x20 else if c:\n\
         \x20   call d\n\
         \x20 else:\n\
         \x20   call e\n\
         \x20 call g\n\
         \x20 loop for (int i : g()):\n\
         \x20   call h\n\
         \x20 loop for (int i = 0; i < 3; i++):\n\
         \x20   continue\n\
         \x20 loop while (k()):\n\
         \x20   call k\n\
         \x20   break\n\
         \x20 loop do while m():\n\
         \x20   call l\n\
         \x20   call m\n\
         \x20 try:\n\
         \x20   call open\n\
         \x20   call n\n\
         \x20 on error IOException | RuntimeException error:\n\
         \x20   call X\n\
         \x20   throw new X(\"…\")\n\
         \x20 finally:\n\
         \x20   call o\n\
         \x20 try:\n\
         \x20   call n\n\
         \x20 on error Exception e:\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call p\n\
         \x20   default:\n\
         \x20     call q\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call p\n\
         \x20   default:\n\
         \x20     call q\n\
         \x20 return\n\
        "
    );
}

/// A `catch` with a filter, one that catches everything, and a `switch` expression.
#[test]
fn csharp_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("F", "A.cs"),
        "\
         A.F (A.cs:2)\n\
         \x20 call A1\n\
         \x20 if A1(x):\n\
         \x20   call B\n\
         \x20 else if c:\n\
         \x20   call D\n\
         \x20 else:\n\
         \x20   call E\n\
         \x20 call G\n\
         \x20 loop foreach (var i in G()):\n\
         \x20   call H\n\
         \x20 loop for (int i = 0; i < 3; i++):\n\
         \x20   continue\n\
         \x20 loop while (K()):\n\
         \x20   call K\n\
         \x20   break\n\
         \x20 loop do while M():\n\
         \x20   call L\n\
         \x20   call M\n\
         \x20 try:\n\
         \x20   call N\n\
         \x20 on error (IOException error) when (error.X):\n\
         \x20   call X\n\
         \x20   throw new X(\"…\")\n\
         \x20 on error:\n\
         \x20 finally:\n\
         \x20   call O\n\
         \x20 switch x:\n\
         \x20   case 1:\n\
         \x20     call P\n\
         \x20   default:\n\
         \x20     call Q\n\
         \x20 switch x:\n\
         \x20   1:\n\
         \x20     call R\n\
         \x20   _:\n\
         \x20     call S\n\
         \x20 return\n\
        "
    );
}

/// `if let`, `match`, and `?`, which returns the error of the call before it.
#[test]
fn rust_branches_loops_and_handlers_are_read() {
    assert_eq!(
        outline_of("f", "a.rs"),
        "\
         f (a.rs:1)\n\
         \x20 call a\n\
         \x20 call c\n\
         \x20 if a(x):\n\
         \x20   call b\n\
         \x20 else if let Some(v) = c():\n\
         \x20   call d\n\
         \x20 else:\n\
         \x20   call e\n\
         \x20 call g\n\
         \x20 loop for i in g():\n\
         \x20   call h\n\
         \x20 loop while k():\n\
         \x20   call k\n\
         \x20   break\n\
         \x20 loop:\n\
         \x20   continue\n\
         \x20 switch x:\n\
         \x20   1:\n\
         \x20     call p\n\
         \x20   2 | 3:\n\
         \x20     call q\n\
         \x20   _:\n\
         \x20     call r\n\
         \x20 call s (returns its error)\n\
         \x20 call t (returns its error)\n\
         \x20 call E::new\n\
         \x20 call Err\n\
         \x20 return\n\
        "
    );
}

#[test]
fn a_flow_is_drawn_as_a_mermaid_chart() {
    let chart = written(json!({"name": "charge", "format": "mermaid"})).unwrap();

    // A subgraph for each function, a dotted link from a call to the
    // function it goes into, and a different shape for a call that leaves
    // the program.
    assert_eq!(
        chart,
        "\
         flowchart TD\n\
         \x20 subgraph g1[\"charge (shop/app.py:29)\"]\n\
         \x20   n1([\"start\"])\n\
         \x20   n3[(\"requests.post · http https://pay.example.com/charge\")]\n\
         \x20   n1 --> n3\n\
         \x20   n4{\"response.status_code == 503 and attempt #lt; 3\"}\n\
         \x20   n3 --> n4\n\
         \x20   n5[[\"charge\"]]\n\
         \x20   n4 -->|\"yes\"| n5\n\
         \x20   n5 --> n2\n\
         \x20   n6[[\"shop.repo.audit\"]]\n\
         \x20   n4 -->|\"no\"| n6\n\
         \x20   n6 --> n2\n\
         \x20   n2([\"end\"])\n\
         \x20 end\n\
         \x20 subgraph g2[\"audit (shop/repo.py:12)\"]\n\
         \x20   n7([\"start\"])\n\
         \x20   n9[\"print\"]\n\
         \x20   n7 --> n9\n\
         \x20   n9 --> n8\n\
         \x20   n8([\"end\"])\n\
         \x20 end\n\
         \x20 n5 -.-> n1\n\
         \x20 n6 -.-> n7\n\
        "
    );
}

#[test]
fn a_question_that_names_no_single_flow_is_answered_with_how_to_ask() {
    let neither = written(json!({})).unwrap_err();
    assert!(neither.contains("give either `entrypoint`"), "{neither}");
    let both = written(json!({"entrypoint": "main", "name": "f"})).unwrap_err();
    assert!(both.contains("give either `entrypoint`"), "{both}");

    let several = written(json!({"name": "f"})).unwrap_err();
    assert!(several.starts_with("5 functions fit \"f\": "), "{several}");
    assert!(several.contains("A.f (A.java:2)"), "{several}");
    assert!(several.contains("Give more of the name, or `path`"));

    let unknown = written(json!({"name": "missing"})).unwrap_err();
    assert!(
        unknown.contains("no function named \"missing\""),
        "{unknown}"
    );
    let nowhere = written(json!({"entrypoint": "/nowhere"})).unwrap_err();
    assert!(nowhere.contains("list_entrypoints"), "{nowhere}");

    let deep = written(json!({"name": "pay", "depth": 6})).unwrap_err();
    assert!(deep.contains("`depth` is at most 5"), "{deep}");
    let format = written(json!({"name": "pay", "format": "svg"})).unwrap_err();
    assert!(format.contains("unknown variant"), "{format}");
}

#[test]
fn an_answer_is_cut_to_the_size_of_a_page_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = String::from("def long():\n");
    for step in 0..400 {
        source.push_str(&format!("    if check_{step}():\n        do_{step}()\n"));
    }
    std::fs::write(dir.path().join("long.py"), source).unwrap();
    let scan = scan(dir.path()).unwrap();

    for format in [FlowFormat::Outline, FlowFormat::Mermaid] {
        let key = FlowKey {
            name: Some("long".to_string()),
            format,
            ..FlowKey::default()
        };
        let answer = query::flow(&scan, &key).unwrap();
        assert_eq!(answer["truncated"], true);
        assert!(answer["note"].as_str().unwrap().contains("smaller `depth`"));
        assert!(answer.to_string().len() <= MAX_PAGE_BYTES, "{format:?}");
    }

    // A short flow is whole, and says where it starts.
    let short = query::flow(
        &sample(),
        &FlowKey {
            entrypoint: Some("POST /orders/<order_id>".to_string()),
            ..FlowKey::default()
        },
    )
    .unwrap();
    assert_eq!(short["truncated"], false);
    assert_eq!(short["note"], Value::Null);
    assert_eq!(short["functions"], 5);
    assert_eq!(
        short["start"],
        json!({
            "file": "shop/app.py",
            "line": 10,
            "function": "pay",
            "entrypoint": {
                "file": "shop/app.py",
                "line": 9,
                "kind": "http_route",
                "name": "POST /orders/<order_id>",
            },
        })
    );
}
