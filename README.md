# DeepScannerr

Lists the lines of a project that call something external: HTTP, sockets, databases, queues, mail, cloud services, other processes.

It reads C#, Java, Go, Rust, JavaScript, TypeScript, Python, Bash, PowerShell, cmd and COBOL.

It is a grep with context. It looks for the names of the functions that communicate, library by library, and checks that the project uses that library. There is no compiler, no database and no dependency.

```
$ deepscannerr my-project
src/Jobs/Import.cs:41: [System.Net.Http] var page = await _http.GetStringAsync(url);
tools/release.sh:12: [git] git push origin "$tag"
web/api.ts:8: [axios] return axios.post("/orders", order);
3 calls in 120 files.
5 possible calls not shown: add --all to see them.
14 packages without rules, whose calls are not reported: add --all to see their names.
```

## Use

It needs the .NET 10 SDK.

```bash
dotnet run -c Release --project src -- <folder>
```

| | |
|---|---|
| `<folder>` | the calls found |
| `<folder> --all` | also the *possible* ones, and the names of the packages without rules |
| `--rules` | the rules it uses |

The exit code is 0 when the scan ends and 2 when it cannot start.

## How it decides

1. It reads the files with a known extension and the scripts whose first line is `#!...`, except in `obj`, `node_modules`, `vendor` and `.git`, and blanks the comments.
2. A library is **used** when any file of the project mentions it: an import or, in C# and Rust, its namespace or one of its types.
3. For the libraries used, it reports every `Name(` that is a call and not a declaration.
4. If the name is generic (`Read`, `send`, `get`...), the file itself must mention the library. Otherwise the call is only *possible*: it is counted but not shown.

Scripts have no imports. There a program (`curl`, `git push`) is a call where a command can start, and only possible elsewhere, as in `echo "use curl"`.

## Rules

One text file for each language, in [`rules`](rules):

```
library Dapper                          the name to show, then # the version its names were read from
seen    Dapper                          words that show a file uses it (*Client = any word ending in Client)
names   QueryFirst[Async]               typical names: QueryFirst and QueryFirstAsync
generic Query[Async] requests.get       names that other libraries use too, also with the object they are called on
```

To add a library, add its block: no code changes.

| Language | Libraries | How they were chosen |
|---|---|---|
| C#, Java, Go, Rust, JavaScript and TypeScript, Python | 100 each | the ones that communicate, by how many of about 1,100 open source projects import them |
| Bash, PowerShell, cmd | 100 each | programs and groups of cmdlets, by how many of those projects run them; the end of the cmd list, which few projects use, was chosen by hand |
| COBOL | 25 | interfaces written by hand: COBOL has no packages, and no project was at hand to rank them |

The names come from the source or the documentation of each library. They were then compared with those projects: a name used only in files that import the library is typical, one used much more there than elsewhere is generic, and one that says nothing (`close`, `copy`) was dropped or kept only with its object (`session.get`, `blob.exists`). A name that no project used was dropped too, unless the library would have been left without names.

Java and JavaScript have 109 and 110 more, after a comment that says so. They were chosen by hand, not by use: the libraries that the measured files showed to be missing, and well-known ones of the same kinds. Every name was looked up in the published package. About 50 are used by none of the local projects, so their names could not be compared with real code.

Then there are the parts of the standard library that the list left out, such as `std::net`, and blocks without `seen`: functions built into the language (`fetch`) and names that are enough on their own (`executeQuery`).

## Checking it

```bash
dotnet run --project tests
```

- **The cases** in [`tests/cases`](tests/cases) are small files in which the comment at the end of each line says what must be reported. Any other line must not be.
- **The rules**: every name of every rule must be found.
- **Offline**: the test fails if the program is linked to the parts of .NET that open connections or start processes. `nuget.config` has no package source, so a dependency cannot be added by mistake.

## Measured

A sample of open source files was read line by line, and every external call in them was marked, before running the tool on them. The table counts the marked calls that it finds.

| | Marked calls | Found | With `--all` |
|---|---|---|---|
| Files never used to write the rules, first run | 252 | 171 (68%) | 204 (81%) |
| The same files, after the fixes below | 252 | 234 (93%) | 241 (96%) |
| Other files, used to tune the rules | 585 | 501 (86%) | 515 (88%) |

Expect about 70% of the calls on new code, and about 80% with `--all`. The first run showed three general faults, now fixed: in Go a call alone on its line was lost after a line that ended with `)`, Rust had no rules for `std::net`, and PowerShell lost `& $env:TOOL`. Then the names missing from the covered libraries were added, above all for Google Cloud and GitHub, and more than 100 libraries each for Java and JavaScript, including all those that these files use. The second row is therefore far too kind: it is measured on the files that showed what was missing. On the other files the same libraries added 4 calls.

The same files by language, after the fixes:

| | Marked calls | Found | With `--all` |
|---|---|---|---|
| C# | 46 | 38 (83%) | 39 (85%) |
| Go | 42 | 37 (88%) | 42 (100%) |
| Java | 30 | 30 (100%) | 30 (100%) |
| JavaScript, TypeScript | 54 | 52 (96%) | 53 (98%) |
| Python | 38 | 37 (97%) | 37 (97%) |
| Rust | 15 | 15 (100%) | 15 (100%) |
| PowerShell | 20 | 18 (90%) | 18 (90%) |
| Bash | 7 | 7 (100%) | 7 (100%) |

Few calls for each language: read these as an indication. cmd and COBOL were not measured. Most of what is missing belongs to libraries without rules, or to functions of the project that wrap a call.

## What it does not find

- Libraries without rules. The packages without rules are counted at the end of each scan and listed with `--all`.
- Calls to a function of the project that calls something external further down: only the line that uses the library is reported.
- Code generated from an interface, such as gRPC stubs and Android Binder services: their names are different in every project.
- Methods passed without calling them: `urls.Select(client.GetStringAsync)`.
- It cannot tell a test double or a class of the project that has a method with the same name.

## Licence

[Apache 2.0](LICENSE)
