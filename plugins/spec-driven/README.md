# spec-driven

A Claude Code plugin for spec-driven development in any language. Each requirement:

- gets acceptance criteria in EARS form and an approximate flow diagram;
- becomes a ticket on a scrum board in GitHub Projects;
- is built test-first by a workflow in which Opus designs and reviews, and Sonnet implements and tests.

| Part | What it does |
|---|---|
| `spec-setup` skill | Detects the stack (.NET, Rust, Node, Python, Go, Java, …) and writes the `## Spec-driven` section of the project's `CLAUDE.md`. The section holds the spec files, the spec language, the checks, how a test names its criterion, and the board. It also makes the milestone workflow the rule for implementing the spec. |
| `spec-ears` skill | Writes or changes a requirement: an id, EARS criteria (English or Italian templates, others by translation), a Mermaid flow, open questions. Then runs `spec-board`. |
| `spec-board` skill | Turns every requirement into a GitHub issue on the repository's board (`Backlog`, `Sprint`, `Done`) and keeps them in step with the spec, using only the `gh` CLI. New boards are copied from a `Scrum board template` project. |
| `spec-driven:milestone` workflow | Carries one requirement from design to tested code: Opus analyses it and writes a short design (a second pass only on the doubts the analysis names), one Sonnet agent writes the code, one test or more per criterion marked with its id, and the docs, and Opus reviews the change against the criteria; a review after a fix checks only the fix. `quick: true` skips the design for a small fix, and a requirement too large for one run comes back split into parts. It commits nothing. |

Nothing about the project is written in the plugin: every project-specific value lives in the project's `CLAUDE.md`. If a repository has its own `.claude/skills/spec-ears`, `.claude/skills/spec-board` or `.claude/workflows/milestone.js`, the plugin defers to them.

## Install

The plugin lives in the DeepScannerr repository, which is also its marketplace:

```
/plugin install spec-driven --marketplace GpEarr/DeepScannerr
```

In the desktop app: click + next to the prompt box, then Plugins, Add marketplace with `GpEarr/DeepScannerr`, then Add plugin.

### GitHub Copilot

The same repository is a Copilot marketplace too (`.github/plugin/marketplace.json`). With the Copilot CLI:

```bash
copilot plugin marketplace add GpEarr/DeepScannerr
copilot plugin install spec-driven@deepscannerr
```

In VS Code: *Chat: Manage Plugin Marketplaces* → *Add Marketplace…* → `GpEarr/DeepScannerr`, then install `spec-driven` from *Customize*.

Copilot gets the three skills, which follow the Agent Skills format: a `SKILL.md` with `name` and `description` in each folder of `skills/`. It does not get the `milestone` workflow, because Copilot has no workflows. The configuration written by `spec-setup` tells Copilot to follow the workflow's phases by hand.

To try it from a checkout of DeepScannerr:

```bash
claude --plugin-dir plugins/spec-driven
```

## Use

1. In the repository: *"set up spec-driven"*. The `spec-setup` skill writes the configuration into `CLAUDE.md` (Claude Code), `AGENTS.md` (Copilot), or both.
2. *"Write the spec for …"*. `spec-ears` writes the requirements, and `spec-board` creates the board and the tickets.
3. *"Implement R1"*. The session runs `spec-driven:milestone` with `{task: "R1: …"}`, checks the result, commits, and updates the ticket.

## Requirements

- `gh` authenticated with access to the repository's issues and to the owner's GitHub Projects. For projects owned by a user account, that typically means a classic token with the `project` scope.
- One manual step per owner, the first time: `gh` cannot edit the options of the `Status` field or create views. So the `Scrum board template` needs its `Status` options renamed to `Backlog`, `Sprint`, `Done` (unless it was copied from a board that has them), and a Board view added by hand. Every board copied from it afterwards has both.
