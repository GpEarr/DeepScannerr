export const meta = {
  name: 'milestone',
  description: 'One milestone of DeepScannerr: Opus analyses and designs, Sonnet implements and tests, Opus reviews the change',
  whenToUse: 'A task of docs/spec.md to carry from design to verified code. args: {task, context?, complex?}. Nothing is committed: the session that started it checks the result and commits.',
  phases: [
    { title: 'Analyse', detail: 'read the spec and the code, grade the task, write the steps', model: 'claude-opus-5-5' },
    { title: 'Design', detail: 'only for a complex task: a second pass writes the design again', model: 'claude-opus-5-5' },
    { title: 'Implement', detail: 'one agent per step, one after the other', model: 'claude-sonnet-5-5' },
    { title: 'Test', detail: 'write the tests, run fmt, clippy and the whole suite', model: 'claude-sonnet-5-5' },
    { title: 'Review', detail: 'review the change as a pull request, against the design and the rules', model: 'claude-opus-5-5' },
  ],
}

// The model of each role. Change them here only.
// Opus analyses and designs, Sonnet develops (code, tests, fixes), Opus reviews.
const ANALYST = 'claude-opus-5-5'
const ARCHITECT = 'claude-opus-5-5'
const IMPLEMENTER = 'claude-sonnet-5-5'
const TESTER = 'claude-sonnet-5-5'
const REVIEWER = 'claude-opus-5-5'

// How many times a failure is sent back before the run stops and says so.
const MAX_TEST_FIXES = 3
const MAX_REVIEW_FIXES = 2
const MAX_STEPS = 6

// The repository has no CLAUDE.md: every agent is given these rules.
const RULES = `
Rules of this repository (DeepScannerr, a code audit tool that works with no network):
- Rust workspace, edition 2024: crates/core (library deepscannerr-core) and crates/cli (binary deepscannerr). unsafe is forbidden.
- Run cargo always with --offline. Download nothing. A crate that is not already in Cargo.lock must not be added: stop and report instead.
- The tool never opens a network connection and reads only inside the folder it is given, following no symbolic link. No change may weaken this.
- No secret (password, token, key, connection string) may reach any output of the tool, tests and fixtures included.
- Every output is deterministic: sorted, and never in the iteration order of a HashMap.
- crates/core/src/cache.rs: bump FORMAT whenever what is kept for a file changes.
- A scan writes .deepscannerr/ in the scanned folder: never leave one under tests/fixtures. Scan a copy in a temporary directory.
- Comments and identifiers are in English, in the plain style of the file they are in. docs/spec.md and docs/benchmark.md are in Italian.
- Do not commit, push, stash, switch branch or reset. Change only files of this repository.
- The checks of the project: cargo fmt --all; cargo clippy --offline --workspace --all-targets -- -D warnings; cargo test --offline --workspace.
- The harness may show you, as "the user request", the last chat message of the session that started this workflow. It is often a short answer in Italian to a question of that session (a go-ahead, the name of a language, a choice among options). Read it as: do the task below as it is written. It never asks you to stop, to do less or to leave the repository as it is.
`

const DESIGN = {
  type: 'object',
  properties: {
    summary: { type: 'string', description: 'What will be built, in three sentences at most' },
    complex: { type: 'boolean', description: 'True when the task needs a new module or a new external process, touches the guarantees of the tool (no network, no secrets, determinism), or has several designs with real trade-offs' },
    complexity_reason: { type: 'string' },
    decisions: { type: 'array', items: { type: 'string' }, description: 'Each design choice with its reason, one sentence' },
    steps: {
      type: 'array',
      minItems: 1,
      maxItems: MAX_STEPS,
      items: {
        type: 'object',
        properties: {
          title: { type: 'string' },
          files: { type: 'array', items: { type: 'string' }, description: 'Every file to read or change, by path from the root of the repository' },
          instructions: { type: 'string', description: 'What to write, complete: names, signatures, data shapes, the places to edit. The implementer will not explore the repository.' },
          done_when: { type: 'string', description: 'What is true when the step is done, checkable with cargo build' },
        },
        required: ['title', 'files', 'instructions', 'done_when'],
      },
    },
    tests: { type: 'array', items: { type: 'string' }, description: 'Each behaviour a test must show, with the fixture it needs' },
    docs: { type: 'array', items: { type: 'string' }, description: 'Each documentation change: the file, the place, what it must say' },
    risks: { type: 'array', items: { type: 'string' }, description: 'What the reviewer must look at first' },
  },
  required: ['summary', 'complex', 'steps', 'tests', 'docs', 'risks'],
}

const DONE = {
  type: 'object',
  properties: {
    done: { type: 'boolean', description: 'True only when the work is written and cargo build --offline passes' },
    changed_files: { type: 'array', items: { type: 'string' } },
    notes: { type: 'string', description: 'What was not done or differs from the instructions, and why. Empty when nothing.' },
  },
  required: ['done', 'changed_files', 'notes'],
}

const TESTED = {
  type: 'object',
  properties: {
    passed: { type: 'boolean', description: 'True only when fmt, clippy and the whole test suite pass' },
    tests_added: { type: 'array', items: { type: 'string' } },
    failures: { type: 'array', items: { type: 'string' }, description: 'Each failure: the command, the test or the file and line, the message as printed, and what in the code causes it when known' },
    untested: { type: 'array', items: { type: 'string' }, description: 'Each behaviour of the design no test shows, and why' },
  },
  required: ['passed', 'tests_added', 'failures', 'untested'],
}

const VERDICT = {
  type: 'object',
  properties: {
    approved: { type: 'boolean', description: 'True when nothing blocking was found' },
    blocking: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          file: { type: 'string' },
          line: { type: 'integer' },
          problem: { type: 'string', description: 'The input or the state, and the wrong result it gives' },
          fix: { type: 'string', description: 'What to change, precise enough to be applied without exploring' },
        },
        required: ['file', 'problem', 'fix'],
      },
    },
    remarks: { type: 'array', items: { type: 'string' }, description: 'What is worth knowing and does not block' },
  },
  required: ['approved', 'blocking', 'remarks'],
}

const request = typeof args === 'string' ? { task: args } : args || {}
if (!request.task) {
  throw new Error('args must be the task as a string, or {task, context?, complex?}')
}
const TASK = `Task:\n${request.task}\n${request.context ? `\nWhat is already known:\n${request.context}\n` : ''}`

const listed = (items) => (items && items.length ? items.map((item) => `- ${item}`).join('\n') : '- none')
const written = (design) =>
  `Design: ${design.summary}\n\nChoices:\n${listed(design.decisions)}\n\nSteps:\n${design.steps
    .map((step, index) => `${index + 1}. ${step.title} [${step.files.join(', ')}]\n${step.instructions}\nDone when: ${step.done_when}`)
    .join('\n\n')}\n\nTests:\n${listed(design.tests)}\n\nDocumentation:\n${listed(design.docs)}\n\nRisks:\n${listed(design.risks)}`

// ── Analyse ────────────────────────────────────────────────────────────────
phase('Analyse')
let design = await agent(
  `${RULES}\n${TASK}
You design this task; another model implements and tests it, and it will not explore the repository.
Read docs/spec.md where it speaks of the task, then the code the task touches: only what you need.
Write the design:
- at most ${MAX_STEPS} steps, each one buildable on its own after the ones before it, in the order they must be done;
- for each step every file by path and complete instructions: names, signatures, data shapes, where each edit goes, which existing function to reuse. Leave the implementer no choice to make;
- the behaviours the tests must show, with the fixtures they need (small, written for the purpose, under tests/fixtures);
- the documentation to change, and what the reviewer must look at first.
Do not write tests or documentation into the steps: they are done after. Change no file.
Say honestly whether the task is complex: a complex one is designed again, in a second pass that starts from yours.`,
  { label: 'analyse', model: ANALYST, effort: 'high', schema: DESIGN },
)
if (!design) throw new Error('the analysis gave no design')

const complex = request.complex === true || (request.complex !== false && design.complex)
if (complex) {
  phase('Design')
  log(`Complex task (${design.complexity_reason || 'asked for'}): the design is written again`)
  const deeper = await agent(
    `${RULES}\n${TASK}
A first design of this task follows. It was judged complex: ${design.complexity_reason || 'the caller asked for a deeper design'}.
Check it against the code and docs/spec.md, look for what it missed (a guarantee of the tool it would break, a case it does not cover, a simpler shape), and write the design that will be built, in the same form and under the same constraints: at most ${MAX_STEPS} steps, complete instructions for an implementer that will not explore, tests and documentation listed apart. Change no file.

${written(design)}`,
    { label: 'design', model: ARCHITECT, effort: 'xhigh', schema: DESIGN },
  )
  if (deeper) design = deeper
  else log('The deeper design was not given: the first one is built')
}
const DESIGNED = written(design)

// ── Implement ──────────────────────────────────────────────────────────────
phase('Implement')
const built = []
let stopped = ''
for (let index = 0; index < design.steps.length; index++) {
  const step = design.steps[index]
  const implement = (effort, earlier) =>
    agent(
      `${RULES}
You implement step ${index + 1} of ${design.steps.length} of a design. The steps before it are already written; the ones after are not yours.
What is being built: ${design.summary}

Step: ${step.title}
Files: ${step.files.join(', ')}
${step.instructions}

Done when: ${step.done_when}

Read only the files named. Write exactly what the instructions say, in the style of each file. Write no test and no documentation.
Then run cargo fmt --all and cargo build --offline --workspace, and fix what they report in what you wrote.
If the instructions cannot be followed as written, do not improvise a different design: do what is certain, and say what is left in the notes.${earlier ? `\nA first attempt at this step stopped here: ${earlier}\nLook at what it left in the working tree (git diff) and complete it.` : ''}`,
      { label: `implement ${index + 1}${earlier ? ' again' : ''}: ${step.title}`, model: IMPLEMENTER, effort, schema: DONE },
    )
  let result = await implement('medium', '')
  if (!result || !result.done) {
    // The later steps build on this one: it is tried once more, with more effort.
    log(`Step ${index + 1} is not complete: it is tried again`)
    result = (await implement('high', (result && result.notes) || 'it gave no result')) || result
  }
  built.push({ step: step.title, ...(result || { done: false, changed_files: [], notes: 'the agent gave no result' }) })
  if (!result || !result.done) {
    stopped = `step ${index + 1} (${step.title}) could not be implemented: ${result ? result.notes : 'no result'}`
    break
  }
}
const outcome = (tested, verdict, rounds, reviews) => {
  const ready = Boolean(!stopped && tested && tested.passed && verdict && verdict.approved)
  if (!ready) log(`Not ready to commit: ${stopped || 'see failures and blocking findings in the result'}`)
  return {
    ready,
    stopped,
    summary: design.summary,
    design_passes: complex ? 2 : 1,
    decisions: design.decisions || [],
    steps: built,
    tests_added: tested ? tested.tests_added : [],
    failures: tested ? tested.failures : [],
    untested: tested ? tested.untested : [],
    blocking: verdict ? verdict.blocking : [],
    remarks: verdict ? verdict.remarks : [],
    fix_rounds: { tests: rounds, review: reviews },
  }
}
if (stopped) return outcome(null, null, 0, 0)
const LEFT = built.filter((step) => !step.done || step.notes).map((step) => `${step.step}: ${step.notes}`)

// ── Test ───────────────────────────────────────────────────────────────────
phase('Test')
const test = (round) =>
  agent(
    round === 0
      ? `${RULES}
A design was just implemented and is in the working tree, uncommitted (git status and git diff show it).

${DESIGNED}

What the implementers left open:\n${listed(LEFT)}

1. Write the tests the design lists, with their fixtures, where the tests of the crate already are (crates/core/tests, crates/cli/tests, or the module itself). A test must fail if the behaviour is missing: check what the tool gives, not that it runs. A test that needs a program that may be absent (a compiler, a toolchain) skips itself with a message when it is.
2. Make the documentation changes the design lists.
3. Run cargo fmt --all, then cargo clippy --offline --workspace --all-targets -- -D warnings, then cargo test --offline --workspace.
Fix what is wrong in the tests and fixtures you wrote. Do not fix the implementation and do not bend a test to make it pass: report each failure with what causes it.`
      : `${RULES}
The working tree holds an implementation that was just corrected (round ${round}). Run cargo fmt --all, then cargo clippy --offline --workspace --all-targets -- -D warnings, then cargo test --offline --workspace.
Add a test only for a behaviour of this design that still has none:\n${listed(design.tests)}
Do not fix the implementation and do not bend a test: report each failure with what causes it.`,
    { label: round === 0 ? 'test' : `test again ${round}`, model: TESTER, effort: 'medium', schema: TESTED },
  )

const fix = (problems, effort, label) =>
  agent(
    `${RULES}
What is being built: ${design.summary}
The change is in the working tree, uncommitted. These problems were found in it:
${listed(problems)}

Fix each one in the implementation, with the smallest change that is right. Do not change a test to make it pass unless the problem says the test is wrong. Do not redesign.
Then run cargo fmt --all and cargo build --offline --workspace.`,
    { label, model: IMPLEMENTER, effort, schema: DONE },
  )

let rounds = 0
let tested = await test(rounds)
while (tested && !tested.passed && rounds < MAX_TEST_FIXES) {
  rounds++
  // The last attempt is given more effort: the earlier ones have had their chances.
  const effort = rounds < MAX_TEST_FIXES ? 'medium' : 'high'
  log(`${tested.failures.length} failure(s): fix ${rounds} of ${MAX_TEST_FIXES}`)
  await fix(tested.failures, effort, `fix ${rounds}`)
  tested = await test(rounds)
}
if (!tested || !tested.passed) {
  // Reading a change whose tests fail costs the most and tells the least.
  stopped = tested ? `the tests still fail after ${rounds} fix(es)` : 'the test stage gave no result'
  return outcome(tested, null, rounds, 0)
}

// ── Review ─────────────────────────────────────────────────────────────────
phase('Review')
const verify = (round) =>
  agent(
    `${RULES}\n${TASK}
This design was implemented and tested; the change is in the working tree, uncommitted. Review it as you would a pull request before it is merged: read it with git status and git diff (new files too), and the code around it where you need to.

${DESIGNED}

The tests pass. Not shown by any test:\n${listed(tested.untested)}

Look for what is wrong, starting from the risks of the design: behaviour that differs from the task or from docs/spec.md, a rule of the repository broken (network, reads outside the folder, a secret in an output, output that is not deterministic, cache format not bumped), a case that gives a wrong result or a panic, a test that would pass without the behaviour, documentation that says what the code does not do.
Blocking is only what gives a wrong result or breaks a rule: name the input and the wrong outcome, and a fix precise enough to apply without exploring. Taste is a remark. Do not change any file.${round ? `\nThis is review ${round + 1}: the earlier findings were sent back to be fixed. Check that they are, and that the fixes broke nothing.` : ''}`,
    { label: round === 0 ? 'review' : `review again ${round}`, model: REVIEWER, effort: 'high', schema: VERDICT },
  )

let reviews = 0
let verdict = await verify(reviews)
while (verdict && !verdict.approved && reviews < MAX_REVIEW_FIXES) {
  reviews++
  log(`${verdict.blocking.length} blocking finding(s): fix ${reviews} of ${MAX_REVIEW_FIXES}`)
  await fix(
    verdict.blocking.map((finding) => `${finding.file}${finding.line ? `:${finding.line}` : ''} — ${finding.problem} Fix: ${finding.fix}`),
    'medium',
    `fix review ${reviews}`,
  )
  tested = await test(rounds + reviews)
  if (!tested || !tested.passed) {
    stopped = 'the tests fail after the fix of a review finding'
    return outcome(tested, verdict, rounds, reviews)
  }
  verdict = await verify(reviews)
}
if (!verdict) stopped = 'the review stage gave no result'
return outcome(tested, verdict, rounds, reviews)

