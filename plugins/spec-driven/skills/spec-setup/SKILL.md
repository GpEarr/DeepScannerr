---
name: spec-setup
description: Set up spec-driven development in the current repository, whatever its language. It detects the stack, then writes into the project's instructions file (CLAUDE.md or AGENTS.md) the "Spec-driven" section that the other skills and the milestone workflow of this plugin read: spec files, language, checks, how a test names the acceptance criterion it proves, the board. Use it when the user asks to set up or adopt spec-driven development, EARS specs, the board or the milestone workflow in a project, or when another skill of this plugin finds no "Spec-driven" section.
---

# Set up spec-driven development in a repository

The plugin works in any language because nothing about the project is written in it. Everything specific lives in one section, `## Spec-driven`, of the project's instructions file: `CLAUDE.md` for Claude Code, `AGENTS.md` for GitHub Copilot and other agents. This skill writes that section.

The section is also the project's **memory**: it requires the `milestone` workflow for every requirement of the spec.

## 1. Stop if the project already has its own copies

Look for `spec-ears` or `spec-board` under `.claude/skills/` or `.github/skills/`, and for `.claude/workflows/milestone.js`, in the repository. If they exist, the project uses its own versions, and they take precedence over this plugin. Tell the user so and stop, unless they ask to move the project onto the plugin. In that case, write the section below and remove the local copies only on their word.

## 2. Detect the stack and propose the values

Read the files at the root, and one level below where there are several projects:

| Found | Checks, in order | How a test names its criterion (`<id>` is e.g. `R3.AC2`) |
|---|---|---|
| `*.sln`, `*.csproj` | `dotnet format --verify-no-changes`; `dotnet build -warnaserror`; `dotnet test` | `[Trait("AC", "<id>")]` (xUnit), `[TestProperty("AC", "<id>")]` (MSTest), `[Property("AC", "<id>")]` (NUnit) |
| `Cargo.toml` | `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace` | a line `// AC: <id>` right above `#[test]` |
| `package.json` | the `lint`, `typecheck` and `test` scripts that exist (`npm run …`, or `pnpm`/`yarn` per the lockfile) | the id at the start of the test name: `test("<id>: …")` or `it("<id>: …")` |
| `pyproject.toml`, `setup.cfg`, `requirements*.txt` | `ruff format --check .`; `ruff check .`; `mypy .` if configured; `pytest` | `@pytest.mark.ac("<id>")`, with the marker registered in the pytest configuration |
| `go.mod` | `gofmt -l .` (must print nothing); `go vet ./...`; `go test ./...` | a line `// AC: <id>` in the doc comment of the test function |
| `pom.xml`, `build.gradle*` | the build's own check and test tasks (`mvn verify`, `./gradlew check`) | `@Tag("<id>")` (JUnit 5) |
| anything else, or nothing yet | ask the user | a comment `AC: <id>` in or right above the test |

Prefer what the repository already uses: its CI workflow, its Makefile or justfile, the scripts in its README. A check the project already runs in CI is the right one.

Also decide:
- **Spec files:** default `docs/spec.md`, with ids `R<n>`. A project may add more files with their own prefix, for example `docs/spec-verification.md` with `V<n>`.
- **Spec language:** the language of the existing spec. Without one, the language the user writes in.
- **Work branch:** `develop` if it exists, else the default branch.
- **Board:** see the `spec-board` skill: a tree of Epic → Feature → PBI → Task, with a `Board` and a `Hierarchy` view. The owner is the repository's owner. The template is a project titled `Scrum board template`, by default under the same owner.

## 3. Write the section into the instructions file

Choose the file by the agents the project uses:
- **Only Claude Code:** `CLAUDE.md`.
- **Only GitHub Copilot or other agents:** `AGENTS.md`, or `.github/copilot-instructions.md` if the project already keeps its instructions there.
- **Both:** `AGENTS.md`, plus a line `@AGENTS.md` in `CLAUDE.md` so that Claude Code reads it too.

If the repository already has one of these files, use it. If it has none and you cannot tell which agents are used, ask.

Show the user the values in a short list, write them, and say they can be changed in the file at any time. If the file does not exist, create it with just this section. If the section exists, update it in place.

```markdown
## Spec-driven

Configuration of the spec-driven plugin. Its skills and its milestone workflow read it, in Claude Code and in GitHub Copilot alike.

- **Spec files:** `docs/spec.md` (ids `R<n>`, criteria `R<n>.AC<m>`)
- **Spec language:** Italian
- **Work branch:** `develop`
- **Checks, in order:** `<command>`; `<command>`; `<command>`
- **Test marker:** `<how a test names its criterion, with <id> as placeholder>`
- **Tests live in:** `<folders>`
- **Board:** GitHub Projects, owner `<owner>`, title `<repository name>`, template `Scrum board template` of `<owner>`
- **Existing board format:** managed

### Rules
- Writing or changing a requirement: use the `spec-ears` skill, which then runs `spec-board`.
- Implementing a requirement: always through the saved workflow `spec-driven:milestone`, with `args: {task: "<id>: <what to build>", context?, complex?, quick?}`, one requirement or part per run (when it answers that the requirement is too large, run each of the `parts` it gives, in order), never by hand in the main session. The owner of this repository asks for it and authorises running it without asking again. The only exceptions are a typo, a change to docs or tooling, a fix of one or two lines, or the user saying in words not to use it.
- Agents without workflows (GitHub Copilot) implement one requirement at a time by following the workflow's phases in order:
  1. **Design:** the criteria, the steps, the tests, the risks.
  2. **Implement.**
  3. **Test:** one test or more per criterion, each with the test marker, then run the checks until they pass.
  4. **Review:** read the diff against every criterion.

  Then report which criteria are met. The commit rules below are the same.
- The workflow commits nothing. When it returns:
  1. Read `ready`, `criteria_met`, `failures`, `untested`, `blocking`.
  2. Read the diff and run the checks.
  3. If it is ready, commit on the work branch, naming the requirement in the message.
  4. Update the board as `spec-board` says.
```

`Existing board format` takes one of two values:
- `managed`: the board and its issues follow this plugin's format.
- `foreign`: the repository already had a board or issues in another format. `spec-board` then only proposes changes and never rewrites an issue on its own. Set this when step 4 finds such issues.

## 4. Check for an existing board

```bash
gh issue list --state all --limit 1000 --json number,title,body
```

If issues have titles like `<id> · …` but bodies without `<!-- spec-id: … -->`, the project already has its own ticket format. Set `Existing board format: foreign` and tell the user.

## 5. Hand back

Tell the user:
- what you detected and wrote;
- that the next step is writing the spec with `spec-ears`, or, if a spec exists, running `spec-board` to build the board from it.
