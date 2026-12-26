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
generic List* *Command                  every name that starts with List or ends in Command
```

A name with `*` counts only in the files that mention the library. It is for the interfaces with hundreds or thousands of functions, such as the cloud services, where one line says what thousands of names would: 85 libraries have some.

To add a library, add its block: no code changes.

| Language | Libraries | How they were chosen |
|---|---|---|
| C#, Java, Go, Rust, JavaScript and TypeScript, Python | 100 each | the ones that communicate, by how many of about 1,100 open source projects import them |
| Bash, PowerShell, cmd | 107, 102, 100 | programs and groups of cmdlets, by how many of those projects run them; the end of the cmd list, which few projects use, was chosen by hand |
| COBOL | 25 | interfaces written by hand: COBOL has no packages, and no project was at hand to rank them |

The names come from the source or the documentation of each library. They were then compared with those projects: a name used only in files that import the library is typical, one used much more there than elsewhere is generic, and one that says nothing (`close`, `copy`) was dropped or kept only with its object (`session.get`, `blob.exists`). Among the names that no project used, those that start with a verb of communication (`send`, `fetch`, `query`, `list`...) and belong to no other library were kept.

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

Files of open source projects were read line by line, and every external call in them was marked, by readers who did not see what the tool finds. The table counts the marked calls that it finds.

| | Marked calls | Found | With `--all` |
|---|---|---|---|
| New files, first run | 310 | 217 (70%) | 228 (74%) |
| The same files, after completing the libraries and adding nine | 310 | 252 (81%) | 261 (84%) |
| Older files, whose missing calls were added to the rules | 252 | 234 (93%) | 241 (96%) |
| Older files, used to tune the rules | 585 | 505 (86%) | 519 (89%) |

**Only the first row says what to expect on a new project: about 70%.** The rules have been completed since, so a new project should do better, but by how much is not known: only other new files can tell. The second row does not, because its missing calls were known.

The new files are 334, of 73 projects with 300 to 5,000 stars, drawn at random; 34 of the projects have marked calls. The result varies much from project to project: in the first run the plausible range was 46% to 89%. One project has 65 calls, all found, and one file has 37, all missed.

Of the 58 calls still missed, 37 are the COM calls in that one file. The others belong to libraries without rules, or are functions of the project that wrap a call.

Of the 420 lines now reported in the new files, 157 (37%) are not marked as calls.

The new files by language:

| | Marked calls | Found in the first run | Found now |
|---|---|---|---|
| JavaScript, TypeScript | 91 | 89 (98%) | 89 (98%) |
| Python | 61 | 24 (39%) | 24 (39%) |
| PowerShell | 55 | 32 (58%) | 52 (95%) |
| Bash | 38 | 33 (87%) | 37 (97%) |
| Go | 28 | 12 (43%) | 21 (75%) |
| Rust | 20 | 11 (55%) | 13 (65%) |
| Java | 13 | 13 (100%) | 13 (100%) |
| C# | 4 | 3 (75%) | 3 (75%) |

Few calls and few projects for each language: read these as an indication. Python is all found except for the file of COM calls. cmd had no marked calls, and COBOL was not measured.

## What it does not find

- Libraries without rules. The packages without rules are counted at the end of each scan and listed with `--all`.
- Calls to a function of the project that calls something external further down: only the line that uses the library is reported.
- Code generated from an interface, such as gRPC stubs and Android Binder services: their names are different in every project.
- Methods passed without calling them: `urls.Select(client.GetStringAsync)`.
- It cannot tell a test double or a class of the project that has a method with the same name.

## Licence

[Apache 2.0](LICENSE)
