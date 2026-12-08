---
name: spec-board
description: Turn the project's spec files into a hierarchy of GitHub issues (Epic, Feature, PBI, Task) on a scrum board in GitHub Projects (Backlog, Sprint, Done, with a Board and a Hierarchy view) and keep the two in step, with the gh CLI. Use it right after spec-ears writes or changes a requirement, and whenever the user asks for the board, the tickets, the backlog, the epics or a sprint ("create the tickets", "update the board", "plan the sprint", "crea i ticket", "aggiorna la board").
---

# From the spec to a scrum board on GitHub Projects

## 0. Read the project's configuration

Read the `## Spec-driven` section of the project's instructions file (`CLAUDE.md` or `AGENTS.md`): spec files, spec language, work branch, test marker, board owner, template, and the existing board format. If the section is missing, run `spec-setup` first.

**If the repository has its own `spec-board` under `.claude/skills/` or `.github/skills/`, use that one instead and stop here.**

The spec is the source of truth. The board is how the work on it is planned and followed. The spec becomes a tree of issues, Epic → Feature → PBI → Task, on the repository's project. The project has a `Board` view to plan and follow the work and a `Hierarchy` view to see the tree.

**When `Existing board format` is `managed`**, the owner asked for this. After writing or changing a spec, create or update the board and the tickets without asking first. Then tell the user what changed, in a few lines, with the link to the board.

**When it is `foreign`**, never rewrite or move an existing issue on your own. List what you would change and wait for the user's word. You may still create the issues that are missing, and link existing issues to a parent, once the user agrees.

Use `gh` subcommands (`gh project`, `gh issue`, `gh label`) and the REST API through `gh api`, for milestones and views. Never write GraphQL queries. The one exception is the fixed query of step 2 that reads the names of the views, because neither `gh project` nor the REST API lists them.

## Conventions

**The project**
- One project per repository, owned by the board owner of the configuration.
- Its title is the name of the repository, and it is linked to the repository.
- Its description: `<repo> scrum board: epics, features, PBIs and tasks from the specs. Backlog, Sprint, Done.`

**The fields**

The `Status` field has three options:

| Status | Means |
|---|---|
| `Backlog` | Not planned for the current sprint |
| `Sprint` | Committed for the current sprint, or in progress |
| `Done` | Every criterion met, merged on the work branch, issue closed |

The `Level` field, single select, has the options `Epic`, `Feature`, `PBI`, `Task`, `Bug`. It is what the views show and filter on. When the owner is an organisation that has an issue type with the same name (GitHub gives every organisation `Feature`, `Task` and `Bug`), the issue also gets that type, so the repository's own issue lists show it too.

**The views**

| View | Layout | Shows |
|---|---|---|
| `Board` | board, one column per `Status` | the work: every item, by status |
| `Hierarchy` | table, with Title, Level, Status, Sub-issues progress, Parent issue, Milestone and Labels | the tree: each epic, its features, their PBIs and tasks |

**The hierarchy**

| Level | One issue per | Title | Parent |
|---|---|---|---|
| `Epic` | version or group of the main spec, and spec file other than the main one | `<version> — <name>`, the title of its GitHub milestone | none |
| `Feature` | requirement (`R3`, `S10`) | `<id> · <title of the requirement>` | its epic |
| `PBI` | numbered point of a requirement (`S10.5`), or part of a requirement too large for one run | `<id>.<k> · <title of the point>` | its feature |
| `Task` | part of a PBI too large for one run of the milestone workflow | `<id>.<k>/<j> · <part>` | its PBI |
| `Bug` | defect found in what is built | `BUG<n> · <what is wrong>` | the feature or PBI it breaks, else the epic |

- A requirement whose spec numbers its points (`**S10.1**`, `**S10.2**`…) has one PBI per point, done ones included, so the tree shows what is done as well as what is left.
- A requirement without numbered points has PBIs only when it is too large for one run: more than about 8 criteria, or a requirement the spec's implementation order splits. Each PBI holds the criteria of its part. A requirement small enough has no PBIs: the feature is the unit of work.
- Tasks are never generated from the spec. They come from the milestone workflow: when a run on a PBI (or on a feature without PBIs) stops because the work is too large, each of the `parts` it returns becomes a task. The session may also add a task for work that the spec does not name, such as a CI change a PBI needs.
- **Priority** is a label: `P0` (Must have), `P1` (Important, not blocking), `P2` (To keep in mind in the design). A feature takes it from the priority line of its requirement; its PBIs and tasks inherit it unless the spec gives them their own. An epic has none.
- **GitHub milestone:** one per spec file other than the main one, titled after it (for example `Verification pipeline`). For the main spec, one per version or group when the spec has them, with the title it uses. Every issue of an epic's tree has the epic's milestone.

## Bodies

Write the headings in the spec language. These are the English forms.

### Epic

````markdown
<the goal of the version or of the spec file, in one or two sentences>

**Spec:** [<file>](https://github.com/<owner>/<repo>/blob/<work branch>/<file>)
**Milestone:** <milestone>

The features of this epic are its sub-issues.

<!-- spec-epic: <milestone> -->
````

### Feature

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

A feature with PBIs keeps only the criteria that belong to none of them; the rest are in its PBIs.

### PBI

````markdown
<the text of the point, verbatim, or the goal of the part>

**Spec:** [<file> — <id>.<k>](https://github.com/<owner>/<repo>/blob/<work branch>/<file>#<anchor of the requirement's heading>)

### Acceptance criteria
- [ ] **<id>.AC<n>** — <the criteria of this point or part, verbatim>

<!-- spec-id: <id>.<k> -->
````

When the point is itself the criterion (a numbered line of the spec), the list has that one line.

### Task

````markdown
<the part, as the milestone workflow gave it, with the criteria it covers>

<!-- spec-task: <id>.<k>/<j> -->
````

A criterion's box is ticked only when the milestone workflow reports it met in `criteria_met`, or the review that replaces it does, and the change is committed. A criterion the spec marks as removed stays in the list, struck through.

## Steps

### 1. Find the repository and its project

```bash
OWNER=$(gh repo view --json owner --jq .owner.login)
REPO=$(gh repo view --json name --jq .name)
BOARD_OWNER=<the board owner of the configuration, by default $OWNER>
N=$(gh project list --owner "$BOARD_OWNER" --format json --jq ".projects[] | select(.title == \"$REPO\") | .number")
# The REST path of the owner's projects: orgs/<owner> or users/<owner>.
case $(gh api "users/$BOARD_OWNER" --jq .type) in Organization) P=orgs;; *) P=users;; esac
```

**If the token cannot reach the owner's projects, stop the board part.** You will see an error on `gh project`, or entries with an empty title and number 0. Then:
- still create or update the issues and their parents (step 4);
- tell the user once, in a few words, that the board needs either a token that can manage that owner's projects (for a user account, typically a classic token with the `project` scope) or a project they create by hand and name.

Do not retry in a loop.

### 2. The project, its fields and its views

`gh` cannot change the options of the `Status` field. So a new board is **copied** from a template that already has them. `gh project copy` brings over fields, views and settings, but no items.

```bash
TPL_OWNER=<the template owner of the configuration>
TPL=$(gh project list --owner "$TPL_OWNER" --format json --jq '.projects[] | select(.title == "Scrum board template") | .number')
N=$(gh project copy "$TPL" --source-owner "$TPL_OWNER" --target-owner "$BOARD_OWNER" --title "$REPO" --format json --jq .number)
gh project link "$N" --owner "$BOARD_OWNER" --repo "$REPO"
gh project edit "$N" --owner "$BOARD_OWNER" --description "$REPO scrum board: epics, features, PBIs and tasks from the specs. Backlog, Sprint, Done."
```

**If there is no template yet, make one, once:**
1. If any board of that owner already has `Status` with exactly `Backlog`, `Sprint`, `Done`, copy it. Its items are not copied:
   ```bash
   gh project copy <that number> --source-owner "$TPL_OWNER" --target-owner "$TPL_OWNER" --title "Scrum board template"
   ```
   Otherwise, create it with `gh project create --owner "$TPL_OWNER" --title "Scrum board template"`.
2. If the owner is an organisation, mark it as a template: `gh project mark-template <number> --owner "$TPL_OWNER"`.
3. Give it the `Level` field and the two views, as below for a project.
4. If it was created rather than copied, tell the user the one thing `gh` cannot do and must be done by hand, once, in the template: rename the `Status` options to `Backlog`, `Sprint`, `Done`. Every board copied after that has them. Until then, go on with the issues and set no Status.

**Every project, new or existing, is checked, not rebuilt.**

The `Status` options:

```bash
gh project field-list "$N" --owner "$BOARD_OWNER" --format json --jq '.fields[] | select(.name == "Status") | [.options[].name]'
```

If they are not exactly `Backlog`, `Sprint`, `Done`, do not change them. Tell the user which options differ. Map the spec onto the existing options only when the mapping is obvious; otherwise leave the Status unset.

The `Level` field, only if missing:

```bash
gh project field-list "$N" --owner "$BOARD_OWNER" --format json --jq '.fields[].name' | grep -qx Level \
  || gh project field-create "$N" --owner "$BOARD_OWNER" --name Level --data-type SINGLE_SELECT --single-select-options "Epic,Feature,PBI,Task,Bug"
```

The views, only those missing. Read their names with the fixed query, then create a view with the REST API. A view's columns are the numeric ids of the REST fields:

```bash
gh api graphql -f owner="$BOARD_OWNER" -F number="$N" -f query='query($owner: String!, $number: Int!) {
  repositoryOwner(login: $owner) { ... on ProjectV2Owner { projectV2(number: $number) { views(first: 50) { nodes { name } } } } } }' \
  --jq '.data.repositoryOwner.projectV2.views.nodes[].name'

id() { gh api "$P/$BOARD_OWNER/projectsV2/$N/fields" --jq ".[] | select(.name == \"$1\") | .id"; }

# Board, if missing: the columns are the options of Status.
gh api -X POST "$P/$BOARD_OWNER/projectsV2/$N/views" -f name=Board -f layout=board

# Hierarchy, if missing.
gh api -X POST "$P/$BOARD_OWNER/projectsV2/$N/views" --input - <<EOF
{"name": "Hierarchy", "layout": "table", "visible_fields": [$(id Title), $(id Level), $(id Status), $(id "Sub-issues progress"), $(id "Parent issue"), $(id Milestone), $(id Labels)]}
EOF
```

The API cannot set how a view groups or nests its items. When you create the `Hierarchy` view, tell the user once that they can open it and turn on the nesting of sub-issues, or group it by `Parent issue`, from the view's menu. A board copied from the template keeps that setting.

A project made with the earlier format of this skill, with features only, is completed the same way: the field, the views, then the epics and PBIs of step 4. Nothing already there is rewritten.

### 3. Labels and milestones

```bash
gh label create P0 --description "Must have" --color B60205 --force
gh label create P1 --description "Important, not blocking" --color D93F0B --force
gh label create P2 --description "To keep in mind in the design" --color FBCA04 --force
gh api "repos/$OWNER/$REPO/milestones?state=all" --jq '.[].title'
gh api "repos/$OWNER/$REPO/milestones" -f title="<milestone>"   # only if missing
```

In `foreign` mode, create a label only if no label with that name exists, and leave existing labels as they are.

### 4. The tree: create or update, never duplicate

1. Read every issue once:
   ```bash
   gh issue list --state all --limit 1000 --json number,title,body,state,labels,milestone,url
   ```
   An issue is found by its marker: `<!-- spec-epic: <milestone> -->`, `<!-- spec-id: <id> -->` or `<!-- spec-task: <id>/<j> -->`. If none has it, it is the one whose title starts with `<id> · ` (for an epic, with the milestone's title). An issue found only by its title is in another format: in `managed` mode, update it to this format and add the marker; in `foreign` mode, only propose that.
2. Go top down, so that every parent exists before its children: the epics, then the features, then the PBIs. For each item:
   - **No issue:** write the body to a temporary file, then create it, add it to the board and attach it to its parent in the same command (no `--parent` for an epic):
     ```bash
     gh issue create --title "<title>" --body-file <file> --label <P> --milestone "<milestone>" --project "$REPO" --parent <n of the parent> [--type <level>]
     ```
   - **An issue exists:** update it with `gh issue edit <n> --title … --body-file … --add-label … --remove-label … --milestone …`. Keep the boxes already ticked, and remove a priority label that changed. If it has no parent yet, `gh issue edit <n> --parent <n of the parent>`. If it is not on the board yet, add it with `gh project item-add "$N" --owner "$BOARD_OWNER" --url <issue url>`.
   - `--type <level>` only for a level the owner has as an issue type. If `gh` answers `type "<level>" not found; available types: …`, leave `--type` out for that level from then on.
3. Set the Level and the Status of each issue. With a few issues, by name:
   ```bash
   gh project item-edit "$N" --owner "$BOARD_OWNER" --url <issue url> --field Level --value <Epic|Feature|PBI|Task|Bug>
   gh project item-edit "$N" --owner "$BOARD_OWNER" --url <issue url> --field Status --value <Backlog|Sprint|Done>
   ```
   `--url` reads the whole project at every call: past about twenty issues it uses up GitHub's per-minute GraphQL budget ("API rate limit exceeded"). For more, read the ids once and edit by id, one cheap call each:
   ```bash
   PID=$(gh project view "$N" --owner "$BOARD_OWNER" --format json --jq .id)
   gh project field-list "$N" --owner "$BOARD_OWNER" --format json --jq '.fields[] | select(.name == "Level" or .name == "Status") | {name, id, options}'
   ITEM=$(gh project item-add "$N" --owner "$BOARD_OWNER" --url <issue url> --format json --jq .id)
   gh project item-edit --id "$ITEM" --project-id "$PID" --field-id <field id> --single-select-option-id <option id>
   ```
   Create the issues without `--project` in that case, since `item-add` adds them. A project whose *Auto-add* workflow is on adds a new issue by itself, and then `item-add` fails with `Content already exists in this project`: take the item id from the list read once with `gh project item-list "$N" --owner "$BOARD_OWNER" --limit 1000 --format json`, refreshed only when an issue is missing from it. Pace the calls (about one a second), and on "rate limit exceeded" wait a minute and go on: never retry at once in a loop.
4. An issue that is in the tree but has another parent stays where it is: tell the user, do not move it.

### 5. Status follows the spec, only forward

| Status in the spec | On the board |
|---|---|
| to do / da fare | `Backlog` for a new issue. An issue the user already put in `Sprint` stays there |
| in progress / in corso | `Sprint` |
| done / fatto | `Done`, and close the issue: `gh issue close <n> --reason completed` |
| requirement removed | close it with `--reason "not planned"` and a comment that says why, then archive the item: `gh project item-archive "$N" --owner "$BOARD_OWNER" --id <item id>` |

A spec gives the status of a requirement, and often of its points. A PBI takes the status of its point when the spec gives one, else that of its feature. Then go bottom up:
- a feature whose PBIs are all `Done` is `Done` and closed;
- a feature with a PBI in `Sprint` is in `Sprint`;
- an epic whose features are all `Done` is `Done` and closed, and so is its milestone (`gh api -X PATCH "repos/$OWNER/$REPO/milestones/<number>" -f state=closed`);
- an epic with a feature in `Sprint` is in `Sprint`.

Sync never moves an item back from `Sprint` to `Backlog`. That move is a sprint-planning decision, so leave it to the user.

### 6. Tasks from the milestone workflow

When a run of the milestone workflow on a PBI, or on a feature without PBIs, stops because the work is too large, each of its `parts` becomes a task under that item, in the order given: title `<id>/<j> · <part>`, the body of a task, the item's milestone and priority, `Level` `Task`, `Status` `Backlog` (or `Sprint` if the item is in `Sprint`). Each task is then one run of the workflow. A task is `Done` and closed when its change is committed, and the item above it follows the rules of step 5.

### 7. Write the ticket back into the spec

After the status line of each requirement, add or update one line: `**Ticket:** #<n>`. A numbered point keeps no ticket line: its PBI is found by its marker.

If a requirement has no priority line, propose one (`P0`, `P1` or `P2`). Base it on the spec's implementation order and on how much of the rest depends on the requirement. Write it into the spec, and list your proposals in the summary for the user. The spec stays the source of truth.

### 8. Sprint planning: propose, never decide

When the user asks to plan a sprint, propose the next PBIs, and features without PBIs:
- in the order of the spec's implementation section, or else by priority;
- skipping those whose open questions block them.

Each is one run of the milestone workflow. Move them to `Sprint` only after the user agrees.

## Checklist before handing back
- Every version or group of the main spec, and every other spec file, has its epic with its milestone.
- Every requirement has exactly one feature under its epic, and every numbered point one PBI under its feature, each with its marker, its priority label and its milestone. In `foreign` mode: or a proposal the user has not answered yet.
- Every issue is in the project, with its `Level` and the `Status` the rules above give.
- Every requirement in the spec has its ticket line.
- The project has the `Level` field and the `Board` and `Hierarchy` views, or the user has been told why not.
- Nothing was deleted: issues are closed and items archived, never deleted.
