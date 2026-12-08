---
name: spec-board
description: Turn the requirements of the project's spec files into GitHub issues on a scrum board in GitHub Projects (Backlog, Sprint, Done) and keep the two in step, with the gh CLI only. Use it right after spec-ears writes or changes a requirement, and whenever the user asks for the board, the tickets, the backlog or a sprint ("create the tickets", "update the board", "plan the sprint", "crea i ticket", "aggiorna la board").
---

# From the spec to a scrum board on GitHub Projects

## 0. Read the project's configuration

Read the `## Spec-driven` section of the project's instructions file (`CLAUDE.md` or `AGENTS.md`): spec files, spec language, work branch, test marker, board owner, template, and the existing board format. If the section is missing, run `spec-setup` first.

**If the repository has its own `spec-board` under `.claude/skills/` or `.github/skills/`, use that one instead and stop here.**

The spec is the source of truth. The board is how the work on it is planned and followed. Every requirement becomes one issue on the repository's project, and the project has a Board view.

**When `Existing board format` is `managed`**, the owner asked for this. After writing or changing a spec, create or update the board and the tickets without asking first. Then tell the user what changed, in a few lines, with the link to the board.

**When it is `foreign`**, never rewrite or move an existing issue on your own. List what you would change and wait for the user's word. You may still create the issues for requirements that have none, once the user agrees.

Use only `gh` subcommands (`gh project`, `gh issue`, `gh label`) and, for milestones, the REST API through `gh api`. Never write GraphQL queries.

## Conventions

**The project**
- One project per repository, owned by the board owner of the configuration.
- Its title is the name of the repository, and it is linked to the repository.
- Its description: `<repo> scrum board: one issue per requirement of the specs. Backlog, Sprint, Done.`

**The `Status` field** has three options, and the project has a view named `Board` with the board layout:

| Status | Means |
|---|---|
| `Backlog` | Not planned for the current sprint |
| `Sprint` | Committed for the current sprint, or in progress |
| `Done` | Every criterion met, merged on the work branch, issue closed |

**The issues**
- **One issue per requirement.** Its title is `<id> · <title of the requirement>`. The issue is written in the spec language. The acceptance criteria are copied **verbatim**: they are the contract.
- **Priority** is a label: `P0` (Must have), `P1` (Important, not blocking), `P2` (To keep in mind in the design). It comes from the priority line of the requirement.
- **GitHub milestone:** one per spec file other than the main one, titled after it (for example `Verification pipeline`). For the main spec, one per version or group when the spec has them, with the title it uses.
- **Sub-issues.** When a requirement is too large for one run of the milestone workflow, it gets sub-issues titled `<id>.<k> · <part>`. Too large means more than about 8 criteria, or a requirement the spec's implementation order splits. Each sub-issue holds the criteria of its part.

## Body of a requirement's issue

Write the headings in the spec language. This is the English form:

````markdown
<the goal of the requirement>

**Spec:** [<file> — <id>](https://github.com/<owner>/<repo>/blob/<work branch>/<file>#<anchor of the heading>)
**Status in the spec:** <the status, as written in the spec>

### Acceptance criteria
- [ ] **<id>.AC1** — <EARS text, verbatim>
- [ ] **<id>.AC2** — ...

### Flow (approximate)
```mermaid
<the diagram of the requirement, verbatim>
```

### Definition of Done
- [ ] Implemented with the `spec-driven:milestone` workflow (result `ready`), or with its phases by hand where there are no workflows
- [ ] Every criterion has a test marked as the configuration says (`<test marker>`)
- [ ] The checks of the configuration pass
- [ ] Merged on `<work branch>`, CI green

<!-- spec-id: <id> -->
````

A criterion's box is ticked only when the milestone workflow reports it met in `criteria_met`, or the review that replaces it does, and the change is committed. A criterion the spec marks as removed stays in the list, struck through.

## Steps

### 1. Find the repository and its project

```bash
OWNER=$(gh repo view --json owner --jq .owner.login)
REPO=$(gh repo view --json name --jq .name)
BOARD_OWNER=<the board owner of the configuration, by default $OWNER>
N=$(gh project list --owner "$BOARD_OWNER" --format json --jq ".projects[] | select(.title == \"$REPO\") | .number")
```

**If the token cannot reach the owner's projects, stop the board part.** You will see an error on `gh project`, or entries with an empty title and number 0. Then:
- still create or update the issues (step 4);
- tell the user once, in a few words, that the board needs either a token that can manage that owner's projects (for a user account, typically a classic token with the `project` scope) or a project they create by hand and name.

Do not retry in a loop.

### 2. A new board is a copy of the template

`gh` cannot change the options of the `Status` field or create a view. So a new board is **copied** from a template that already has both. `gh project copy` brings over fields, views and settings, but no items.

```bash
TPL_OWNER=<the template owner of the configuration>
TPL=$(gh project list --owner "$TPL_OWNER" --format json --jq '.projects[] | select(.title == "Scrum board template") | .number')
N=$(gh project copy "$TPL" --source-owner "$TPL_OWNER" --target-owner "$BOARD_OWNER" --title "$REPO" --format json --jq .number)
gh project link "$N" --owner "$BOARD_OWNER" --repo "$REPO"
gh project edit "$N" --owner "$BOARD_OWNER" --description "$REPO scrum board: one issue per requirement of the specs. Backlog, Sprint, Done."
```

**If there is no template yet, make one, once:**
1. If any board of that owner already has `Status` with exactly `Backlog`, `Sprint`, `Done`, copy it. Its items are not copied:
   ```bash
   gh project copy <that number> --source-owner "$TPL_OWNER" --target-owner "$TPL_OWNER" --title "Scrum board template"
   ```
   Otherwise, create it with `gh project create --owner "$TPL_OWNER" --title "Scrum board template"`.
2. If the owner is an organisation, mark it as a template: `gh project mark-template <number> --owner "$TPL_OWNER"`.
3. Tell the user what `gh` cannot do and must be done by hand, once, in the template:
   - rename the `Status` options to `Backlog`, `Sprint`, `Done`, if it was created rather than copied;
   - add a view *New view → Board*.

   Every board copied after that has them. Until then, go on with the issues and set no Status.

**A project that already exists** is checked, not rebuilt:

```bash
gh project field-list "$N" --owner "$BOARD_OWNER" --format json --jq '.fields[] | select(.name == "Status") | [.options[].name]'
```

If the options are not exactly `Backlog`, `Sprint`, `Done`, do not change them. Tell the user which options differ. Map the spec onto the existing options only when the mapping is obvious; otherwise leave the Status unset.

### 3. Labels and milestones

```bash
gh label create P0 --description "Must have" --color B60205 --force
gh label create P1 --description "Important, not blocking" --color D93F0B --force
gh label create P2 --description "To keep in mind in the design" --color FBCA04 --force
gh api "repos/$OWNER/$REPO/milestones?state=all" --jq '.[].title'
gh api "repos/$OWNER/$REPO/milestones" -f title="<milestone>"   # only if missing
```

In `foreign` mode, create a label only if no label with that name exists, and leave existing labels as they are.

### 4. One issue per requirement: create or update, never duplicate

1. Read every issue once:
   ```bash
   gh issue list --state all --limit 1000 --json number,title,body,state,labels,milestone,url
   ```
   A requirement's issue is the one whose body has `<!-- spec-id: <id> -->`. If none has it, it is the one whose title starts with `<id> · `. An issue found only by its title is in another format: in `managed` mode, update it to this format and add the marker; in `foreign` mode, only propose that.
2. For each requirement of the spec:
   - **No issue:** write the body to a temporary file, then create it and add it to the board in the same command:
     ```bash
     gh issue create --title "<id> · <title>" --body-file <file> --label <P> --milestone "<milestone>" --project "$REPO"
     ```
   - **An issue exists:** update it with `gh issue edit <n> --title … --body-file … --add-label … --remove-label … --milestone …`. Keep the boxes already ticked, and remove a priority label that changed. If it is not on the board yet, add it with `gh project item-add "$N" --owner "$BOARD_OWNER" --url <issue url>`.
3. Set the Status of each issue by name:
   ```bash
   gh project item-edit "$N" --owner "$BOARD_OWNER" --url <issue url> --field Status --value <Backlog|Sprint|Done>
   ```
4. Sub-issues, only for requirements too large for one run:
   ```bash
   gh issue create --title "<id>.<k> · <part>" --body-file <file> --label <P> --milestone "<milestone>" --project "$REPO" --parent <n of the requirement>
   ```
   To attach issues that already exist: `gh issue edit <n of the requirement> --add-sub-issue <n>,<n>`.

### 5. Status follows the spec, only forward

| Status in the spec | On the board |
|---|---|
| to do / da fare | `Backlog` for a new issue. An issue the user already put in `Sprint` stays there |
| in progress / in corso | `Sprint` |
| done / fatto | `Done`, and close the issue: `gh issue close <n> --reason completed` |
| requirement removed | close it with `--reason "not planned"` and a comment that says why, then archive the item: `gh project item-archive "$N" --owner "$BOARD_OWNER" --id <item id>` |

Sync never moves an item back from `Sprint` to `Backlog`. That move is a sprint-planning decision, so leave it to the user.

### 6. Write the ticket back into the spec

After the status line of each requirement, add or update one line: `**Ticket:** #<n>`.

If a requirement has no priority line, propose one (`P0`, `P1` or `P2`). Base it on the spec's implementation order and on how much of the rest depends on the requirement. Write it into the spec, and list your proposals in the summary for the user. The spec stays the source of truth.

### 7. Sprint planning: propose, never decide

When the user asks to plan a sprint, propose the next requirements:
- in the order of the spec's implementation section, or else by priority;
- skipping those whose open questions block them.

Each is one run of the milestone workflow. Move them to `Sprint` only after the user agrees.

## Checklist before handing back
- Every requirement of every spec file has exactly one issue, with its marker, its priority label and its milestone. In `foreign` mode: or a proposal the user has not answered yet.
- Every issue is in the project, with the Status the table above gives.
- Every requirement in the spec has its ticket line.
- The project has a `Board` view, or the user has been told why not.
- Nothing was deleted: issues are closed and items archived, never deleted.
