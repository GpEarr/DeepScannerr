# The register of the covered libraries

`crates/core/rules/libraries/` lists the libraries whose published package was read, one per line: package, version, category, what is reported (`every` function or only the `named` ones), modules, names. The rules in `crates/core/rules/*.toml` come first; the register reports what no rule names.

- `every`: the library exists to communicate. All its public functions and methods are reported, and the classes that communicate; the other classes are values and errors.
- `named`: the library also works inside the process (`mixed.py` lists these). Only the names that communicate are reported.
- `unread.txt`: the modules of the rules whose package was not read. A test fails when a module of the rules is neither here nor in the register.

The packages are downloaded and read, never installed or run. `<work>` is a directory outside the repository, `NODE_TOOLS` one with the npm packages `acorn`, `acorn-walk` and `typescript`.

| Step | Python | npm |
|---|---|---|
| Download the packages of `names.json` | `fetch.py pypi names.json <work>/pypi` | `fetch.py npm names.json <work>/npm` |
| What each function calls | `py_facts.py <work>/pypi <work>/pyf` | `js_facts.mjs <work>/npm <work>/jsf` |
| The public API | `py_api.py <work>/pypi <work>/py-api.json` | `dts.mjs <work>/dts.json <work>/npm [<types>]` |
| The names that end up communicating | `derive_py.py <work>/pyf <work>/py-names.json <work>/pyf`, and again with `NOQ=1` to `<work>/py-strict.json` | `derive_js.py <work>/jsf <work>/js-names.json <work>/jsf` |
| Join them | `truth.py py <work>` | `truth.py js <work>` |
| Write the register | `register.py py <work> <register>/python.txt` | `register.py js <work> <register>/javascript.txt` |
| List what was not read | `unread.py` | |
| Check | `check.py py <work> out.json` | `check.py js <work> out.json` |

For Go, Java, C# and Rust, whose types tell what a method belongs to, every library is `named`:

| Step | Go | Rust | Java | C# |
|---|---|---|---|---|
| Download | `fetch_go.py <dir> <map>` | `fetch_rust.py <dir> <map>` | `fetch_java.py <dir> <map>` | `fetch_cs.py <dir> <map>` |
| What each function reaches | `gofacts` (Go) | `rustfacts` (Rust) | `JavaFacts.java` (needs `asm.jar`) | `cs_facts.py` (needs `dnfile`, its directory in `DNFILE`) |
| Write the register | `typed.py go <facts> <map> <out>` | `typed.py rust <facts> <map> <out> <crates>` | `typed.py java <facts> <map> <out>` | `typed.py csharp <facts> <map> <out>` |
| Check | `check_typed.py go <facts> <work> <out.json>` | the same | the same | the same |

The readers of Go, Rust and C# take a third argument, a file with the modules of the rules, one per line: a call to one of these counts as reaching a connection. `typed.py` reads `mixed.py` for the libraries that also work inside the process. `known.py` prints the calls of `known_calls.{go,rs,java,cs}`, written from memory, that are not reported.

`check.py` writes a program that uses every public name of every library, scans it with the built executable and lists what is not reported. `known_calls.py` and `known_calls.ts` hold calls written from memory of the `named` libraries, where a list could lack something.
