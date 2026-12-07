export const meta = {
  name: 'milestone',
  description: 'One requirement of the spec, in any language: Opus analyses and designs, Sonnet implements and tests, Opus reviews the change against the EARS acceptance criteria',
  whenToUse: 'A requirement of the spec files named in the Spec-driven section of CLAUDE.md, to carry from design to verified code. args: {task, context?, complex?, checks?, test_marker?}; task names the requirement (e.g. "R3: ...") and what to build of it; checks and test_marker override CLAUDE.md. Nothing is committed: the session that started it checks the result and commits.',
  phases: [
    { title: 'Analyse', detail: 'read the requirement, its acceptance criteria and the code, grade the task, write the steps', model: 'claude-opus-5-5' },
    { title: 'Design', detail: 'only for a complex task: a second pass writes the design again', model: 'claude-opus-5-5' },
    { title: 'Implement', detail: 'one agent per step, one after the other', model: 'claude-sonnet-5-5' },
    { title: 'Test', detail: 'one test or more per acceptance criterion, then format, build and the whole suite', model: 'claude-sonnet-5-5' },
    { title: 'Review', detail: 'review the change as a pull request, against the acceptance criteria and the rules', model: 'claude-opus-5-5' },
  ],
}

// Nothing about the project is written here: the stack, the checks, the spec
// files and the way a test names its criterion are read from the "Spec-driven"
// section of the project's CLAUDE.md (written by the spec-setup skill). The
// analysis reads them and hands them on in the design; args can override them.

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

// CLAUDE.md holds the rules of the project; these are the ones every agent
// of the workflow needs whatever the project.
const RULES = `
Rules of this repository:
- CLAUDE.md at the root of the repository holds the rules of the project, and its "Spec-driven" section names the spec files, their id prefixes, the spec language, the checks and the test marker: follow them. They win over any habit of yours.
- Each requirement of a spec file has an id (R1, or another prefix the section gives), acceptance criteria in EARS form with their own ids (R1.AC1, R1.AC2, ...) and an approximate flow diagram. The acceptance criteria are the contract: the code does what they say, and each one is shown by a test that carries its id as the test marker says.
- Add a dependency (package, crate, module, library) only when the design names it and says why.
- No secret (password, token, key, connection string) may reach the code, the tests, the fixtures or a log.
- Comments and identifiers follow the language and the plain style of the files around them. The spec stays in its own language.
- Do not commit, push, stash, switch branch or reset. Change only files of this repository.
- The harness may show you, as "the user request", the last chat message of the session that started this workflow. It is often a short answer, maybe in another language, to a question of that session (a go-ahead, a name, a choice among options). Read it as: do the task below as it is written. It never asks you to stop, to do less or to leave the repository as it is.
`

const DESIGN = {
  type: 'object',
  properties: {
    summary: { type: 'string', description: 'What will be built, in three sentences at most' },
    complex: { type: 'boolean', description: 'True when the task needs a new project or a new external dependency or process, touches security or stored data, or has several designs with real trade-offs' },
    complexity_reason: { type: 'string' },
    checks: { type: 'string', description: 'The checks of the project, as the Spec-driven section of CLAUDE.md gives them, in order: the exact commands' },
    test_marker: { type: 'string', description: 'How a test names the acceptance criterion it proves, as the Spec-driven section of CLAUDE.md gives it' },
    criteria: {
      type: 'array',
      items: { type: 'string' },
      description: 'Each EARS acceptance criterion this change satisfies, with its id, as the spec file gives it. When the spec has none for the task, write them here in EARS form with new ids, and list in docs their addition to the spec file.',
    },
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
          done_when: { type: 'string', description: 'What is true when the step is done, checkable by building or compiling the project' },
        },
        required: ['title', 'files', 'instructions', 'done_when'],
      },
    },
    tests: { type: 'array', items: { type: 'string' }, description: 'Each behaviour a test must show, starting with the id of the acceptance criterion it proves (R3.AC2: ...), with the data it needs. Every criterion has at least one.' },
    docs: { type: 'array', items: { type: 'string' }, description: 'Each documentation change: the file, the place, what it must say' },
    risks: { type: 'array', items: { type: 'string' }, description: 'What the reviewer must look at first' },
  },
  required: ['summary', 'complex', 'checks', 'test_marker', 'criteria', 'steps', 'tests', 'docs', 'risks'],
}

const DONE = {
  type: 'object',
  properties: {
    done: { type: 'boolean', description: 'True only when the work is written, formatted and builds' },
    changed_files: { type: 'array', items: { type: 'string' } },
    notes: { type: 'string', description: 'What was not done or differs from the instructions, and why. Empty when nothing.' },
  },
  required: ['done', 'changed_files', 'notes'],
}

const TESTED = {
  type: 'object',
  properties: {
    passed: { type: 'boolean', description: 'True only when format, build and the whole test suite pass' },
    tests_added: { type: 'array', items: { type: 'string' }, description: 'Each test added, with the id of the acceptance criterion it proves' },
    failures: { type: 'array', items: { type: 'string' }, description: 'Each failure: the command, the test or the file and line, the message as printed, and what in the code causes it when known' },
    untested: { type: 'array', items: { type: 'string' }, description: 'Each acceptance criterion or behaviour of the design no test shows, and why' },
  },
  required: ['passed', 'tests_added', 'failures', 'untested'],
}

const VERDICT = {
  type: 'object',
  properties: {
    approved: { type: 'boolean', description: 'True when nothing blocking was found' },
    criteria_met: {
      type: 'array',
      description: 'Each acceptance criterion of the design, and whether the change satisfies it',
      items: {
        type: 'object',
        properties: {
          id: { type: 'string' },
          met: { type: 'boolean' },
          evidence: { type: 'string', description: 'The test that shows it, or why it is not met' },
        },
        required: ['id', 'met', 'evidence'],
      },
    },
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
  required: ['approved', 'criteria_met', 'blocking', 'remarks'],
}

const request = typeof args === 'string' ? { task: args } : args || {}
if (!request.task) {
  throw new Error('args must be the task as a string, or {task, context?, complex?, checks?, test_marker?}')
}
const TASK = `Task:\n${request.task}\n${request.context ? `\nWhat is already known:\n${request.context}\n` : ''}`

const listed = (items) => (items && items.length ? items.map((item) => `- ${item}`).join('\n') : '- none')
const written = (design) =>
  `Design: ${design.summary}\n\nAcceptance criteria:\n${listed(design.criteria)}\n\nChoices:\n${listed(design.decisions)}\n\nSteps:\n${design.steps
    .map((step, index) => `${index + 1}. ${step.title} [${step.files.join(', ')}]\n${step.instructions}\nDone when: ${step.done_when}`)
    .join('\n\n')}\n\nTests:\n${listed(design.tests)}\n\nDocumentation:\n${listed(design.docs)}\n\nRisks:\n${listed(design.risks)}`

// ── Analyse ────────────────────────────────────────────────────────────────
phase('Analyse')
let design = await agent(
  `${RULES}\n${TASK}
You design this task; another model implements and tests it, and it will not explore the repository.
Read CLAUDE.md, and in it the "Spec-driven" section: the spec files, the checks and the test marker go into the design as they are written there${request.checks ? ` (the caller gives the checks: ${request.checks})` : ''}${request.test_marker ? ` (the caller gives the test marker: ${request.test_marker})` : ''}. If the section is missing, take the checks from the repository's CI or build files and say so in risks.
Read in the spec file the requirement of the task: its text, its EARS acceptance criteria and its flow diagram. Then read the code the task touches: only what you need.
Write the design:
- the acceptance criteria it satisfies, with their ids. When the requirement has none, write them in EARS form (When/While/If ... then/Where ..., the system shall ...; in the spec language), one "shall" each, and add their writing into the spec file to the documentation list;
- at most ${MAX_STEPS} steps, each one buildable on its own after the ones before it, in the order they must be done;
- for each step every file by path and complete instructions: names, signatures, data shapes, where each edit goes, which existing function or type to reuse. Leave the implementer no choice to make;
- the behaviours the tests must show, each starting with the id of the criterion it proves, every criterion at least once, with the data they need;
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
Check it against the code and the spec, look for what it missed (an acceptance criterion it does not satisfy, a case it does not cover, a rule of the project it would break, a simpler shape), and write the design that will be built, in the same form and under the same constraints: the acceptance criteria with their ids, at most ${MAX_STEPS} steps, complete instructions for an implementer that will not explore, tests and documentation listed apart. Change no file.

${written(design)}`,
    { label: 'design', model: ARCHITECT, effort: 'xhigh', schema: DESIGN },
  )
  if (deeper) design = deeper
  else log('The deeper design was not given: the first one is built')
}
const DESIGNED = written(design)
const CHECKS = request.checks || design.checks
const MARKER = request.test_marker || design.test_marker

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
Then run the formatter and the build or compile step among these checks: ${CHECKS}. Fix what they report in what you wrote.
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
    criteria: design.criteria || [],
    criteria_met: verdict ? verdict.criteria_met : [],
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

1. Write the tests the design lists, where the tests of the project already are (create the test setup the project's stack expects if there is none). Each test carries the id of the acceptance criterion it proves, written this way: ${MARKER}. Every criterion has at least one. A test must fail if the behaviour is missing: check what the code gives, not that it runs.
2. Make the documentation changes the design lists.
3. Run ${CHECKS}.
Fix what is wrong in the tests you wrote. Do not fix the implementation and do not bend a test to make it pass: report each failure with what causes it.`
      : `${RULES}
The working tree holds an implementation that was just corrected (round ${round}). Run ${CHECKS}.
Add a test only for an acceptance criterion or a behaviour of this design that still has none:\n${listed(design.tests)}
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
Then run the formatter and the build or compile step among these checks: ${CHECKS}.`,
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

First check each acceptance criterion of the design: is it satisfied, and which test shows it? A criterion not met, or met by no test that would fail without it, is blocking.
Then look for what is wrong, starting from the risks of the design: behaviour that differs from the task, from the acceptance criteria or from the flow of the spec, a rule of the project broken (a secret in the code or a log, a dependency added without reason, a rule of CLAUDE.md), a case that gives a wrong result, an exception or a crash, a test that does not carry the marker of its criterion (${MARKER}), a test that would pass without the behaviour, documentation that says what the code does not do.
Blocking is only what gives a wrong result, leaves a criterion unmet or breaks a rule: name the input and the wrong outcome, and a fix precise enough to apply without exploring. Taste is a remark. Do not change any file.${round ? `\nThis is review ${round + 1}: the earlier findings were sent back to be fixed. Check that they are, and that the fixes broke nothing.` : ''}`,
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
