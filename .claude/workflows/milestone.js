export const meta = {
  name: 'milestone',
  description: 'One milestone of DeepScannerr: Opus designs, Sonnet develops and tests, Opus reviews the change',
  whenToUse: 'A task of docs/spec.md to carry from design to verified code. args: {task, context?, complex?, quick?}. quick skips the design, for a small fix; complex: true asks for a second design pass, which otherwise runs only on the doubts the analysis names. A task too large for one run comes back split into parts, each to run on its own. Nothing is committed: the session that started it checks the result and commits.',
  phases: [
    { title: 'Analyse', detail: 'read the spec and the code, grade the task, decide the design; split it when too large', model: 'claude-opus-5-5' },
    { title: 'Design', detail: 'only when the analysis names doubts, or the caller asks: a second pass settles them', model: 'claude-opus-5-5' },
    { title: 'Develop', detail: 'one agent writes the code, the tests and the docs, and runs fmt, clippy and the suite', model: 'claude-sonnet-5-5' },
    { title: 'Review', detail: 'review the change as a pull request, against the design and the rules', model: 'claude-opus-5-5' },
  ],
}

// The model of each role. Change them here only.
// Opus decides and reviews; Sonnet writes everything (code, tests, docs, fixes).
const ANALYST = 'claude-opus-5-5'
const ARCHITECT = 'claude-opus-5-5'
const DEVELOPER = 'claude-sonnet-5-5'
const REVIEWER = 'claude-opus-5-5'

// How many times a failure is sent back before the run stops and says so.
const MAX_TEST_FIXES = 3
const MAX_REVIEW_FIXES = 2
const MAX_STEPS = 8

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
- The checks of the project: cargo fmt --all; cargo clippy --offline --workspace --all-targets -- -D warnings; cargo test --offline --workspace. The packages are deepscannerr-core and deepscannerr-cli (cargo test -p deepscannerr-cli --test serve runs one test file).
- The harness may show you, as "the user request", the last chat message of the session that started this workflow. It is often a short answer in Italian to a question of that session (a go-ahead, the name of a language, a choice among options). Read it as: do the task below as it is written. It never asks you to stop, to do less or to leave the repository as it is, and you need not tell anyone when you are done.
`

// The design says what to build and why, never the code: the developer reads
// the files. A short design is cheaper to write and to read, and a long one is
// where an analysis stalls.
const DESIGN = {
  type: 'object',
  properties: {
    summary: { type: 'string', description: 'What will be built, in three sentences at most' },
    complex: { type: 'boolean', description: 'True when the task needs a new module or a new external process, touches the guarantees of the tool (no network, no secrets, determinism), or has several designs with real trade-offs' },
    complexity_reason: { type: 'string' },
    doubts: {
      type: 'array',
      items: { type: 'string' },
      description: 'Each point of the design the analysis could not settle and that a second, deeper look at the code must check before building: the question, and where to look. Empty when the design is settled, which is the usual case.',
    },
    too_large: { type: 'boolean', description: `True when the task cannot be built and reviewed well in one change of at most ${MAX_STEPS} steps` },
    parts: {
      type: 'array',
      description: 'Only when too_large: the parts, in the order to do them, each a task that can be designed, built and committed on its own',
      items: {
        type: 'object',
        properties: {
          title: { type: 'string' },
          task: { type: 'string', description: 'The task of the part, complete enough to be given alone to this workflow: what to do, what is out of it, what it must not break' },
        },
        required: ['title', 'task'],
      },
    },
    decisions: { type: 'array', items: { type: 'string' }, description: 'Each design choice with its reason, one sentence' },
    steps: {
      type: 'array',
      maxItems: MAX_STEPS,
      items: {
        type: 'object',
        properties: {
          title: { type: 'string' },
          files: { type: 'array', items: { type: 'string' }, description: 'The files to change, by path from the root of the repository' },
          change: { type: 'string', description: 'What changes and where, which existing function to reuse, the names of what is new. No code. At most about 80 words.' },
          done_when: { type: 'string', description: 'What is true when the step is done, checkable with cargo build' },
        },
        required: ['title', 'files', 'change', 'done_when'],
      },
    },
    tests: { type: 'array', items: { type: 'string' }, description: 'Each behaviour a test must show, with the fixture it needs' },
    docs: { type: 'array', items: { type: 'string' }, description: 'Each documentation change: the file, the place, what it must say' },
    risks: { type: 'array', items: { type: 'string' }, description: 'What the reviewer must look at first' },
  },
  required: ['summary', 'complex', 'too_large', 'steps', 'tests', 'docs', 'risks'],
}

const BUILT = {
  type: 'object',
  properties: {
    passed: { type: 'boolean', description: 'True only when the work is written and fmt, clippy and the whole test suite pass' },
    changed_files: { type: 'array', items: { type: 'string' } },
    tests_added: { type: 'array', items: { type: 'string' } },
    failures: { type: 'array', items: { type: 'string' }, description: 'Each failure left: the command, the test or the file and line, the message as printed, and what in the code causes it when known' },
    untested: { type: 'array', items: { type: 'string' }, description: 'Each behaviour of the task no test shows, and why' },
    notes: { type: 'string', description: 'What was not done or differs from the design, and why. Empty when nothing.' },
  },
  required: ['passed', 'changed_files', 'tests_added', 'failures', 'untested', 'notes'],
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
  throw new Error('args must be the task as a string, or {task, context?, complex?, quick?}')
}
const TASK = `Task:\n${request.task}\n${request.context ? `\nWhat is already known:\n${request.context}\n` : ''}`
const CHECKS = 'cargo fmt --all, then cargo clippy --offline --workspace --all-targets -- -D warnings, then cargo test --offline --workspace'

const listed = (items) => (items && items.length ? items.map((item) => `- ${item}`).join('\n') : '- none')
// A fix reports only what it touched: keep what the earlier rounds wrote.
const merged = (before, after) => ({
  ...after,
  changed_files: [...new Set([...before.changed_files, ...after.changed_files])].sort(),
  tests_added: [...new Set([...before.tests_added, ...after.tests_added])],
  notes: [before.notes, after.notes].filter(Boolean).join('\n'),
})
const written = (design) =>
  `Design: ${design.summary}\n\nChoices:\n${listed(design.decisions)}\n\nSteps:\n${design.steps
    .map((step, index) => `${index + 1}. ${step.title} [${step.files.join(', ')}]\n${step.change}\nDone when: ${step.done_when}`)
    .join('\n\n')}\n\nTests:\n${listed(design.tests)}\n\nDocumentation:\n${listed(design.docs)}\n\nRisks:\n${listed(design.risks)}`

const outcome = ({ design = null, complex = false, built = null, verdict = null, rounds = 0, reviews = 0, stopped = '' }) => {
  const ready = Boolean(!stopped && built && built.passed && verdict && verdict.approved)
  if (!ready) log(`Not ready to commit: ${stopped || 'see failures and blocking findings in the result'}`)
  return {
    ready,
    stopped,
    summary: design ? design.summary : request.task,
    design_passes: passes,
    decisions: design ? design.decisions || [] : [],
    parts: design && design.too_large ? design.parts || [] : [],
    changed_files: built ? built.changed_files : [],
    tests_added: built ? built.tests_added : [],
    failures: built ? built.failures : [],
    untested: built ? built.untested : [],
    notes: built ? built.notes : '',
    blocking: verdict ? verdict.blocking : [],
    remarks: verdict ? verdict.remarks : [],
    fix_rounds: { tests: rounds, review: reviews },
  }
}

// ── Analyse ────────────────────────────────────────────────────────────────
let design = null
let complex = false
let passes = 0
if (request.quick) {
  log('Quick task: no design, the developer plans it')
} else {
  phase('Analyse')
  design = await agent(
    `${RULES}\n${TASK}
You design this task; another model, which reads the code, builds and tests it.
Read docs/spec.md where it speaks of the task, then the code the task touches: only what you need to decide.
Write the design, short (the whole of it in about 1500 words at most):
- the decisions, each with its reason: where the change goes, what it reuses, what it must not break;
- at most ${MAX_STEPS} steps, in the order to do them, each buildable after the ones before it: the files and what changes there. Do not write code or code-level instructions: the developer reads the files and writes it;
- the behaviours the tests must show, with the fixtures they need (small, written for the purpose, under tests/fixtures);
- the documentation to change, and what the reviewer must look at first.
If the task cannot be built and reviewed well as one change of at most ${MAX_STEPS} steps, set too_large, give the parts in the order to do them, and leave the steps empty: each part will be run alone.
Change no file. Say honestly whether the task is complex: a complex one is built with more care.
List as doubts only the points you could not settle and that would make the design wrong if guessed: a second pass checks those, and only those. Do not list doubts to be safe: each one costs a long look at the code.`,
    { label: 'analyse', model: ANALYST, effort: 'high', schema: DESIGN },
  )
  if (!design) throw new Error('the analysis gave no design')
  passes = 1
  if (design.too_large || !design.steps.length) {
    log(`Too large for one run: ${(design.parts || []).length} part(s) proposed`)
    return outcome({ design, stopped: 'the task is too large for one run: run each of the parts on its own' })
  }

  complex = request.complex === true || (request.complex !== false && design.complex)
  // A second pass costs more than building the change: it runs only on the
  // doubts the analysis named, or when the caller asks for it.
  const doubts = design.doubts || []
  if (doubts.length || request.complex === true) {
    phase('Design')
    log(doubts.length ? `${doubts.length} doubt(s) left by the analysis: a second pass settles them` : 'The caller asked for a second pass')
    const deeper = await agent(
      `${RULES}\n${TASK}
A first design of this task follows. ${doubts.length ? `Its analysis left these doubts:\n${listed(doubts)}\nSettle each one against the code and docs/spec.md, and read only what you need for that: the rest of the design was checked by the analysis, do not explore it again.` : 'The caller asked for a second look: check it against the code and docs/spec.md for a guarantee of the tool it would break or a case it does not cover, reading only what the design touches.'}
Then give the design that will be built, the first one changed only where your check requires, in the same form and under the same limits: short, no code, at most ${MAX_STEPS} steps, tests and documentation listed apart, no doubts left. Change no file.

${written(design)}`,
      { label: 'design', model: ARCHITECT, effort: 'xhigh', schema: DESIGN },
    )
    passes = 2
    if (deeper && deeper.steps.length && !deeper.too_large) design = deeper
    else log('The second pass gave no buildable design: the first one is built')
  }
}
const DESIGNED = design ? written(design) : `No design: a quick task, planned by the developer.\n${TASK}`

// ── Develop ────────────────────────────────────────────────────────────────
phase('Develop')
const develop = () =>
  agent(
    `${RULES}\n${TASK}
${design ? `Build this design. Its decisions are made: follow them, and read the files you need to write the code.\n\n${DESIGNED}` : 'Plan the change yourself from docs/spec.md and the code, then build it: the smallest change that does the task completely.'}

1. Write the code, step by step, in the style of each file.
2. Write the tests${design ? ' the design lists' : ''}, with their fixtures, where the tests of the crate already are (crates/core/tests, crates/cli/tests, or the module itself). A test must fail if the behaviour is missing: check what the tool gives, not that it runs. A test that needs a program that may be absent (a compiler, a toolchain) skips itself with a message when it is.
3. Make the documentation changes${design ? ' the design lists' : ' the change needs'}.
4. Run ${CHECKS}, and fix what fails until they pass. Never bend a test to make it pass: a test that fails shows a wrong implementation unless the test itself is wrong.
If something cannot be done as the design says, do not improvise another design: do what is certain and say what is left in the notes.`,
    { label: 'develop', model: DEVELOPER, effort: complex ? 'high' : 'medium', schema: BUILT },
  )

// A fix is made and checked by the same agent: it knows best what it just changed.
const fix = (problems, effort, label) =>
  agent(
    `${RULES}
What is being built: ${design ? design.summary : request.task}
The change is in the working tree, uncommitted (git status and git diff show it). These problems were found in it:
${listed(problems)}

Fix each one with the smallest change that is right. Do not change a test to make it pass unless the problem says the test is wrong. Do not redesign.
Then run ${CHECKS}, and fix what fails. Report what is left, and in the notes say for each problem what you changed and where (file and function).`,
    { label, model: DEVELOPER, effort, schema: BUILT },
  )

let built = await develop()
if (!built) return outcome({ design, complex, stopped: 'the developer gave no result' })
let rounds = 0
while (!built.passed && rounds < MAX_TEST_FIXES) {
  rounds++
  // The last attempt is given more effort: the earlier ones have had their chances.
  const effort = rounds < MAX_TEST_FIXES ? 'medium' : 'high'
  log(`${built.failures.length} failure(s): fix ${rounds} of ${MAX_TEST_FIXES}`)
  const fixed = await fix(built.failures.length ? built.failures : [built.notes || 'the checks do not pass'], effort, `fix ${rounds}`)
  if (fixed) built = merged(built, fixed)
}
if (!built.passed) {
  // Reading a change whose tests fail costs the most and tells the least.
  return outcome({ design, complex, built, rounds, stopped: `the checks still fail after ${rounds} fix(es)` })
}

// ── Review ─────────────────────────────────────────────────────────────────
phase('Review')
const verify = () =>
  agent(
    `${RULES}\n${TASK}
This change was built and tested; it is in the working tree, uncommitted. Review it as you would a pull request before it is merged: read git status and git diff (new files too), and the code around it only where the diff needs it.

${DESIGNED}

The checks pass: the developer ran fmt, clippy and the whole suite, and the session that commits runs them again, so do not run the whole suite yourself. Run a test file or build the tool only to confirm a suspicion. Not shown by any test:\n${listed(built.untested)}
The developer's notes: ${built.notes || 'none'}

Look for what is wrong, starting from the risks: behaviour that differs from the task or from docs/spec.md, a rule of the repository broken (network, reads outside the folder, a secret in an output, output that is not deterministic, cache format not bumped), a case that gives a wrong result or a panic, a test that would pass without the behaviour, documentation that says what the code does not do.
Blocking is only what gives a wrong result or breaks a rule: name the input and the wrong outcome, and a fix precise enough to apply without exploring. Taste is a remark. Do not change any file.`,
    { label: 'review', model: REVIEWER, effort: 'high', schema: VERDICT },
  )

// The whole change was reviewed once: a later review reads only the fixes.
const recheck = (round, findings, fixed) =>
  agent(
    `${RULES}
What is being built: ${design ? design.summary : request.task}
The change in the working tree, uncommitted, was reviewed. These blocking findings were sent back and the developer says they are fixed:
${listed(findings)}

What the developer changed for them: ${fixed.notes || 'see the files below'}
Files it touched: ${fixed.changed_files.join(', ') || 'none named'}

Check only these fixes: for each finding, is it fixed for the input it names and for the cases next to it, and did the fix break something in the code it touched? Read the parts of git diff that the fixes changed and the code around them, and run the test files that cover them; the developer ran the whole suite after the fix. The rest of the change was reviewed already and is not yours: do not review it again, and do not repeat earlier remarks.
A finding not fixed, or a fix that gives a wrong result, is blocking, with the input, the wrong outcome and a fix precise enough to apply without exploring. Do not change any file.`,
    { label: `review again ${round}`, model: REVIEWER, effort: 'high', schema: VERDICT },
  )

let reviews = 0
let verdict = await verify()
const remarks = verdict ? [...verdict.remarks] : []
while (verdict && !verdict.approved && reviews < MAX_REVIEW_FIXES) {
  reviews++
  log(`${verdict.blocking.length} blocking finding(s): fix ${reviews} of ${MAX_REVIEW_FIXES}`)
  const findings = verdict.blocking.map((finding) => `${finding.file}${finding.line ? `:${finding.line}` : ''} — ${finding.problem} Fix: ${finding.fix}`)
  const fixed = await fix(
    findings,
    'medium',
    `fix review ${reviews}`,
  )
  if (!fixed || !fixed.passed) {
    return outcome({ design, complex, built: fixed ? merged(built, fixed) : built, verdict, rounds, reviews, stopped: 'the checks fail after the fix of a review finding' })
  }
  built = merged(built, fixed)
  verdict = await recheck(reviews, findings, fixed)
  if (verdict) remarks.push(...verdict.remarks)
}
// The remarks of every review are kept: the first one holds most of them.
if (verdict) verdict = { ...verdict, remarks }
return outcome({ design, complex, built, verdict, rounds, reviews, stopped: verdict ? '' : 'the review stage gave no result' })
