# Epic roadmap: eight feature groups beyond todo-tree

Date: 2026-12-25.

The base spec (`docs/superpowers/specs/2026-09-23-clippings-design.md`) had the non-goal "no new features beyond todo-tree". The owner lifted it on 2026-12-25 for the eight feature groups below. Each has a spec in `docs/superpowers/specs/` and a plan in `docs/superpowers/plans/`, all dated 2026-12-25. Seven were written in parallel by authors who could not see each other's work, then reconciled; this document is the result of that reconciliation. The eighth, server threads, was written afterwards against the reconciled plans. Each plan now carries an "Epic coordination" section (the compound-files plan: "If the detection plan landed first" and "Other plans of the batch") that says what this roadmap fixes for it.

Nothing here has been implemented. No code was run to check the plans against each other; the reconciliation is by reading.

## 1. The plans

**View toggles** (`2026-12-25-view-toggles.md`). Two commands with one stable id each: `clippings.cycleViewStyle` (tree, flat, tags only) and `clippings.toggleTreeExpansion`. Each has an optional title bar button behind a new `tree.buttons.*` setting, off by default. Extension host only: no Rust, no protocol change. Four tasks. It adds 2 commands, 2 settings and 2 context keys.

**Detection** (`2026-12-25-detection.md`). Three opt-in changes to what counts as a todo, all in the Rust server: comment-aware matching (`regex.commentAware`), whole-word tags (`regex.wholeWord`, `regex.wholeWordByTag`) and user-defined comment syntax (`languages.customPatterns`). It replaces the free function `syntax_for` with a `SyntaxTable` on `ScanPattern`, makes `CommentSyntax` owned, gives `scan_text` a language id, stores `Document.language_id`, adds the `languages` settings group and a Languages group in the settings UI, and takes `PROTOCOL_VERSION` to 2. Ten tasks. It adds 4 settings. Two later plans build on its interfaces.

**Problems panel** (`2026-12-25-problems-panel.md`). Each todo can be published as an LSP diagnostic (`textDocument/publishDiagnostics`), with a scope setting `general.problems` (`none`, `open files`, `workspace`; default `none`) and a per-tag `problemSeverity` attribute in `highlights.customHighlight` and `defaultHighlight`. The server builds and diffs the diagnostics; the extension adds only manifest entries. Seven tasks. It adds 1 setting and no custom protocol message.

**Scan progress and scan diagnostics export** (`2026-12-25-scan-progress.md`). While a full scan runs, a new `clippings/scanProgress` notification carries a file count and the current file to the status bar, a notification or the view message, chosen by `general.showScanningProgress`. The command `clippings.exportScanDiagnostics` opens a JSON snapshot of the scan state for bug reports, answered by the new request `clippings/scanDiagnostics`, and works with the server down. Ten tasks. It adds 1 setting and 1 command.

**Compound files** (`2026-12-25-compound-files.md`). Vue, Svelte, Astro and HTML files are split into regions, and each todo uses the comment syntax of the region it starts in; `languages.embeddedDocuments` describes further formats. A closed `.ipynb` is parsed and scanned cell by cell, and a click opens the cell. It adds `SyntaxMap` (syntax by byte offset), `Todo.cell` and a `cell` field on the `reveal` command. Ten tasks. It adds 1 setting. It requires detection to have landed.

**Todo actions** (`2026-12-25-todo-actions.md`). Five commands on one todo: Insert TODO at the cursor (with the manifest's first keybinding), Copy, Edit and Remove from the tree, and Export as GitHub Issue Markdown, optionally laid out in one of the repository's issue templates. No GitHub API call is made. The server composes comments, finds spans and builds the markdown through four new requests; the extension prompts and applies edits. Fifteen tasks. It adds 5 commands, 5 settings (a new `actions` group) and one Rust dependency (`yaml-rust2`).

**Server threads** (`2026-12-25-server-threads.md`). `clippings.server.threads` caps how many threads a full scan uses, and `clippings scan` and `clippings watch` take the same cap as `--threads`. The default, 0, is one thread per core, as today. The cap travels inside `CoreConfig`, so no function signature changes; a new number applies from the next full scan, without a restart or a rescan. The scan diagnostics snapshot shows how many threads each scan was given. Six tasks, one of them a benchmark that needs an idle machine. It adds 1 setting and 1 CLI flag.

**Workspace config file** (`2026-12-25-workspace-config-file.md`). A checked-in `.clippings.jsonc` (or one of three other names) at the workspace root overrides VS Code settings, and `clippings scan` and `clippings watch` read the same file, so CI and the editor agree. The extension loads it in the editor; the CLI has a second loader in Rust; shared fixtures hold the two together. Nine tasks. It adds 1 setting (`clippings.configFile`), 1 command, a generated JSON schema and a Rust list of every setting id (`SETTING_KEYS`).

## 2. Order and dependencies

### 2.1 Merge order

| # | Plan | Needs | Why here |
|---|---|---|---|
| 1 | view-toggles | nothing | Smallest, extension only. First keeps its absolute counts true as written. |
| 2 | detection | nothing | Owns the comment-syntax interface the next two Rust-heavy plans consume, and makes the one protocol bump. |
| 3 | problems-panel | nothing | Independent. Before compound-files so that plan can add the "no diagnostic for a cell todo" rule to code that exists. |
| 4 | scan-progress | nothing | Independent. Before compound-files so the walk gets its `ScanProgress` parameter first and compound-files adds `Languages` to both walk functions at once. |
| 5 | compound-files | detection (hard) | Written to consume detection's `SyntaxTable`. Its fallback form for "detection has not landed" is not to be used. |
| 6 | todo-actions | detection and compound-files (hard), scan-progress (soft) | Written against today's `comments.rs`; its coordination section retargets it to the interface the two earlier plans leave. Soft on scan-progress only for the `handle_request` signature. |
| 7 | server-threads | scan-progress and compound-files (soft) | Small. Its text is written for the tree todo-actions leaves: it adds a field to scan-progress's `ScanRecord` and reads the walk's combined signature. Before workspace-config-file, so that plan refuses `server.threads` in the file from the start. |
| 8 | workspace-config-file | everything (by choice) | Its `SETTING_KEYS` and generated schema are taken from the manifest once. Last means no other plan has to know they exist. |

### 2.2 Dependency graph

```
view-toggles ───────────────────────────────────────────────┐
                                                            │
detection ──► compound-files ──► todo-actions ──────────────┤
                    ▲                  ▲                    ├──► workspace-config-file
problems-panel ─────┘ (soft)           │                    │
scan-progress ──────┘ (soft) ──────────┘ (soft)             │
                                                            │
scan-progress, compound-files ──► server-threads ───────────┤
                           (soft)                           │
problems-panel, scan-progress ──────────────────────────────┘
```

Hard edges are interface dependencies: the later plan does not compile against the tree without the earlier one. Soft edges only decide who writes a shared line first; either order works if the plan that lands second follows the conditional rows in its coordination section. The edges into workspace-config-file are a choice, not a need: it can land earlier, but then every plan after it must also add its setting ids to `SETTING_KEYS` and regenerate the schema (the plan's Global Constraints describe that case).

### 2.3 What can run in parallel

Development can run in five waves, each plan in its own worktree. Merging stays serial, in the order of 2.1.

- **Wave 1:** view-toggles, detection, problems-panel, scan-progress. They share no interface. They do share files (section 3), so each merge after the first is a rebase with conflicts in the manifest and the test counts.
- **Wave 2:** compound-files, once detection is merged. Scan-progress may still be in flight; whichever of the two merges second applies the walker row from its coordination section.
- **Wave 3:** todo-actions, once compound-files is merged.
- **Wave 4:** server-threads, once todo-actions is merged. It shares no interface with todo-actions, so it can also be developed in wave 3 beside it, from a tree that has scan-progress and compound-files; its pre-check for todo-actions then holds only after the rebase. Its benchmark needs a machine with nothing else running, so not while another plan builds or tests there.
- **Wave 5:** workspace-config-file, once everything else is merged.

The long pole is detection, then compound-files, then todo-actions: 35 tasks in a chain. Problems-panel and scan-progress (17 tasks) fit beside it, and so does server-threads (6 tasks) from wave 3 on. Do not run detection and compound-files at the same time; compound-files rewrites the functions detection is still changing.

### 2.4 Running counts

Every plan that asserts a count says "add N to what the test holds". In the order of 2.1 the numbers are:

| After | Settings | Commands | `NEW_KEYS` | Context keys | `PROTOCOL_VERSION` | Settings UI groups |
|---|---|---|---|---|---|---|
| `main` at `cedca59` | 65 | 37 | 4 | 22 | 1 | General 1, Highlights 2, Filtering 3, Tree 4, Buttons 5, Regex 6, Server 7 |
| 1 view-toggles | 67 | 39 | 6 | 24 | 1 | unchanged |
| 2 detection | 71 | 39 | 10 | 24 | **2** | Languages 7, Server 8 |
| 3 problems-panel | 72 | 39 | 11 | 24 | 2 | unchanged |
| 4 scan-progress | 73 | 40 | 12 | 24 | 2 | unchanged |
| 5 compound-files | 74 | 40 | 13 | 24 | 2 | unchanged (joins Languages) |
| 6 todo-actions | 79 | 45 | 18 | 24 | 2 | Actions 8, Server 9 |
| 7 server-threads | 80 | 45 | 19 | 24 | 2 | unchanged (joins Server) |
| 8 workspace-config-file | 81 | 46 | 20 | 24 | 2 | unchanged |

`CARRIED_KEYS` stays at 61 throughout. `PROTOCOL_VERSION` is bumped once for the whole epic, on the assumption that no release is cut between the first and the last plan. If one is cut after detection lands, the next plan that adds a message or a field must go to 3, and its "already 2, do not bump" note no longer applies.

## 3. Shared-file hot spots

These files are edited by several plans. Parallel branches will conflict in them; the fix is always "keep both sides", except where a row says otherwise.

| File | Plans (by order number) | What collides |
|---|---|---|
| `extension/package.json` | all eight | `contributes.configuration` (group order, new properties), `commands`, `menus`; todo-actions adds `keybindings`; config-file adds `jsonValidation`, `languages`, `restrictedConfigurations`. Group `order` values: Languages after Regex, Actions before Server, Server last. |
| `extension/src/test/unit/manifest.test.ts`, `importer.test.ts`, `extension/src/test/integration/commands.test.ts` | all eight | The absolute counts in test names and assertions. Take the table in 2.4, never the number in a plan's task text. |
| `extension/src/importer/keys.ts` | 1 to 8 | `NEW_KEYS` grows in each. |
| `extension/src/protocol.ts` and `crates/clippings-core/src/protocol.rs` | 2, 3, 4, 5, 6, 7 | Hand-kept mirrors. Detection: settings fields and the version. Problems: `Diagnostic`, `PublishDiagnosticsParams` (Rust only), settings fields. Scan-progress: `ScanProgressParams`, `ScanDiagnosticsResult`, two methods. Compound-files: `cell` on `reveal`, `languages.embeddedDocuments`. Todo-actions: four methods and their types. Server-threads: `server.threads` in the settings object and `threads` in `ScanRecord`, both in `protocol.ts` only (the Rust side is in `settings.rs` and `scan_diagnostics.rs`). |
| `crates/clippings-core/src/settings.rs`, `config.rs` | 2, 3, 4, 5, 6, 7 | New fields on `General` (3, 4), `RegexSettings` and `Languages` (2, 5), `Attributes` (3), a new `Actions` (6), a new `ServerSettings` and `CoreConfig.threads` (7); `Changes` gains `problems` (3) and `progress` (4), both kept in `Changes::any`. |
| `crates/clippings-core/src/server/mod.rs` | 2, 3, 4, 5, 6, 7 | The most contended Rust file. `rebuild_scan_state` and `send_status` (2, 3, 5, 7 each add warnings; scan-progress (4) moves the list into `Server::warnings()`, which the snapshot shares, so all of them go there); `scan_document` (2, 5, then 6 extracts a helper from it); `send_decorations` and `schedule_view` (3); `full_rescan`, `tick`, `next_deadline` (3, 4, and 7 in `full_rescan`); `handle_request`, which becomes `(&mut self, r, now: Instant) -> Option<Response>` after 4 and 6. |
| `crates/clippings-core/src/comments.rs`, `scanner.rs`, `extract.rs`, `pattern.rs` | 2, 5, 6 | One chain, not a merge problem if the order holds: detection defines, compound-files extends, todo-actions consumes. |
| `crates/clippings-core/src/walker.rs` | 4, 5, 7 | `walk_and_scan_observed(cfg, roots, pattern, languages, fs, cancel, progress)` is the combined signature; `walk_and_scan` forwards. Server-threads changes only the `.threads(...)` call inside it; the cap comes in `cfg`. |
| `crates/clippings-core/src/view/render.rs`, `view/tests.rs` | 5, 6 | `cell` on the reveal command (5); context value `todo`, withheld from nodes with a cell index (6). |
| `crates/clippings-core/src/lib.rs` | 2, 3, 4, 5, 6, 8 | `pub mod` lines: `detect`, `problems`, `progress`, `scan_diagnostics`, `compound`, `notebook`, `languages`, `actions`, `issue`, `config_file`. |
| `crates/clippings-core/tests/support/mod.rs` and the two scan goldens | 2, 5, 6 | Detection adds its own `build_detection_fixture` and must not touch the two existing snapshots. Compound-files adds files to `build_fixture` and regenerates both; any test that counts that fixture's files or todos changes in the same commit. Todo-actions adds hidden template files that must leave both unchanged. |
| `crates/clippings/src/main.rs` | 2, 5, 7, 8 | `load_config` grows twice: detection's two flags, then config-file's discovery. Combined signature is in the config-file plan's coordination section. Compound-files passes `Languages` to the walk and prints cells. Server-threads adds `--threads` and sets `cfg.threads` right after each `load_config` call, not through a parameter; config-file keeps those lines. |
| `extension/src/config/configuration.ts`, `read.ts`, `sync.ts` | 2, 5, 6, 7, 8 | `GROUPS` gains `languages` (2) and `actions` (6); `ConfigurationSources` gains two thunks (2), `serverThreads` (7) and `overrides` (8). `server` does not join `GROUPS`: only its `threads` is sent. Overrides must be applied before `languageAssociations` is computed. Every unit test that passes a `groups` literal changes with each new group. |
| `extension/src/config/clientSettings.ts` | 1, 4, 6, 8 | `Buttons` (1), `scanProgressMode` (4), `issueDestination`, `issueTemplates` (6), `scopesSetting` (8). All read the built configuration, which is what lets the config file override them. |
| `extension/src/extension.ts` | 2, 4, 6, 8 | Activation wiring: one subscription or registration block per plan. |
| `extension/src/server/connection.ts`, `messages.ts` | 4, 6 | New events and request methods. |
| `README.md` and `extension/README.md` | 2, 3, 4, 5, 6, 7, 8 | Seven plans add a section or table rows to both copies. Run `cmp README.md extension/README.md` after every merge. |
| `docs/superpowers/specs/2026-09-23-clippings-design.md` | 1, 6, 7, and this roadmap | View-toggles and todo-actions record their commands in sections 7 and 11.2. Server-threads edits 1, 5.3, 6.3, 7.2, 10.3 and 13. |
| `scripts/smoke-tillix.py`, `scripts/memprofile.py`, probe fixtures | 2 (then 4, 5, 6, 7 skip) | The version literals change once, in detection. |

## 4. Conflicts found and how they were settled

1. **Two features called "diagnostics".** Scan-progress had a request `clippings/diagnostics`, a module `diagnostics.rs` and types `Diagnostics` and `DiagnosticsResult`; problems-panel publishes LSP diagnostics with `protocol::Diagnostic` and `problems::diagnostics`. Both would have sat in `protocol.rs` and `lib.rs`. The scan-progress names now all carry `scan`: `clippings/scanDiagnostics`, `scan_diagnostics.rs`, `ScanDiagnostics`, `ScanDiagnosticsResult`, `method::SCAN_DIAGNOSTICS`, `Method.scanDiagnostics`, `ServerConnection.scanDiagnostics`, `src/scanDiagnostics/snapshot.ts`, `src/commands/scanDiagnostics.ts`. The command id `clippings.exportScanDiagnostics` did not change.
2. **Protocol version.** Four plans each bumped it from 1 to 2, and two stated "stays 1" with a final check that greps for `1`. Now: one bump, made by detection; the others skip it; problems-panel and config-file say "not changed by this plan" and no longer assert a value.
3. **Comment-syntax interface.** Detection, compound-files and todo-actions each defined their own lookup by language id, with three different signatures, and todo-actions called `syntax_for` and a three-argument `scan_text` that detection deletes. Now: detection's `SyntaxTable::resolve`, compound-files' `SyntaxTable::for_language` and `SyntaxMap` on top of it, and todo-actions consumes both and adds no lookup of its own. The compound-files spec's section 3 lists the mapping.
4. **The `languages` settings group.** Detection created `settings::Languages`; compound-files created `LanguageSettings` for the same wire key. Now one struct, `settings::Languages`, with both fields. Compound-files' planner type in `languages.rs` keeps the name `Languages` and is told apart by module path.
5. **Settings UI groups.** Detection put `languages.customPatterns` in the Regex group, compound-files made a Languages group at order 7 for `languages.embeddedDocuments`, and todo-actions put Actions at order 7 with Server at 8. Now: detection creates the Languages group (order 7) for `customPatterns`, compound-files adds its setting to it, and Actions takes 8 with Server at 9. The manifest tests assert the relations, not the numbers.
6. **Absolute counts.** Todo-actions asserted 70 settings, 9 new keys and 38, 41, 42 commands with no "if another plan landed" rule. It now has the table of 2.4 and an inline note at each number. The other plans already used relative counts.
7. **Closed notebooks.** Compound-files gives a closed notebook's todos cell-relative positions under the `.ipynb` URI. Problems-panel would have published diagnostics at those positions in the raw file, and todo-actions would have offered Edit and Remove on text no document holds. Now: such a todo gets no diagnostic and no `todo` context value, and `clippings/todo` answers `null` for it. Open cells are unaffected.
8. **Compound files and todo actions.** `clippings/todo` rescanned with a bare `scan_text`, which would have picked the wrong comment syntax in a Vue `<script>`. It now scans through the same choice `scan_document` makes and takes each span's syntax from the region.
9. **Comment-aware detection and Insert TODO.** The `recognised` check scanned a sample with an empty path, which under comment-aware detection falls back to the regex. `compose` now takes the path and language id.
10. **The walk.** Scan-progress added `walk_and_scan_observed`; compound-files added a `Languages` parameter to `walk_and_scan`. The combined signature is fixed (section 3).
11. **`handle_request`.** Scan-progress added a `now` parameter; todo-actions changed the return type. The combined signature is fixed.
12. **Status warnings.** Compound-files read detection's warnings from `self.pattern.syntax_warnings`; detection keeps them on `Server.syntax_warnings`. Corrected in the compound-files plan.
13. **The config file and settings it did not know.** It named two of the other plans' settings and left the rest to a note for "the person running the epic". It now lands last, lists all fifteen added keys (`server.threads`, the fifteenth, as one the file may not set), applies overrides before detection's `languageAssociations` is computed, keeps detection's two CLI flags in `load_config`, and its `GROUPS` test no longer says "five".
14. **`customHighlight` attributes.** Checked: only problems-panel adds one (`problemSeverity`). Detection considered a `wholeWord` attribute and rejected it in favour of `regex.wholeWordByTag`. No conflict.
15. **Goldens.** Detection forbids regenerating the two scan snapshots; compound-files regenerates them. No conflict in the fixed order, but it is noted in both directions.
16. **Server threads, added after the reconciliation.** Its snapshot field and the existing one share a name: the top-level `threads` stays the host's core count, and `threads` on a scan record is what that scan was given. The config-file plan and spec said no added key is refused in the file; they now refuse `server.threads` as a fifth key and count 81 settings. `--threads` therefore has no value in the file to take precedence over.

## 5. Decisions the owner may want to overturn

Most consequential first. "Spec n" is the row or item number in that spec's Decisions section. "Roadmap" marks a decision made while reconciling, which no spec author chose alone.

| # | Decision | Alternative | Source |
|---|---|---|---|
| 1 | Closed notebooks are always scanned cell by cell, with no setting. This changes results for existing users: positions become cell-relative and matches inside outputs disappear. | A `languages.notebooks` switch defaulting to today's raw-JSON scan. | compound-files, spec 4 |
| 2 | Built-in Vue, Svelte, Astro and HTML descriptors are always on. Label text in those files changes for everyone. | An enable setting, or a `disabled` field. | compound-files, spec 5 |
| 3 | Remove TODO deletes the comment with no confirmation, and Edit and Remove save a file that was clean before. | A confirm, at least for files not open in an editor; never saving. | todo-actions, spec 3 and 4 |
| 4 | The config file overrides user and workspace settings; only clicked view state sits above it. | User settings above the file. | config-file, spec 4 |
| 5 | A key in the config file replaces the whole value. Setting `highlights.customHighlight` there drops the default icons, and any `problemSeverity`, unless repeated. | Merge object settings, as VS Code does across scopes. | config-file, spec 3 |
| 6 | The config file is loaded in untrusted workspaces. | Ignore it until trust is granted. | config-file, spec 9 |
| 7 | Commands that write a setting the file overrides refuse and say why. | Write to settings anyway, or edit the file. | config-file, spec 14 |
| 8 | One protocol bump, to 2, for the whole epic, with no release in between. | A bump per feature, or a release between plans. | roadmap; detection 17, compound-files 14, scan-progress D13, todo-actions 20 |
| 9 | `server.threads` defaults to `0`, all cores, so nobody's scans get gentler until they set it. | Half the cores, or all but two, by default. The benchmark in the plan's Task 6 is the evidence to decide on. | server-threads, spec 1, 3 |
| 10 | Comment-aware detection is off by default, applies only while `regex.regex` is the default, and implies whole-word matching. | On by default, as better-todo-tree; a post-filter for any regex. | detection, spec 1, 3, 5 |
| 11 | The tag must be the first token of the comment. | A tag anywhere in a comment. | detection, spec 4 |
| 12 | A closed notebook's todos get no Problems entry and no Copy, Edit, Remove or Export action until the notebook is open. | Teach both features to open or address cells. | roadmap |
| 13 | The Problems panel is off by default; when on, a tag without a severity is `information`; the workspace scope is capped at 5,000 diagnostics with no setting. | Default severity `none`; a `maxProblems` setting. | problems-panel, spec 2, 5, 11 |
| 14 | Diagnostics ignore `highlights.enabled`, `hideFromTree`, the tree filter and the scan mode. | Mirror the tree exactly. | problems-panel, spec 10 |
| 15 | Scan progress defaults to `status bar`, and `none` removes the scanning text from the status bar altogether, which also removes the click-to-stop target. | Default `none`; `none` keeps today's bare text. | scan-progress, D4, D5 |
| 16 | The scan diagnostics snapshot shows real paths, globs, tags and regexes, with only the home directory replaced by `~`. | Full redaction with path ids. | scan-progress, D8 |
| 17 | The thread cap is per machine: the setting has `machine` scope, the config file may not set it, and the CLI takes it only from `--threads`. | A per-workspace value; a cap in the checked-in file, with the flag winning. | server-threads, spec 4, 7 |
| 18 | The cap limits threads, not priority, and applies to each scan of each window: two windows scanning at once use up to twice the number, and a cancelled scan can overlap the next for a moment. | Run scan threads at low priority, instead of or beside the cap. | server-threads, spec 8, 9 |
| 19 | Insert TODO gets the extension's first default keybinding, `ctrl+k t` / `cmd+k t`. The chord was chosen from memory and is not yet checked against VS Code's defaults. | No default keybinding, as view-toggles chose for its commands. | todo-actions, spec 9 |
| 20 | The server builds the issue markdown and parses templates, which adds the `yaml-rust2` crate to `clippings-core`. | The client does it with an npm YAML package. | todo-actions, spec 11 |
| 21 | Issue export goes to an untitled document by default; templates are offered whenever the repository has them. | Clipboard by default; templates opt-in. | todo-actions, spec 12, 15 |
| 22 | The permalink uses `origin`, else the first remote, and no git command runs in an untrusted workspace. | A remote setting; read-only git in Restricted Mode. | todo-actions, spec 16, 19 |
| 23 | `languages.customPatterns` sits in a new Languages settings group with `languages.embeddedDocuments`, not in Regex. | Keep it in Regex, as the detection spec first had it. | roadmap; detection spec 18 |
| 24 | The support snapshot is named "scan diagnostics" everywhere in code and protocol. | Rename the Problems-panel side instead. | roadmap |
| 25 | The config file lands last. | Land it early and have each later plan maintain `SETTING_KEYS` and the schema. | roadmap |
| 26 | A custom comment-pattern entry replaces the built-in syntax; mixed files get merged syntaxes under comment-aware detection. | Merge with the built-in. | detection, spec 10, 13 |
| 27 | In the CLI, `--comment-aware` and `--whole-word` can turn those behaviours on over the config file but not off, and `languageIds` in `customPatterns` do nothing there (with a warning). | Negating flags; a CLI option that supplies language associations. | roadmap |
| 28 | An unknown `general.showScanningProgress` string is read as `status bar`; every other enum setting is strict. | Strict, like `general.statusBar`. | scan-progress, D17 |
| 29 | The new title buttons are off by default and do not hide the old state-dependent buttons. | On by default; "cycle on" hides the three-state button. | view-toggles, spec 1, 2 |
| 30 | Two config loaders (TypeScript in the editor, Rust in the CLI) with hand-written JSONC stripping on both sides. | The server loads the file; a JSONC dependency. | config-file, spec 1, 15 |
| 31 | Markdown and raw notebook cells are scanned; cell todos sort by cell only for closed notebooks. | Code cells only; LSP notebook sync. | compound-files, spec 12, 13 |
| 32 | The thread cap is clamped to the core count, a change waits for the next scan, and an invalid value means all cores plus a warning. | Use the number as given; rescan or restart the scan at once; reject the configuration. | server-threads, spec 2, 5, 6 |
| 33 | Progress shows a count and the current file, never a percentage; the notification waits 500 ms. | A counting pre-walk. | scan-progress, D3, D15 |
| 34 | The diagnostic range is the tag and the message is the text after it, with the tag in `code`. | The whole line; `tree.labelFormat`. | problems-panel, spec 7, 8 |

## 6. Open points

These were not settled by the reconciliation.

1. **The todo-actions plan was written against today's code.** Its coordination section says how Tasks 1 to 6, 10 and 12 to 14 change, and inline notes mark the affected steps, but the test code inside Tasks 3, 4 and 6 still shows the old calls (`syntax_for(path)`, three-argument `scan_text`, `&'static` syntaxes). Whoever executes it must translate those as they go. Regenerating Tasks 3, 4 and 6 after compound-files has merged would be safer.
2. **The compound-files plan still holds its fallback task text** for a tree without detection. The binding section overrides it row by row; the same care applies.
3. **Comment-aware detection in compound files.** The base language `html` resolves to detection's merged syntax (`<!-- -->`, `//`, `/* */`), so `// TODO` in the markup of a Vue or HTML file still counts as a comment. Fixing it means dropping `html`, `htm`, `vue` and `svelte` from detection's merged entries once compound-files lands, which changes detection's comment-aware golden.
4. **Insert TODO inside a region.** `clippings/composeTodo` carries no position, so in a `.vue` file it always composes an HTML comment, also inside `<script>`. A position parameter and the document text would fix it.
5. **Actions and Problems entries for closed notebooks** are withheld, not implemented (decision 12).
6. **The scan diagnostics snapshot does not say whether a config file is in use.** Its `server.settings` shows the effective values, overrides included, but not where they came from. Adding `extension.configFile` (the path, home-relative, or null) is a small follow-up for whichever of scan-progress and config-file lands second.
7. **Unverified facts the specs flag themselves:** the `ctrl+k t` chord (todo-actions 2.1); whether `vscode.extensions.all` lists only the remote host's extensions (detection Task 8); whether `showTextDocument` focuses a notebook cell editor at VS Code 1.91 (compound-files 4.3); whether a `machine` scoped value in the local user settings is really ignored in a remote window (server-threads, spec section 5).
8. **The parity oracle** (`tests/oracle/`) is named by the detection and compound-files specs and does not exist in the repository.
9. **A release in the middle of the epic** breaks the single protocol bump (section 2.4).
10. **The default of `server.threads`** (decision 9) waits for the owner and for the benchmark table, which is taken only when server-threads is carried out.
