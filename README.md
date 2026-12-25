# DeepScannerr

Lists the lines of a C# project that call something external: HTTP, sockets, databases, mail, cloud storage, other processes.

It is a grep with context. It looks for the names of the methods that communicate, taken from the libraries themselves, and checks that the project uses that library. There is no compiler, no database and no dependency.

```
$ deepscannerr my-project
src/Jobs/Import.cs:41: [System.Net.Http] var page = await _http.GetStringAsync(url);
src/Jobs/Import.cs:58: [EF Core] await db.SaveChangesAsync(token);
2 calls in 120 files.
3 possible calls not shown: add --all to see them.
Packages without rules, whose calls are not reported: AWSSDK.S3, RabbitMQ.Client
```

## Use

It needs the .NET 10 SDK.

```bash
dotnet run -c Release --project src -- <folder>
```

| | |
|---|---|
| `<folder>` | the calls found |
| `<folder> --all` | also the *possible* ones: generic names (`Read`, `Send`...) in a file that never mentions the library |
| `--rules` | the rules it uses |

The exit code is 0 when the scan ends and 2 when it cannot start.

## How it decides

1. It reads `.cs`, `.razor`, `.cshtml`, `.csproj` and `.props` files, except in `bin`, `obj`, `node_modules` and `.git`, and blanks the comments.
2. A library is **used** when any file mentions one of its namespaces or types.
3. For the libraries used, it reports every `Name(` that is a call and not a declaration, and every `new Client(`.
4. If the name is generic, the file itself must mention the library. Otherwise the call is only *possible*, and it is counted but not shown.

## Rules

One text file for each library, in [`rules/csharp`](rules/csharp):

```
library Dapper
seen    Dapper                          words that show a file uses it (*Client = any word ending in Client)
new     ...                             types whose construction is reported
names   QueryFirst[Async]               typical names: QueryFirst and QueryFirstAsync
generic Query[Async] Execute[Async]     names that other libraries use too
```

There are ten: Process, System.Net.Http, sockets (with DNS, ping, WebSocket and SMTP), EF Core, SqlClient, StackExchange.Redis, Npgsql, Dapper, MailKit and Azure.Storage.Blobs. To add one, add a file: no code changes.

## Checking it

```bash
dotnet run --project tests
```

- **The cases** in [`tests/cases`](tests/cases) are small C# files in which the comment at the end of each line says what must be reported. Any other line must not be.
- **The rules**: every name of every rule must be found.
- **Offline**: the test fails if the program is linked to the parts of .NET that open connections or start processes. `nuget.config` has no package source, so a dependency cannot be added by mistake.

## Measured

On 100 files drawn from 10 open source projects, read whole by AI agents that did not see the results:

| | Found |
|---|---|
| Calls through the ten libraries | 46 of 47 (47 with `--all`) |
| Calls through any library | 59 of 108 (67 with `--all`) |

48 of the 209 lines reported (23%) match no call marked in the reading.

The first version of these rules found 41 of the 47: five were added after seeing those misses, so 46 is not a measure on unseen code.

## What it does not find

- Libraries without rules. The packages without rules are listed at the end of each scan, but not the parts of .NET without rules, such as `System.Data.Common` or named pipes.
- Synchronous LINQ on a `DbSet` (`First()`, `ToList()`): the names are those of lists in memory.
- Methods passed without calling them: `urls.Select(client.GetStringAsync)`.
- It cannot tell a test double or a class of the project that has a method with the same name.

## Licence

[Apache 2.0](LICENSE)
