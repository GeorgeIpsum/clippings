export const meta = {
  name: 'clippings-execute-plan-quiet',
  description: 'Implement one Clippings epic plan task by task: implement, review, fix, then a whole-branch review and full verification',
  phases: [
    { title: 'Tasks', detail: 'implement, review and fix each task in order' },
    { title: 'Branch review', detail: 'two independent reviews of the whole branch' },
    { title: 'Finish', detail: 'fix findings and run every test suite' },
  ],
}

const { key, taskCount, base, extra } = args
const REPO = args.repo
const M = args.capModel ? { model: 'opus', effort: 'high' } : {}
const START = args.startTask || 1
const REVIEW_ONLY = args.reviewOnlyTask || 0
const QUIET = `
NEVER launch VS Code on this machine: do not run pnpm test:integration, pnpm test:pathforms, vscode-test, or the all-in-one pnpm test in extension/ (its windows steal the owner's keyboard focus, and those suites are unreliable here anyway). Locally you may run cargo fmt/clippy/test, and in extension/: pnpm dev, typecheck, build, test:unit, test:scripts. Whenever a step calls for the VS Code integration or pathforms suites, run them on CI instead: commit, then git push origin HEAD (plain push only, never force), find the run with gh run list --branch ${args.branch} --event pull_request --limit 1 (a draft pull request for this branch already exists, so every push starts a CI run), wait with gh run watch <id> --exit-status --interval 30, and read failures with gh run view <id> --log-failed. Judge the extension jobs by the tests relevant to your work; CI is the reliable environment, so a failing test there is real unless it also fails on the run for the base. Quote the CI run id and job results in your report.
If git status shows uncommitted changes when you start, they are from an agent that was interrupted mid-work on this branch: read the diff, then finish or discard them as the task at hand requires; do not leave them behind.`
const PLAN = `docs/superpowers/plans/2026-12-25-${key}.md`
const SPEC = `docs/superpowers/specs/2026-12-25-${key}-design.md`
const ROADMAP = 'docs/superpowers/plans/2026-12-25-epic-roadmap.md'

const COMMON = `${args.lane ? `Repository: a git WORKTREE at ${REPO}. This is the ONLY directory you may read source from, edit, build or run git in: cd into it first and use paths under it for everything. The main checkout at /Users/g1n/lib/clippings belongs to another plan that is being implemented at the same time — never edit, build, test, stash or run git commands there, and never use git worktree, git checkout of a branch, or git stash. Paths in the plan are relative to ${REPO}. ` : `Repository: ${REPO}. `}You are working on the already checked-out branch for the "${key}" plan (base commit ${base}). Plan: ${PLAN}. Spec: ${SPEC}. Epic roadmap (order, running counts in section 2.4, shared-file hot spots): ${ROADMAP}. The plans are being executed in the roadmap's merge order, so every earlier plan in that order HAS landed on this branch's base and every later one has NOT: apply the plan's "Epic coordination" section (and any "if X landed first" rows) accordingly, and take absolute counts from roadmap section 2.4, not from task text.
Rules: stay on the current branch; never switch branches, push, tag, publish, or rewrite history; no other agent works in this worktree at the same time, but other worktrees are building too, so the machine is loaded and timing-sensitive tests may be slow. Commit only what the task calls for, with the commit subject the plan gives. Do not edit the plan or spec files except to tick checkboxes. Never weaken, skip or delete an existing test to get green; if an existing test must change because the plan says behaviour changes, say so in your report.${extra ? '\n' + extra : ''}${QUIET}`

const IMPL = { type: 'object', required: ['status', 'summary', 'commits', 'verification', 'deviations'], properties: {
  status: { type: 'string', enum: ['done', 'blocked'] }, summary: { type: 'string' },
  commits: { type: 'array', items: { type: 'string' } },
  verification: { type: 'string', description: 'the commands you ran last and their actual pass/fail output lines' },
  deviations: { type: 'array', items: { type: 'string' }, description: 'every place you departed from the plan text and why' },
} }
const REVIEW = { type: 'object', required: ['findings'], properties: { findings: { type: 'array', items: { type: 'object', required: ['severity', 'where', 'problem', 'fix'], properties: {
  severity: { type: 'string', enum: ['blocker', 'major', 'minor'] }, where: { type: 'string' }, problem: { type: 'string' }, fix: { type: 'string' } } } } } }
const FIX = { type: 'object', required: ['applied', 'rejected', 'verification'], properties: { applied: { type: 'number' }, rejected: { type: 'array', items: { type: 'string' } }, verification: { type: 'string' } } }
const FINAL = { type: 'object', required: ['allGreen', 'suites', 'notes'], properties: {
  allGreen: { type: 'boolean' },
  suites: { type: 'array', items: { type: 'object', required: ['command', 'passed', 'detail'], properties: { command: { type: 'string' }, passed: { type: 'boolean' }, detail: { type: 'string' } } } },
  notes: { type: 'array', items: { type: 'string' } } } }

phase('Tasks')
const tasks = []
for (let n = START; n <= taskCount; n++) {
  const impl = n === REVIEW_ONLY ? { status: 'done', summary: 'implemented in an earlier, interrupted run', commits: ['see git log --grep or the task commit subject in the plan; an earlier review round of this task was interrupted before its fixes were confirmed'], deviations: [] } : await agent(`${COMMON}

Implement **Task ${n}** of the plan (of ${taskCount}), and only that task. Read the plan's header (Global Constraints, Review Focus, Epic coordination) and Task ${n} in full, plus the spec sections it cites and the Interfaces blocks of the tasks it consumes from. Check \`git log --oneline ${base}..HEAD\` to see what earlier tasks already did. Follow the task's steps in order, test-first: write the failing test, run it and see it fail for the right reason, implement, run it and see it pass, then run the wider suite the task names. Where the plan text does not match the real code (a name, a path, a signature, a count), trust the code and the roadmap, do what the task intends, and record the deviation. Use the Context7 tools for any library API you are not certain of. Commit as the task's commit step says. Before you report, run the task's verification commands once more and quote their real result. Report status "blocked" only if you cannot finish without a decision that is not yours to make; say exactly what is needed.`, { label: `implement:${n}`, phase: 'Tasks', schema: IMPL, ...M })
  if (!impl || impl.status === 'blocked') { tasks.push({ n, impl, blocked: true }); log(`task ${n} blocked`); break }
  let round = 0, open = [], fixes = []
  while (round < 2) {
    const rev = await agent(`${COMMON}

Review the implementation of **Task ${n}** of the plan. You did not write it. The implementer reports these commits: ${JSON.stringify(impl.commits)} and these deviations: ${JSON.stringify(impl.deviations)}. Read Task ${n} and the spec sections it cites, then read the actual diff (\`git show\` each commit; \`git log --oneline ${base}..HEAD\` for context) and the surrounding code. Run the task's tests yourself. Look for: requirements of the task or spec that are missing or wrong; behaviour changes for existing users that the spec does not ask for; bugs on the edge cases the spec and the plan's Review Focus name; tests that do not actually pin the behaviour (would pass with the implementation removed) or were weakened; a protocol.rs / protocol.ts mismatch; README.md and extension/README.md out of step (\`cmp README.md extension/README.md\`); work done on the extension host that the architecture keeps in the server; anything built that the task did not ask for; deviations that are not justified by the code. ${round ? 'This is a re-review after fixes; earlier findings were: ' + JSON.stringify(open) + '. Confirm each is really fixed and look for regressions from the fixes.' : ''} Report only real problems with a concrete fix. Do not edit files.`, { label: `review:${n}${round ? '.' + (round + 1) : ''}`, phase: 'Tasks', schema: REVIEW, ...M })
    open = rev ? rev.findings.filter(f => f.severity !== 'minor' || round === 0) : []
    if (!open.length) break
    const fx = await agent(`${COMMON}

A reviewer found the problems below in the implementation of **Task ${n}**. Check each against the code and the spec. Fix the ones that are right (test first where a test was missing), commit the fixes as one commit with subject "fix(${key}): task ${n} review findings", and re-run the task's tests and the wider suites it names. Reject, with a reason, any that are wrong.

${JSON.stringify(open, null, 2)}`, { label: `fix:${n}${round ? '.' + (round + 1) : ''}`, phase: 'Tasks', schema: FIX, ...M })
    fixes.push(fx); round++
  }
  tasks.push({ n, summary: impl.summary, deviations: impl.deviations, reviewRounds: round, unresolvedAfterRounds: round === 2 ? open : [], rejected: fixes.filter(Boolean).flatMap(f => f.rejected) })
  log(`task ${n}/${taskCount} done (${round} fix round${round === 1 ? '' : 's'})`)
}
if (tasks.some(t => t.blocked)) return { key, blocked: true, tasks }

phase('Branch review')
const LENSES = [
  ['spec', `Lens: completeness and correctness against the spec. Walk the spec section by section and the plan's Review Focus line by line; for each requirement find the code and the test. Exercise the edge cases the spec names by reading the code paths (multi-root, remote, notebooks, large workspaces, invalid setting values, server down).`],
  ['regression', `Lens: regressions and integration. What existing behaviour, setting, command, protocol message, snapshot or count did this branch change that the spec did not ask to change? Are defaults still today's behaviour? Is every new setting in extension/package.json, the Rust settings model, the importer's key lists and the manifest tests? Are protocol.rs and protocol.ts in step, and README.md identical to extension/README.md? Any dead code, leftover debug output, TODO placeholders, or checkbox-only edits passed off as work? Does anything here make a later plan in the roadmap harder than its coordination section assumes?`],
]
const reviews = (await parallel(LENSES.map(([name, lens]) => () => agent(`${COMMON}

Review the whole branch for the "${key}" plan: \`git diff ${base}..HEAD\` (and \`git log --oneline ${base}..HEAD\`). You did not write it. ${lens} Report only real problems, each with a concrete fix. Do not edit files.`, { label: `branch-review:${name}`, phase: 'Branch review', schema: REVIEW, ...M })))).filter(Boolean)
const branchFindings = reviews.flatMap(r => r.findings)

phase('Finish')
let branchFix = null
if (branchFindings.length) branchFix = await agent(`${COMMON}

Two reviewers examined the whole branch and reported the problems below (they may overlap). Check each against the code and spec; fix the ones that are right, test first where a test is missing, in one or more commits with subjects starting "fix(${key}):"; reject the wrong ones with a reason.

${JSON.stringify(branchFindings, null, 2)}`, { label: 'branch-fix', phase: 'Finish', schema: FIX, ...M })

const final = await agent(`${COMMON}

Final verification of the branch. Run every suite and report each honestly with the real summary line of its output; do not fix anything large, but if a failure has an obvious small cause introduced by this branch, fix it in a commit with subject starting "fix(${key}):" and re-run. Suites: \`cargo fmt --all --check\`; \`cargo clippy --workspace --all-targets -- -D warnings\`; \`cargo test --workspace\`; then in extension/: \`pnpm install --frozen-lockfile\` if needed, \`pnpm typecheck\`, \`pnpm build\`, \`pnpm test:unit\` (look at how the unit tests get compiled to out/ first — check the repo's CI workflow in .github/workflows/ci.yml and run what CI runs), \`pnpm test:scripts\`, \`pnpm test:integration\`, \`pnpm test:pathforms\`; and \`cmp README.md extension/README.md\`. Also confirm \`git status\` is clean and list anything the plan's own final checklist asks for that is not true. If a suite cannot run in this environment (for example VS Code cannot be downloaded or launched), say precisely why rather than calling it passed.`, { label: 'final-verify', phase: 'Finish', schema: FINAL, ...M })

return { key, tasks, branchFindings: branchFindings.length, branchFix, final }
