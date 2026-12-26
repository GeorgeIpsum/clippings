# Epic continuation: where the work stands and how to resume

Written 2026-12-25, at a deliberate stopping point. Read this first, then `2026-12-25-epic-roadmap.md` (order, running counts, shared files, decisions). Nothing is running and nothing is half-built.

## 1. State

Eight plans, 71 tasks. Four plans (31 tasks) are implemented, reviewed, stacked and green on CI. Four (40 tasks) are not started.

| # | Plan | Tasks | Branch | Draft PR | State |
|---|---|---|---|---|---|
| 1 | view-toggles | 4 | `epic/1-view-toggles` (`b2ec420`) | #3 into `main` | done, CI green |
| 2 | detection | 10 | `epic/2-detection` (`430c314`) | #4 into plan 1 | done, CI green |
| 3 | problems-panel | 7 | `epic/3-problems-panel` (`000b421`) | #5 into plan 2 | done, rebased, CI green |
| 4 | scan-progress | 10 | `epic/4-scan-progress` | #6 into plan 3 | done, rebased, CI green |
| 5 | compound-files | 10 | `epic/5-compound-files` (to create) | | not started |
| 6 | todo-actions | 15 | `epic/6-todo-actions` (to create) | | not started; needs its tasks regenerated first (section 4) |
| 7 | server-threads | 6 | `epic/7-server-threads` (to create) | | not started |
| 8 | workspace-config-file | 9 | `epic/8-workspace-config-file` (to create) | | not started |

Each branch sits on the one before it. `epic/4-scan-progress` is the top of the stack and also carries every spec, every plan, the roadmap, this document and the workflow script. The local checkout is on it. Pull requests are at `https://github.com/GeorgeIpsum/clippings/pull/<n>`.

The remaining four plans are strictly serial, in the order above. Do not run them in parallel: compound-files rewrites what detection left, todo-actions consumes both, and workspace-config-file takes its list of settings from the manifest once, at the end.

## 2. Rules the owner set

- **Never launch VS Code on the owner's machine.** Its windows take keyboard focus. That rules out `pnpm test:integration`, `pnpm test:pathforms`, `vscode-test` and the all-in-one `pnpm test`. Those suites run on GitHub CI only.
- **CI runs on pull requests only.** For each new branch: push it, open a draft pull request against the branch below it, and every later push starts a run. The owner agreed to pushing `epic/*` branches and to draft pull requests for this purpose.
- **Workflow agents are capped at Opus 5.6, high effort** (`model: 'opus', effort: 'high'` on every `agent()` call).
- **The owner wants multi-agent workflows for this work** (plan execution, reviews, rebases).
- **No merge into `main`, no release tag, no Marketplace or Open VSX publishing without asking.** When the stack is ready, ask whether to merge locally or through the pull requests; the owner has chosen differently each time before.
- **Force-push needs the owner's word each time.** It was given once, for the two rebases of 2026-12-25, and does not carry over.
- **The parity-only rule is lifted.** New features beyond todo-tree are in scope.
- **Edit and Remove TODO refuse a document with unsaved changes** (owner ruling; section 4).
- **GitHub issues are exported as markdown, never created through the API.**

Project rules that bit during the work:

- `README.md` and `extension/README.md` are one document in two copies. Change both identically and run `cmp README.md extension/README.md`.
- `crates/clippings-core/src/protocol.rs` and `extension/src/protocol.ts` are mirrors kept by hand.
- A new setting goes in `extension/package.json`, the Rust settings model, `NEW_KEYS` in `extension/src/importer/keys.ts`, and the count assertions in `manifest.test.ts`, `importer.test.ts` and `commands.test.ts`. Take counts from roadmap section 2.4, never from a plan's task text.
- `PROTOCOL_VERSION` is 2 and stays 2 for the whole epic, on the assumption that no release is cut before the last plan lands.
- Commit trailer used so far: `Co-Authored-By: Claude <noreply@anthropic.com>`.

## 3. How a plan was executed

The script is `docs/superpowers/workflows/execute-plan.js`. Run it with the Workflow tool (`scriptPath`), one run per plan. For each task it runs an implementer, then a reviewer, then a fixer for up to two rounds; then two whole-branch reviewers with different lenses, a fixer, and a final verification that reads the CI run.

Arguments:

| Argument | Meaning |
|---|---|
| `key` | plan name, e.g. `compound-files`; selects `plans/2026-12-25-<key>.md` and `specs/2026-12-25-<key>-design.md` |
| `taskCount` | number of tasks in the plan |
| `base` | commit the branch starts from (the tip of the branch below) |
| `branch` | the branch name, used to find CI runs |
| `repo` | absolute path of the checkout to work in |
| `lane` | `false` for the main checkout; `true` only for a separate worktree |
| `capModel` | `true` (the Opus cap) |
| `startTask`, `reviewOnlyTask` | to resume a stopped run part-way; omit for a fresh plan |
| `extra` | free text added to every agent's instructions |

Steps for the next plan:

1. `git checkout -b epic/5-compound-files epic/4-scan-progress`, push it, and open a draft pull request against `epic/4-scan-progress`.
2. Run the script with `key: "compound-files"`, `taskCount: 10`, `base` set to the tip of `epic/4-scan-progress`, `repo: "/Users/g1n/lib/clippings"`, `lane: false`, `capModel: true`.
3. Read the result from the run's journal, not only the summary. An empty reviewer result means "no findings"; a `blocked` status means a decision is needed.
4. Confirm CI is green on the final commit before starting the next plan.

Put this in `extra` for every run; it saves each agent from rediscovering it:

- The earlier plans in the roadmap order have landed on the base; later ones have not. Apply the plan's "Epic coordination" rows accordingly.
- Known flaky tests on this machine under load, all green on CI: the unit test `protocol mirror against the real server > children nodes carry exactly the ViewNode fields`; the Rust file-event tests (`server::watch` notify tests, `watch_prints_changes`); the ignored perf test `view_rebuild_and_diff_with_10k_todos_under_15ms`, which sits at its limit on `main` too.
- CI lints with Rust 1.98.1 clippy; the local toolchain is 1.96.1 and misses some lints. A clippy failure on CI is real.
- Run pnpm from inside `extension/`. From the repository root, corepack picks a different pnpm whose launcher is missing.
- Benchmarks: one pass per configuration, record the load average, report user CPU beside wall time, and say in the document that the machine was loaded. The owner's machine is shared and was at a load average of 20 to 90 throughout.
- Do not edit the plan or spec except where the code proves a sentence wrong; then correct the spec in the same commit. (During detection the fixers were forbidden to touch the spec and it fell behind the code; a separate pass had to repair it.)

A full scan uses every core for its duration. That is by design, and plan 7 adds the cap. Until then, keep benchmark loops short.

## 4. Before starting todo-actions

The todo-actions plan was written against `main` and is stale in known places. Regenerate these tasks against the code as it stands after compound-files has landed, with a small spec-then-plan-then-review workflow, before executing the plan:

- **Tasks 3, 4 and 6:** their test code still calls `syntax_for(path)`, a three-argument `scan_text` and `&'static` syntaxes. Detection replaced these with `SyntaxTable::resolve`, a four-argument `scan_text(p, text, path, language_id)` and owned `CommentSyntax`; compound-files adds `SyntaxMap` and `scan_text_mapped`.
- **Task 13 and the README sentence in the last task:** they describe the old save behaviour. The ruling is in the plan's "Epic coordination" section and spec decision 3: Edit and Remove are refused on a document with unsaved changes (`document.isDirty`, a notebook cell's notebook, or any untitled document) with the warning `Clippings: <file name> has unsaved changes. Save it and try again.`; on a clean document they apply the edit and save it. The tests named `leaves an already dirty document unsaved` and the notebook test that asserts the notebook stays dirty must be rewritten to that.
- Roadmap section 6, items 3 and 4, also belong here: `// TODO` in Vue or HTML markup still counts under comment-aware detection, and Insert TODO in a `.vue` file always composes an HTML comment because the request carries no cursor position.

## 5. Open items on the finished plans

None of these blocks the next plan.

- **Hand checks in a VS Code window, never done.** Plan 1: the six title-bar checks in its Task 3, Step 8. Plan 3: Explorer colouring and F8 stepping through Problems entries. Someone with a screen must do them before merge.
- **Benchmarks to repeat on an idle machine.** `docs/benchmarks/2026-12-detection.md` timed commit `18f9b69`; later commits changed scan code and were not timed again. Its one outlier is user CPU at 1.30 times regex mode on the wide set without worktrees. `docs/benchmarks/2026-12-scan-progress.md` passed its gate, two rows only through the baseline-spread rule.
- **Known limits of comment-aware detection** are listed in the detection spec, section 4.5 (for example `a % b; // TODO` in a `.m` file loses the todo; `.ini`, `.nix` and `.asm` lack some comment styles).
- **A choice made during the scan-progress rebase:** the Problems panel's 5,000-entry cap warning is left out of the scan diagnostics snapshot's error log. The owner has not confirmed it. To undo: remove the filter in `send_status`, the spec clause and the matching assertion in `scan_diagnostics_with_detection_and_problems_settings`.
- **Bisecting.** On plans 3 and 4 some mid-series commits do not compile their Rust tests alone, because the signature fixes are in commits on top. Squash them in if a clean history matters before merge.
- **Scan diagnostics** has no end-to-end test for the enriched `lastStartError` text or the `timed out` and `request failed` reasons.
- **Decisions the owner has not reviewed** are in roadmap section 5 (34 of them). The ones that change behaviour for existing users: closed notebooks always scanned cell by cell; Vue, Svelte, Astro and HTML region scanning always on; the config file overriding user settings and replacing whole values; the `server.threads` default staying at all cores until its timing table exists.
- **Unverified facts** are in roadmap section 6, item 7 (the Insert TODO key chord, notebook cell focus at VS Code 1.91, `machine` scope in remote windows).

## 6. Local state

- Build caches were deleted on 2026-12-25 to free space: `target/` and `extension/.vscode-test`. The first `cargo build` is from scratch. `extension/node_modules` is in place.
- Two local-only backup branches hold the pre-rebase tips: `backup/problems-panel-pre-rebase` (`6ef68e2`) and `backup/scan-progress-pre-rebase`. Delete them once the stack is merged.
- The reference clones used for the feature comparison (better-todo-tree, vscode-todo-parser, vscode-todo-list, vscode-todo-highlight) lived in a session scratchpad and may be gone. Clone them again, shallow, if a plan's author needs them; they are other people's code, for reading only.
