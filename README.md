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
4. If the name is generic (`Read`, `send`, `get`...), something must show that it is the library's: the file mentions the library, or the object of the call (`cache` in `cache.get(`) is a word of another file that does. Otherwise the call is only *possible*: it is counted but not shown.
5. In a file that imports a library, the names it gives to the file and the variables made from them are followed: `import redis`, then `cache = redis.Redis()`, then `cache.anything(`. A call on them is reported even if the rules do not have its name: as found if the name starts with a verb such as `get`, `send` or `create`, as *possible* otherwise.

Steps 4 and 5 use words, not types: two objects with the same name in two files are taken for the same one. This adds lines that are not calls, and is preferred to missing one.

Scripts have no imports. There a program (`curl`, `git push`) is a call where a command can start, and only possible elsewhere, as in `echo "use curl"`.

## Rules

One text file for each language, in [`rules`](rules):

```
library Dapper                          the name to show, then # the version its names were read from
seen    Dapper                          words that show a file uses it (*Client = any word ending in Client)
names   QueryFirst[Async]               typical names: QueryFirst and QueryFirstAsync
generic Query[Async] requests.get       names that other libraries use too, also with the object they are called on
generic List* *Command                  every name that starts with List or ends in Command
complete                                the names are all those that communicate: step 5 is not needed
```

`complete` is for the modules that do much more than communicate, such as `os` and `net`: without it every call on them, such as `os.getcwd()`, would be reported as possible.

A name with `*` counts only in the files that mention the library. It is for the interfaces with hundreds or thousands of functions, such as the cloud services, where one line says what thousands of names would: 86 libraries have some.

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

| New files, never seen before their measure | Marked calls | Found | With `--all` |
|---|---|---|---|
| **Third measure** | 165 | 136 (82%) | 148 (90%) |
| Second measure | 211 | 159 (75%) | 178 (84%) |
| First measure | 310 | 217 (70%) | 228 (74%) |

**On a new project expect about 82%, and about 90% with `--all`.** Each row is of 73 projects with 300 to 5,000 stars, drawn at random, and says what the tool found the first time that it met them. It varies much from project to project: for the first row the plausible range is 68% to 93%, and 79% to 96% with `--all`. It comes from 343 files; 35 of the projects have marked calls.

The program and the rules of the second measure find 125 (76%) of the 165 calls of the first row, and 135 (82%) with `--all`. The difference comes from following the objects from file to file and from the imports (steps 4 and 5) and from completing the names. The price is in the lines: in the same files 792 are reported, 424 before, and 595 (75%) of them are not marked as calls.

Of the 29 calls missed in the third measure:

- 15 belong to libraries, programs and functions of the system or the language without rules, and `--all` does not show them;
- 11 have a name missing from a library that has rules, 9 of them the same one, `assert` of `assert_cmd`: `--all` shows them all;
- 2 call `fetch` through a variable with another name, and 1 is a program started by a function of the script, which `--all` shows.

So of the 150 calls to what has rules it found 136 (91%), and 148 (99%) with `--all`.

After it, those names were added, and with them the names of the same kind that the other libraries lacked: about 700, nearly all classes that open a connection, such as `SQLServerDataSource`. The same files now give 151 of 165 (92%), and the older ones, 874 calls, 724 instead of 723. **These files are not new any more: 92% is not the figure to expect on a new project.** The gain there will be smaller.

One of the 73 projects, with minified files of megabytes, filled the memory and stopped the program. This was corrected after the measure, and changed no figure.

The three measures together, by language:

| | Marked calls | Found | With `--all` |
|---|---|---|---|
| JavaScript, TypeScript | 138 | 129 (93%) | 132 (96%) |
| Python | 137 | 86 (63%) | 89 (65%) |
| Bash | 133 | 117 (88%) | 124 (93%) |
| PowerShell | 96 | 69 (72%) | 69 (72%) |
| Rust | 56 | 24 (43%) | 42 (75%) |
| Go | 47 | 23 (49%) | 31 (66%) |
| Java | 46 | 39 (85%) | 40 (87%) |
| C# | 33 | 25 (76%) | 27 (82%) |

Few calls and few projects for each language: read these as an indication. In Python 46 of the 51 calls missed are in two files, each of which uses a library without rules. cmd had no marked calls, and COBOL was not measured.

## What it does not find

- Libraries without rules. The packages without rules are counted at the end of each scan and listed with `--all`.
- Calls to a function of the project that calls something external further down: only the line that uses the library is reported.
- Code generated from an interface, such as gRPC stubs and Android Binder services: their names are different in every project.
- Methods passed without calling them, and functions received as a parameter: `urls.Select(client.GetStringAsync)`.
- It cannot tell a test double or a class of the project that has a method with the same name.

## Licence

[Apache 2.0](LICENSE)
