---
name: spec-ears
description: Write or change a project's specification so that each requirement has an id, acceptance criteria in EARS form and an approximate Mermaid flow diagram, in any language and for any stack. Use it whenever the user creates, adds, rewrites or refines a spec, a requirement, a feature or a user story ("write the spec", "add a requirement", "scrivi le spec", "aggiungi un requisito"), and before running the milestone workflow on a requirement without EARS criteria.
---

# Specs with EARS acceptance criteria and a flow diagram

## 0. Read the project's configuration

Read the `## Spec-driven` section of the project's instructions file (`CLAUDE.md` or `AGENTS.md`). It gives:
- the spec files and their id prefixes (default: `docs/spec.md`, `R<n>`);
- the spec language;
- the test marker.

If the section is missing, run the `spec-setup` skill first.

**If the repository has its own `spec-ears` under `.claude/skills/` or `.github/skills/`, use that one instead and stop here.** The project's copy takes precedence over the plugin.

Every requirement must leave this skill with three things:

1. An id.
2. Acceptance criteria in EARS form.
3. An approximate flow diagram.

The milestone workflow builds from the criteria, tests each one and reviews against them. A vague criterion becomes vague code.

## Steps

1. **Read first.** Read the spec file, or create it from the skeleton below if it is missing. Read the code only where the requirement touches something that already exists. Find the next free id. Requirements are `<P>1, <P>2, ...`, where `<P>` is the file's prefix. Criteria are `<P><n>.AC1, <P><n>.AC2, ...`.
2. **Ask only what blocks.** If you cannot write a testable criterion without a missing fact, ask the user in one short message. Examples: a limit, what happens on an error, who may do what. Where a sensible default exists, use it and list it under the open questions instead of asking.
3. **Write the requirement** in the format below, in the spec language.
4. **Write the criteria** following the EARS rules below.
5. **Draw the flow** following the diagram rules below.
6. **Check** with the checklist at the end.
7. **Update the board.** Run the `spec-board` skill. It turns each requirement into a GitHub issue and writes the ticket line.
8. **Hand back.** Tell the user what you wrote, in a few lines, with the link to the board, and how to implement a requirement: the workflow `spec-driven:milestone` with `task: "<id>: ..."`. Agents without workflows follow its phases as the configuration says. Do not start it unless the user asks.

## Format of a requirement

The labels are fixed per language, because `spec-board` and the milestone workflow read them. Use the column of the spec language. For another language, translate the English column once, and keep that translation in every requirement of the project.

| English | Italian |
|---|---|
| Status: `to do` / `in progress` / `done` | Stato: `da fare` / `in corso` / `fatto` |
| Priority: `P0` / `P1` / `P2` | Priorità: `P0` / `P1` / `P2` |
| Ticket | Ticket |
| Goal | Obiettivo |
| Out of scope | Fuori ambito |
| Acceptance criteria | Criteri di accettazione |
| Flow (approximate) | Flusso (approssimato) |
| Open questions | Domande aperte |
| *(removed)* | *(rimosso)* |

In English:

````markdown
## R<n> — <short title>

**Status:** to do
**Priority:** P1
**Goal:** <who needs what, and why, in one or two sentences>
**Out of scope:** <what this requirement does not cover>

### Acceptance criteria

- **R<n>.AC1** — **When** <trigger>, the system **shall** <response>.
- **R<n>.AC2** — **If** <unwanted condition>, **then** the system **shall** <response>.

### Flow (approximate)

```mermaid
flowchart TD
    ...
```

### Open questions

- <a default you chose and the alternative, or "none">
````

Two fields need a word:
- **Priority:** `P0` means must have, `P1` important but not blocking, `P2` to keep in mind in the design.
- **Ticket:** `spec-board` writes the `**Ticket:** #<n>` line. Leave it out of a new requirement.

## EARS: the five templates

Use one template per criterion. Write the keywords in bold. Always name the system the same way, for example *the system*, *the application* or *the API*.

| Type | When to use it | English | Italian |
|---|---|---|---|
| Ubiquitous | always true | The system **shall** <response>. | L'applicazione **deve** <response>. |
| Event-driven | reaction to an event | **When** <trigger>, the system **shall** <response>. | **Quando** <trigger>, l'applicazione **deve** <response>. |
| State-driven | true while in a state | **While** <state>, the system **shall** <response>. | **Mentre** <state>, l'applicazione **deve** <response>. |
| Unwanted behaviour | errors, failures, bad input | **If** <condition>, **then** the system **shall** <response>. | **Se** <condition>, **allora** l'applicazione **deve** <response>. |
| Optional feature | only where a feature or configuration is present | **Where** <feature> is included, the system **shall** <response>. | **Dove** <feature> è presente, l'applicazione **deve** <response>. |

You can combine them in the fixed order *Where → While → When/If*. Example: **While** a sandbox is running, **when** the user presses "Stop", the system **shall** stop it within 10 seconds.

### Rules for the criteria
- **One "shall" (deve) per criterion.** Two responses means two criteria.
- **Testable.** Each criterion names something you can observe: what is shown, saved, returned or refused. A test must fail when it is not true.
- **No vague words.** Avoid *fast*, *easy*, *intuitive*, *robust*, *appropriate*, *etc.* and *if possible*. Use numbers and units instead (*within 2 seconds*, *at most 100 entries*).
- **What, not how.** Describe the behaviour, not the class, the framework or the screen layout. The exception is a layout the user asked for explicitly.
- **Errors count.** For every input or external call in the flow, write at least one **If … then** criterion: invalid input, something missing, a refused permission, a timeout.
- **Never renumber.** Keep the ids of an existing requirement. Mark a removed criterion with ~~strikethrough~~ and *(removed)*, so tests and commits that name it still make sense. New criteria take the next free number.

## The flow diagram

- Use Mermaid `flowchart TD`. GitHub renders it.
- Keep it **approximate**: the main path, the decisions and the error branches. Use about 15 nodes at most. It is a sketch to agree on the behaviour, not a design of the code.
- Use rounded nodes `([...])` for start and end, `{...}` for decisions, `[...]` for steps.
- Every **If … then** criterion has a branch in the diagram. Put its id in the edge or the node, for example `-->|"no: R3.AC4"| E["Show error"]`.
- Put labels with spaces, accents or punctuation in double quotes: `A["Opens the list"]`. Never use a bare `"` or `()` inside a label.

Example:

```mermaid
flowchart TD
    S(["The user submits an order"]) --> V{"Valid quantity?"}
    V -->|"no: R1.AC3"| E["Show 'Invalid quantity'"] --> F(["End"])
    V -->|"yes"| P{"Product in stock?"}
    P -->|"no: R1.AC2"| W["Put the order on the waiting list"] --> F
    P -->|"yes: R1.AC1"| C["Confirm the order"] --> F
```

## Skeleton of a new spec file

```markdown
# <Project> — Specification

Status: draft 1, <date>.

## In short
<what it is, for whom, in three or four sentences>

## Constraints
<what holds for every requirement: platform, network, where data is kept, ...>

## Requirements
<the requirements, in the format above>
```

## Checklist before handing back
- Every requirement has status, priority, goal, out of scope, criteria, a diagram and open questions (even if *none*).
- Every criterion follows one EARS template, has one **shall**, has a unique id, and could be tested.
- Every error branch in the diagram has its criterion, and every **If … then** criterion has its branch.
- No ids were renumbered.
