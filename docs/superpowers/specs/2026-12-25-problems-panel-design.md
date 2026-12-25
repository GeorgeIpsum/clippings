# Problems panel entries: design

Status: draft, awaiting owner review. Date: 2026-12-25.
Extends `docs/superpowers/specs/2026-09-23-clippings-design.md` ("the main spec"). Section numbers such as "main spec 5.10" point into it. The main spec's non-goal "no new features beyond todo-tree" is lifted for this work.

## 1. Goal

Each todo can appear as a diagnostic, so it shows in VS Code's Problems panel, as a squiggle under the tag, as a mark in the scrollbar and minimap, and in "Go to Next Problem" (F8). The severity is set per tag. The feature is off by default.

The server builds and publishes the diagnostics with the standard LSP notification `textDocument/publishDiagnostics`. `vscode-languageclient` turns them into Problems entries on its own, so the extension host gains no code on the hot path.

### Non-goals

- Quick fixes, code actions or related information on the diagnostics.
- Diagnostic tags (`unnecessary`, `deprecated`).
- A message format setting. The message is fixed (section 2.4).
- Applying the tree's filter text, `hideFromTree` or view mode to the Problems panel. The panel has its own filter box.
- A setting for the workspace cap (section 2.5).
- Importing severities from other extensions' settings.
- LSP pull diagnostics (`textDocument/diagnostic`).

## 2. User-visible behaviour

### 2.1 Settings

One new setting, in the General group after `clippings.general.showActivityBarBadge`:

| Key | Type | Default | Values |
|---|---|---|---|
| `clippings.general.problems` | string enum, window scope | `none` | `none`, `open files`, `workspace` |

- `none`: no diagnostics. Today's behaviour.
- `open files`: diagnostics for every open document that Clippings highlights, that is, whose scheme is in `general.schemes` and that passes the open-buffer admission rules (main spec 5.13).
- `workspace`: the same, plus every unopened file the index holds a disk result for inside a walked root (main spec 5.8, 5.9), up to the cap in section 2.5.

Description: "Show todos in the Problems panel. `open files` covers open editors; `workspace` adds every scanned file. Severity is set per tag with `problemSeverity` in `clippings.highlights.customHighlight` and `clippings.highlights.defaultHighlight`."

One new attribute, accepted in each `clippings.highlights.customHighlight.<key>` entry and in `clippings.highlights.defaultHighlight`:

| Attribute | Type | Values | Built-in default |
|---|---|---|---|
| `problemSeverity` | string enum | `error`, `warning`, `information`, `hint`, `none` | `information` |

The defaults of `customHighlight` and `defaultHighlight` do not change, so no shipped tag carries a severity.

That adds one setting to the manifest: 65 to 66 on `main` at `cedca59`, 71 to 72 in the epic's order (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`).

### 2.2 Severity resolution

The key of a todo is the same one decorations and the tree use: the group name when `general.tagGroups` maps its tag, else the tag (`Settings::key_of`). The severity is, in order:

1. `customHighlight[key].problemSeverity`, if it is one of the five values;
2. `defaultHighlight.problemSeverity`, if it is one of the five values;
3. `information`.

This is the lookup every other attribute uses (`Resolver::attr`). `none` means the todo gets no diagnostic. A todo without a tag resolves from step 2.

Example: every todo is information, `FIXME` and `BUG` are warnings, checked boxes stay out.

```json
"clippings.general.problems": "workspace",
"clippings.highlights.customHighlight": {
  "FIXME": { "icon": "flame", "problemSeverity": "warning" },
  "BUG":   { "icon": "bug",   "problemSeverity": "warning" },
  "[x]":   { "icon": "issue-closed", "problemSeverity": "none" }
}
```

### 2.3 What VS Code does with each severity

| Value | LSP severity | In VS Code |
|---|---|---|
| `error` | 1 | Problems panel, red squiggle, red file and folder names with a count in the Explorer, status bar error count |
| `warning` | 2 | Problems panel, yellow squiggle, yellow names in the Explorer, status bar warning count |
| `information` | 3 | Problems panel, blue squiggle |
| `hint` | 4 | three dots under the start of the tag in the editor only. VS Code does not list hints in the Problems panel |

The setting descriptions say that `hint` is editor-only, because that surprises people.

### 2.4 The diagnostic

| Field | Value |
|---|---|
| `range` | the tag (`tag_start` to `tag_end`). For a todo without a tag range: match start to match end, cut at the end of the line the match starts on (`text_end`) |
| `severity` | section 2.2 |
| `source` | `Clippings` |
| `code` | the tag as written in `general.tags`; omitted when the todo has no tag |
| `message` | the text after the tag (`after`); if empty the text before it (`before`); if empty the tag; if empty `TODO`. When the tag is not one of `general.tags` (a `regex.regex` without `$TAGS`, where the tag is the whole match), the tag comes before `before`: after, tag, before, `TODO`. Each non-empty continuation line of a multi-line todo is appended on its own line |

The Problems panel then reads `fix the retry loop  Clippings(TODO)  [Ln 12, Col 8]`, and typing a tag into the panel's filter box narrows to that tag.

Diagnostics for an open document follow its buffer, not the file on disk, in every scan mode and whatever `tree.autoRefresh` says, as decorations do. They update together with the decorations: at once when the document opens, and after `highlights.highlightDelay` milliseconds without edits. They do not depend on `highlights.enabled`.

### 2.5 Workspace cap

In `workspace` scope the server publishes at most 5,000 diagnostics for unopened files. Files are taken in path order; the first file that would pass the total is left out along with every file after it. Open documents are never capped and do not count. The cap counts diagnostics, so a todo whose severity is `none` takes no room. When the cap cuts anything, `clippings/status` carries the warning `Problems panel: showing only the first 5000 todos in unopened files`, shown once like the other configuration warnings. The text carries no count on purpose: the extension shows a warning again whenever the warning text changes, so a running total would raise a new notification on every index change in exactly the large workspaces the cap is for.

### 2.6 Commands, menus, keybindings

None are added. The setting is changed in the Settings editor. VS Code's own commands do the rest: View: Focus Problems (`workbench.actions.view.problems`), Go to Next Problem (F8), Go to Previous Problem (Shift+F8).

## 3. Architecture

Everything that decides or builds a diagnostic lives in the server. The extension changes only its manifest and type mirror.

### 3.1 Rust: `crates/clippings-core`

**`settings.rs`**

- `Attributes` gains `problem_severity: Option<String>` (wire name `problemSeverity`). It is a string, not an enum, so a misspelt value is a warning and not an unreadable configuration (main spec 6.3).
- New enum `ProblemsScope { None, OpenFiles, Workspace }` with serde names `none`, `open files`, `workspace`, default `None`. `General` gains `problems: ProblemsScope`.
- `Changes` gains `problems: bool`, set when `general.problems` changes. `Changes::any` includes it. A change to any `problemSeverity` or to `general.tagGroups` already sets `styles` and `view`, which reach both passes below, so it needs no flag of its own.

**New module `problems.rs`**, pure and unit-tested:

- `enum Severity { Error = 1, Warning = 2, Information = 3, Hint = 4 }` and `fn severity(settings: &Settings, tag: &str) -> Option<Severity>` implementing section 2.2 (`None` for `none`).
- `fn diagnostics(todos: &[Todo], settings: &Settings) -> Vec<Diagnostic>` implementing section 2.4. It needs only the `Todo` fields, never the file text, so disk results and buffer results go through the same function.
- `fn fingerprint(diagnostics: &[Diagnostic]) -> u64`, a hash used to skip unchanged files.
- `fn severity_warnings(settings: &Settings) -> Vec<String>`, modelled on `styles::colour_warnings`: one warning `Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)` listing every bad value.

**`protocol.rs`**

- `method::PUBLISH_DIAGNOSTICS = "textDocument/publishDiagnostics"`.
- `PublishDiagnosticsParams { uri: String, version: Option<i32>, diagnostics: Vec<Diagnostic> }`; `version` is left out of the JSON when `None`.
- `Diagnostic { range: Range, severity: u8, code: Option<String>, source: String, message: String }`; `code` is left out when `None`.

No custom `clippings/*` message is added, and this feature does not change `PROTOCOL_VERSION`. (Other specs of the 2026-12-25 epic raise it to 2; this one neither needs nor blocks that.)

Naming: "diagnostic" here always means an LSP diagnostic. The scan-progress spec's support snapshot uses the names `scan_diagnostics.rs`, `ScanDiagnostics…` and `clippings/scanDiagnostics`, so the two features share no identifier.

**`server/mod.rs`**

New state: `problems: BTreeMap<String, Published>`, keyed by the URI string last published, where `Published { fingerprint: u64, from_document: bool }`; `problems_due: Option<Instant>`, included in `next_deadline`; `problems_capped: bool` for the status warning; and `problems_hold: bool` for recovery (below).

*Document pass.* `send_decorations` already runs for a document when it opens, after each edit pause, and when configuration or admission changes, and it already makes sure the document's todos match its current version. It gains one step, inside the same `guarded` closure: when the scope is not `none` and the document is admitted, build `diagnostics(todos, settings)`. If the fingerprint differs from `problems[uri]`, publish with the document's `version` and the exact URI from `didOpen`, and record it with `from_document: true`. If the document is not admitted or the list is empty and an entry exists, publish an empty list and drop the entry. A panic keeps the previous state, as for decorations.

*Workspace pass.* `sync_problems()` runs when `problems_due` fires. `problems_due` is set to `now + VIEW_DELAY` (50 ms, coalescing) by `schedule_view`, by `didClose`, and by `Changes.problems`, but only while the scope is not `none` or `problems` is not empty. The pass:

1. Builds the wanted set. Every `from_document` entry whose document is still open and admitted is kept as is. In `workspace` scope it then walks the index's disk results in path order, skipping paths outside the walked roots and paths that have an open admitted document, and builds `diagnostics` for each under `uri::file_uri(path)` until the cap is reached; it stops at the first file that does not fit.
2. Publishes each wanted disk URI whose fingerprint differs from the recorded one, without a `version`.
3. Publishes an empty list for every recorded URI that is not wanted, and forgets it. This covers closed documents, deleted files, files that left the scan set, and the scope changing to `open files` or `none`.

The pass runs under `catch_unwind`; a panic logs an error and leaves the recorded state alone.

*Configuration.* On `Changes.problems`, every open document is put in `decorations_due` for now and `problems_due` is set. `send_status` adds `severity_warnings` and the cap warning to `warnings`.

*Recovery.* `recover` empties the index and starts a walk that refills it later. It sets `problems_due` (through `schedule_view`) and `problems_hold`. While `problems_hold` is set and the scope is `workspace`, the pass keeps every `from_document: false` entry as it is and does not read the disk index, so unopened files are not cleared and then published again. The walk result of the current scan generation clears `problems_hold` and schedules a pass, which then reconciles against the rebuilt index.

### 3.2 Data flow

```
edit -> didChange -> (highlightDelay) -> send_decorations
          scan buffer once -> decorations + diagnostics(todos) -> publishDiagnostics {uri, version}

walk / file event / didClose -> index -> schedule_view -> (50 ms) -> sync_problems
          disk results -> diagnostics -> diff by fingerprint -> publishDiagnostics per changed URI

publishDiagnostics -> vscode-languageclient -> DiagnosticCollection "clippings" -> Problems panel
```

### 3.3 Extension: `extension/`

- `package.json`: the `clippings.general.problems` setting, and the `problemSeverity` property with its enum in both `customHighlight.additionalProperties.properties` and `defaultHighlight.properties`.
- `src/protocol.ts`: `Attributes.problemSeverity?: string`, `type ProblemsScope`, `General.problems`.
- Nothing else. `general` and `highlights` are already sent whole in `initialize` and `clippings/configure` (`config/configuration.ts`). `vscode-languageclient` 10.1.1 handles `textDocument/publishDiagnostics` without registration: it converts each list off a queue, one URI at a time, and sets it on a diagnostic collection named after the client ID, `clippings`. It ignores `version`. No middleware is installed.
- `README.md` and `extension/README.md`: the same paragraph in both copies, per `CLAUDE.md`.

## 4. Edge cases and error handling

- **Hand-over between buffer and disk.** When a document closes, the pass drops its entry and, in `workspace` scope, publishes the disk result for its path. If the two URI strings are equal that is one replacing message; if they differ (another spelling of the path) the old URI is cleared and the new one filled in the same pass. A path with an open admitted document never gets a disk diagnostic, so a file is never listed twice.
- **Unsaved edits.** An open document's entries describe the buffer. Disk events for it change nothing until it closes.
- **Open document outside the walked roots, untitled documents.** They get diagnostics whenever they are admitted, as they get decorations, and lose them on close.
- **Notebooks.** Each open cell is its own document and gets its own diagnostics. Cells share their notebook's path, so an open notebook suppresses the disk result for the `.ipynb` file. A closed notebook in `workspace` scope is listed with positions in the raw JSON, which is how the tree treats it today. Once the compound-files spec lands, a closed notebook is scanned cell by cell and its todos carry a cell index with cell-relative positions; such todos get no diagnostic, because a diagnostic can only name the `.ipynb` file's URI, where those positions would be wrong. The notebook's todos then appear in the panel when it is opened.
- **Scan modes.** `open files` and `current file` walk nothing unless `general.rootFolder` is set, so `workspace` scope then adds nothing beyond open documents. In `current file` mode every open document still gets diagnostics, not only the active one: the Problems panel is not the tree.
- **`tree.autoRefresh` false.** Disk diagnostics change only when the index does, that is, on an explicit, periodic or git refresh. Open documents still update.
- **Invalid regex or glob.** The server keeps scanning with the previous pattern (existing behaviour), so diagnostics stay as they were.
- **Invalid severity.** A string outside the five values is skipped at that level and reported once in `clippings/status` warnings. A non-string makes the whole configuration unreadable, which the existing warning names by path, e.g. `highlights.customHighlight.TODO.problemSeverity: invalid type`.
- **Scope set to `none`.** The next pass publishes an empty list for every recorded URI, then `problems_due` is never set again.
- **Server crash or restart.** The language client disposes its diagnostic collection when the server stops, so entries vanish. The new instance starts with an empty `problems` map and publishes after its first document pass and first scan.
- **Cancelled scan.** The index keeps old results for files the scan did not reach (main spec 5.10); their diagnostics stay.
- **Older server through `clippings.server.path`.** It ignores the unknown keys and publishes nothing. No error.

## 5. Performance

- Scope `none`, the default: no diagnostics are built, `problems_due` is never set, no message is sent. Zero cost.
- Typing: no new timer and no new scan. Diagnostics reuse the scan the decoration pass already makes, and a message goes out only when the list changed. An edit that neither moves nor changes a todo sends nothing.
- Workspace pass: one walk over the disk results per coalesced index change, on the scheduler thread, the same order of work as the view rebuild next to it. Target: under 10 ms for 10,000 todos in 1,000 files when nothing changed, measured in `tests/perf.rs`.
- Extension host: the cost is the language client converting what it receives. After the first scan that is one message per file with todos, bounded by the 5,000 cap; afterwards one message per file whose todos changed. This is the one place the feature costs the extension host work in proportion to the workspace and not to what is visible, which is why it is opt-in and capped.
- Idle stays idle: nothing here polls.

## 6. Testing

- **Rust unit, `problems.rs`:** severity resolution through custom, default and built-in; group keys; `none`; invalid values; ranges for tagged, untagged and multi-line todos; message fallbacks; `code` omitted without a tag; fingerprint equal for equal lists.
- **Rust unit, `settings.rs`:** `general.problems` and `problemSeverity` deserialize from the client shape; defaults are `none` and unset; `changes_from` sets `problems` only for the scope, and `styles` and `view` for a severity change. `defaults_match_todo_tree` still passes.
- **Server tests, `server/tests.rs`**, in the style of the existing decoration tests: nothing is published with scope `none`; opening a document publishes with its version; an edit that leaves todos alone publishes nothing; closing clears in `open files` scope and hands over to the disk result in `workspace` scope without a second URI; a walk publishes per file and a repeat walk publishes nothing; a deleted file is cleared; switching to `none` clears everything; the cap cuts in path order and raises the warning, and the warning does not change while the cap keeps cutting; a panicking document keeps its entry; a panicking workspace pass keeps the recorded state; recovery publishes nothing for unopened files that did not change; open documents follow edits with `tree.autoRefresh` false; `current file` scan mode lists every open document.
- **Protocol integration, `crates/clippings/tests/lsp.rs`:** with `workspace` scope against the fixture workspace, the expected `textDocument/publishDiagnostics` messages arrive with the wire field names.
- **Extension unit:** `manifest.test.ts` counts one more setting than before (66 on `cedca59`) and checks both `problemSeverity` enums list the same five values; `protocol.test.ts` checks the new fields against the real server.
- **Extension integration, new `problems.test.ts`:** set `clippings.general.problems` and a severity, then read `vscode.languages.getDiagnostics(uri)` filtered to source `Clippings` for an open fixture file and for an unopened one; set it back to `none` and see them gone.
- **Perf:** the target in section 5.

## 7. Decisions

1. **The server publishes standard `textDocument/publishDiagnostics`; the extension adds no code.** Rejected: a custom `clippings/problems` message applied to an extension-owned `DiagnosticCollection`. It would duplicate what the language client already does and add host code for no gain.
2. **One enum `general.problems` (`none`, `open files`, `workspace`) instead of a boolean.** It follows `general.statusBar`, whose `none` default also means off. Rejected: `general.showInProblems: boolean`, which would need a second setting for the scope; and a new `clippings.problems.*` group, which would need a new group in the configuration object for one key.
3. **Both scopes ship.** vscode-todo-highlight covers open files only; vscode-todo-parser fills the panel from a whole-workspace parse. `open files` is nearly free; `workspace` is what lights up the Explorer and makes the panel complete. Rejected: open files only (cheapest, but the panel would disagree with the tree); workspace only (forces the host cost on everyone who turns the feature on).
4. **The attribute is `problemSeverity`.** It names the panel the user sees and reads well next to `hideFromTree`. Rejected: `diagnosticSeverity`, vscode-todo-highlight's name, familiar to its users but an API word.
5. **With the feature on, a tag without a severity is `information`.** Turning the setting on shows todos at once. Rejected: default `none` as in vscode-todo-highlight, where enabling diagnostics shows nothing until every keyword is given a severity.
6. **`hint` is offered** although VS Code keeps hints out of the Problems panel; it is the quiet editor-only option, and the description says so. vscode-todo-highlight leaves it out. Rejected: four values only.
7. **The range is the tag, not the comment or the line.** A squiggle under whole comments is loud. Rejected: the whole line (vscode-todo-parser) and the decoration range from `type`, which would tie squiggles to highlight settings and needs the file text, which disk results do not keep.
8. **The message is the text after the tag, with the tag in `code`.** This is where vscode-todo-highlight ended up. Rejected: reusing `tree.labelFormat`, whose default repeats the tag and which may hold `${filepath}` and `${line}`, both already columns in the panel.
9. **Open documents update on the decoration pass and its `highlights.highlightDelay`.** One scan, one timer, squiggles and highlights move together. Rejected: the 150 ms tree buffer timer (it does not run for the index when `tree.autoRefresh` is false) and a new delay setting.
10. **Diagnostics ignore `highlights.enabled`, `hideFromTree`, the tree filter and the scan mode's rule for which buffers feed the tree.** The panel is its own surface with its own filter; `problemSeverity: none` is its hide switch. Rejected: mirroring the tree exactly, which would make `current file` mode drop squiggles from every other open editor.
11. **A fixed cap of 5,000 diagnostics for unopened files, with a constant status warning.** It bounds the extension host cost named in section 5. Rejected: naming the total in the warning (`... of N`), because each new N is a new warning text and so a new notification. Rejected: no cap (a pathological workspace floods the host), and a `maxProblems` setting (one more knob for a rare case).
12. **No command, menu entry or keybinding.** Rejected: a `clippings.toggleProblems` command in the view's overflow menu; a three-value setting does not toggle cleanly, and the setting is rarely changed.
13. **This feature does not bump `PROTOCOL_VERSION`.** The change is additive in both directions: an old server ignores the keys, an old client never sends them. Rejected: bumping it for this feature, which would make a mismatched pair refuse to start over a feature that is off by default. The epic as a whole still ships at version 2, because detection, compound-files, scan-progress and todo-actions each need the bump.
14. **`problemSeverity` is a loose string on the wire.** A typo costs one warning instead of the whole configuration. Rejected: a serde enum, which would turn a typo into "Invalid configuration, keeping the previous one".
15. **Unchanged lists are skipped by a fingerprint kept in the server.** Rejected: revision counters inside `index.rs`, which would be cheaper per pass but spread the feature into the index.
