# Todo Actions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add five commands that act on one todo: insert at the cursor, copy, edit and remove from the tree, and export as GitHub issue markdown, optionally laid out in one of the repository's issue templates.

**Architecture:** The server decides everything about text: it composes inserted comments from its comment-syntax table, re-scans the target text on demand to find a todo and its three spans, and builds the issue markdown (git lookups and template parsing on a worker thread). The extension only shows prompts, verifies that each span's text still matches the document, applies one `WorkspaceEdit`, and writes to the clipboard or an untitled document. Four new requests carry this, under protocol version 2.

**Tech Stack:** Rust 1.98.1 (workspace `rust-version` 1.85), `lsp-server` 0.10, `crossbeam-channel`, `serde`, new dependency `yaml-rust2` `=0.13.2` (default features off). TypeScript 7.0.2, `vscode-languageclient` 10.1.1, mocha 11.8.0, `@vscode/test-cli` 0.0.15, `engines.vscode` `^1.91.0`.

**Spec:** `docs/superpowers/specs/2026-12-25-todo-actions-design.md` ("the spec"). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` ("the base spec"). Read the spec before any task; section numbers below (§2.4 and so on) point into it.

## Global Constraints

- Do the work on a feature branch, not on `main`.
- `PROTOCOL_VERSION` is `2` on both sides after Task 1. In the roadmap's order the detection plan has already set it to 2: Task 1 then skips the constant and every version literal and adds only the wire types and the context value (see "Epic coordination"). `extension/src/protocol.ts` mirrors `crates/clippings-core/src/protocol.rs` field for field; a task that changes one changes the other in the same commit.
- A new setting goes in three places in the same task: `extension/package.json` `contributes.configuration`, the Rust settings model (`crates/clippings-core/src/settings.rs`) when the server reads it, and the importer's key lists (`extension/src/importer/keys.ts`).
- `README.md` and `extension/README.md` are one document kept as two copies. Change both identically and run `cmp README.md extension/README.md` (no output) before committing.
- The extension stays a relay. It never decides what a comment is, where it starts or ends, or what the issue markdown says.
- Every prompt and message goes through `extension/src/ui/prompts.ts` (`Prompts.input`, `pickItem`, `message`), so integration tests can script and read them. Message texts are copied verbatim from the spec; they are listed in the tasks that show them.
- A message with no actions is fired as `void prompts.message(...)` and never awaited, as every existing call does (`extension.ts:92`, `status/controller.ts:38`). Its promise settles only when the user closes the notification, so an awaited one hangs the command and the test that runs it. The one awaited message in this plan is the `Copy Title` one in Task 14, which has an action and so can be scripted.
- A command is declared in `package.json` in the task that registers it, never earlier: `extension/src/test/integration/commands.test.ts` fails when a declared command is not registered or was not run by its `runs each command at least once without error` test. Tasks 12 to 14 each raise the command count in that file and in `manifest.test.ts` by one, three and one (38, 41, 42 from `cedca59`'s 37; 41, 44, 45 from the 40 the roadmap's order gives) and add one `run(...)` line per new command.
- Nothing here runs on the scan, index or view-diff paths. No new timers, watchers or caches.
- Git commands run through `std::process::Command` without a shell, each with a 5 second limit, and only when the request's `permalink` flag is true. Never `git status` or `git diff`.
- A module that an extension unit test imports may reference `vscode` only through `import type`.
- Rust gate before every commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `INSTA_UPDATE=no cargo test --all`.
- Extension gate before every commit that touches `extension/`: `pnpm -C extension typecheck`, then `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`. Tasks 12 to 14 also run `pnpm -C extension test:integration`.
- TypeScript style: two-space indents, single quotes, trailing commas, lines under 120 columns. No formatter.
- Commit messages: the subject given in the task, a blank line, then your model attribution trailer.
- No dependency is added to `extension/package.json`.

## Epic coordination (2026-12-25 batch)

**Owner ruling on unsaved files (2026-12-25, after the plan was written).** Edit and Remove must refuse a document with unsaved changes; see ruling 8 and spec decision 3. The step text and tests of Task 13 (`leaves an already dirty document unsaved`, `wasDirty`, the notebook-cell test asserting the notebook stays dirty) and the README sentence in the last task still describe the old behaviour and must be rewritten to the ruling when Tasks 3, 4 and 6 are regenerated.

This plan is one of seven written in parallel, and it was written against `main` at `cedca59` without sight of the others. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. In that order this plan lands **sixth**: after view-toggles, detection, problems-panel, scan-progress and compound-files, and before workspace-config-file. Detection and compound-files rewrite the comment-syntax code this plan calls, so the points below override the task text wherever the two differ. Before Task 1, confirm the starting state: `grep -n "SyntaxTable\|for_language" crates/clippings-core/src/comments.rs` and `grep -n "pub enum Plan" crates/clippings-core/src/languages.rs` must both print something. If either prints nothing, stop and ask the person running the epic.

**Protocol version (Task 1).** `PROTOCOL_VERSION` is already 2. Do not touch the constant or any version literal listed under Task 1's Files, and do not add a second "version 1 client is rejected" test if one exists. Add the methods, the wire types and the context value. The commit subject becomes `feat(protocol): todo action messages and a todo context value`.

**Counts.** Add this plan's numbers to whatever the tests hold when you start; never write the absolute numbers in the task text.

| | `cedca59` (task text) | On landing, in the roadmap's order |
|---|---|---|
| Settings (Task 2) | 65 to 70 | 74 to 79 |
| `NEW_KEYS` (Task 2) | 4 to 9 | 13 to 18 |
| Commands (Tasks 12, 13, 14) | 37 to 38, 41, 42 | 40 to 41, 44, 45 |

**Settings groups (Task 2).** The detection plan has added a Languages group at order 7 and moved Server to 8. Actions goes directly before Server and Server stays last: Regex 6, Languages 7, **Actions 8, Server 9**. The manifest test asserts the relation, not the numbers: `Actions.order === Languages.order + 1` and `Server.order === Actions.order + 1`, and it is named `declares the Actions group between Languages and Server`. Every `groups` literal that already has `languages: {}` gains `actions: {}` next to it.

**Comment syntax (Tasks 3, 4 and 6).** `comments.rs` no longer has `syntax_for` or `&'static` tables. What exists instead, from detection and compound-files:

- `CommentSyntax { line: Vec<String>, block: Vec<(String, String)> }`, owned, with `CommentSyntax::none() -> Arc<CommentSyntax>`.
- `ScanPattern.syntax: Arc<SyntaxTable>`, with `resolve(&self, path: &str, language_id: Option<&str>) -> Option<&CommentSyntax>` and `for_language(&self, name: &str) -> Option<Arc<CommentSyntax>>`.
- `scan_text(p, text, path, language_id: Option<&str>) -> Vec<Todo>` and `scan_text_mapped(p, text, path, language_id, map: &SyntaxMap) -> Vec<Todo>`; `SyntaxMap::at(offset) -> &CommentSyntax`.
- `Server.languages: Arc<languages::Languages>` with `plan(path, language_id) -> Plan` (`Notebook`, `Compound(&Descriptor)`, `Plain`), and `Document.language_id`.

So:

1. **Do not add `comments::syntax_for_language`** (Task 3, Step 3 is dropped). This plan's "Produces" for Task 3 becomes: `CommentSyntax::is_none(&self) -> bool` and `actions::compose`. Language ids go through `SyntaxTable::for_language`. Task 3's Step 1 assertions are written against the default table: `let t = pattern::build(&CoreConfig::default()).unwrap().syntax;` then `t.for_language("typescriptreact").unwrap().line == ["//"]`, and `t.for_language("plaintext")` is `None`. If an id in Step 3's list does not resolve (compound-files' alias table is shorter than that list), add an alias for it to the alias table in `comments.rs`, pointing at an extension of the same syntax family; do not start a second table.
2. **`syntax_for(path)` becomes `pattern.syntax.resolve(path, None)`**, which returns `Option<&CommentSyntax>`. `compose` and `spans` keep taking `&CommentSyntax`; a caller with `None` passes `&CommentSyntax::default()` (no leaders, no pairs), for which `is_none()` is true.
3. **`compose` takes the document's path and language id** and checks its candidates the way a real scan would: `compose(pattern, syntax, format, tag, path: &str, language_id: Option<&str>)`, calling `scan_text(pattern, sample, path, language_id)` in place of `scan_text(pattern, sample, "")`. With comment-aware detection on, a scan of path `""` has no known syntax and falls back to the regex, so the `recognised` flag would describe the wrong path. Add one test: comment-aware on, `a.py`, the composed `# TODO ` is recognised.
4. **`compose_todo` (Task 6)** picks its syntax as `resolve(&uri_path(uri), None)`, else `for_language(&language_id)`, else none, and passes `compose` the path and, for an `untitled` or `vscode-notebook-cell` URI with a non-empty id, `Some(&language_id)` (detection's rule for when an id takes part in a scan). In a compound file the syntax is the descriptor's base language, because the request carries no position; inserting inside a Vue `<script>` therefore gives an HTML comment. That is a known limit, listed in the roadmap.
5. **`locate` (Task 6) scans the way the server scans that document**, not with a bare `scan_text`. Take the choice `Server::scan_document` makes (compound-files Task 8) out into one helper that both call, so the two cannot drift; it returns the todos and the `SyntaxMap` it used. For a closed `file:` document the plan is `self.languages.plan(path, None)`: `Plain` scans with `scan_text(p, text, path, None)`; `Compound(d)` scans with `scan_text_mapped(p, text, path, None, &d.map(text))`; `Notebook` answers `None` (point 6). `Located` gains `syntax: CommentSyntax`, a clone of the map's syntax at the todo's start byte, and `todo_details` passes it to `spans`. So Edit and Remove in a Vue `<script>` strip `*/`, not `-->`. Add one test for that.
6. **Closed notebooks.** After compound-files, a todo of a notebook that is not open is a node with `TodoData.cell_index: Some(n)` under the `.ipynb` file's URI, with positions inside the cell. No document holds that text. So: in `view/render.rs` the context value is `"todo"` for `Kind::Todo` **only when `cell_index` is `None`**, which keeps Copy, Edit, Remove and Export off those nodes' menus; and `locate` answers `None` for a node whose data has a cell index. Add an assertion to the `view/tests.rs` test of Task 1 and one `tests/server.rs` case. Once the notebook is open its cells are documents, their nodes have no cell index, and everything in this plan applies to them unchanged (ruling 16).

**`handle_request` (Task 5).** The scan-progress plan has given it a second parameter. The signature after this plan is `handle_request(&mut self, r: Request, now: Instant) -> Option<Response>`. Its `clippings/scanDiagnostics` arm, like every existing arm, answers inline with `Some`.

**Fixtures (Task 10).** compound-files has added files to `build_fixture` and regenerated the two scan goldens. This plan's template files still must not change them (ruling 4): run the golden test with `INSTA_UPDATE=no` before and after.

**Keybinding (Task 12).** This is still the manifest's first `keybindings` entry; no other plan of the batch adds one.

**Problems panel.** No interaction: diagnostics are rebuilt from the next scan after an edit, like decorations.

**Config file.** `actions.insertFormat`, `issueTitleFormat` and `issueContextLines` reach the server inside the configuration object, and the two client-only keys are read with `issueDestination(sync.current)` and `issueTemplates(sync.current)`. Keep it that way: the workspace-config-file plan, which lands last, applies its overrides inside `buildConfiguration`, so anything read from `sync.current` honours the file and anything read with `vscode.workspace.getConfiguration` would not. The same holds for `general.tags` in Insert TODO.

## Plan rulings

The spec leaves these open or contradicts itself. Each ruling below is binding for this plan; Task 15 records them in the spec.

1. **Repository root without git.** `clippings/issueTemplates` has no trust flag, yet an untrusted workspace must run no git command. So the repository root, used for template discovery and the displayed path, is the nearest ancestor of the file's directory that holds a `.git` entry, found through `Fs::exists`; else the file's tree root. Git itself runs only inside `clippings/issue` with `permalink: true`, and the permalink's path is git's own `--show-prefix` plus the file name.
2. **`Issue.template`.** `Issue` gains `template: string | null`, the template file actually used, so the client can show `issue template not found` when it asked for one and got `null`.
3. **Where protocol tests live.** The in-memory harness `crates/clippings-core/tests/server.rs` holds the new protocol tests (it is the repo's protocol integration suite). `crates/clippings/tests/lsp.rs` only gets the version changes.
4. **Goldens.** There are no view snapshots; the context value is pinned by an assertion in `view/tests.rs`. The fixture's template files are in a hidden directory and contain no tags, so the two scan goldens must not change.
5. **`Fs::read_dir`.** The `Fs` trait gains `read_dir`, needed to list `.github/ISSUE_TEMPLATE` case-insensitively.
6. **Comment end.** A comment that starts with a block opener whose closer is on the match's last line ends at that closer. Any other comment ends at the last line's end without trailing whitespace. Two todos in one line comment: the first one's spans run to the line end and include the second.
7. **Remove and trailing whitespace.** When only whitespace follows the comment on its last line, `remove` also takes that whitespace (not the line terminator).
8. **Saving.** Edit and Remove are refused on a document with unsaved changes (`document.isDirty`, a notebook cell's notebook `isDirty`, or any untitled document) with the warning `Clippings: <file name> has unsaved changes. Save it and try again.` and no edit. On a clean document they apply the edit and save it (for a cell, save the notebook).
9. **Notebook cells.** No permalink line. The heading keeps `path:line` with the notebook's path and the line inside the cell.
10. **Empty tag.** The todo block heading is `**TODO**` when the todo has no tag. A title with neither tag nor text is `<filename>:<line>`.
11. **Title length.** The 256-character cut applies to the whole title, template prefix included.
12. **Remote URLs.** Two or more path segments are accepted (`group/sub/repo`). An `ssh://` port is dropped; an `https://` port is kept.
13. **Invalid templates.** A template with no `name`, a markdown template without front matter, and a form without a `body` list are left out and logged at warn level, like unreadable YAML.
14. **`no TODO on this line`** is an information message.
15. **No tags configured.** With `general.tags` empty the server scans for `TODO` (`CoreConfig::effective_tags`, `Settings::tags`). Insert TODO does the same: it inserts `TODO` without a pick. The spec's `no tags are configured` warning is dropped, because it refused the one tag the tree was showing.
16. **Documents that are not files.** The server reads a todo's text from disk only for a `file:` URI. For any other scheme (notebook cell, untitled) it uses the open buffer or answers `null`: `uri_to_path` maps a cell URI to the notebook's `.ipynb` file, whose JSON is not the cell's text. The todo block's fence has an empty info string for these documents, since a notebook path's extension says nothing about the cell's language.
17. **Large closed files.** A closed file above `scanner::HEAP_LIMIT` (64 MB) is not read for an action; the request answers `null` and the client shows `that TODO is no longer there`. The scanner streams such files, so they can have todo nodes, and reading one whole on the main loop would stall tree requests.
18. **Template pick labels.** `Prompts.pickItem` answers with a label only, so labels must be unique. A template whose `name` repeats in the listing, or is literally `No template`, is shown as `<name> (<file base name>)`.
19. **HEAD blob decoding.** The HEAD blob goes through `scanner::decode` before the anchor comparison, as the working text does, so UTF-16 files and files with a UTF-8 BOM anchor. A blob that does not decode (binary) gives a link without an anchor.
20. **Shutdown during an export.** A worker holds a clone of the connection's sender, and `run_stdio` cannot finish until every clone is dropped. The server sets a `closing` flag when its loop ends; `repo_info` checks it before each git call and while waiting for one, and kills the child. An export in flight at exit therefore ends within one poll interval, not after up to four 5 second limits.

## Review Focus

Inputs the spec implies but its test list does not exercise. Each has a test in the task named.

1. Two todos on one line (`// HACK: two // XXX on one line`): removing the second leaves the first intact; the first one's spans cover the whole line comment. Task 4.
2. Tab indentation and a tab between code and comment: `remove` takes whole tab-indented lines, and the tab run before a trailing comment. Task 4.
3. An issue template saved with CRLF line endings or a UTF-8 BOM: still parsed, and the body carries no `\r`. Task 9.
4. A file path with a space, `#` and non-ASCII characters: every permalink path segment is percent-encoded and the `#L` anchor still works. Task 8.
5. Edit or Remove on a document with unsaved changes: refused with the unsaved-changes warning; the buffer and the file on disk are both untouched. Task 13.
6. A notebook cell: a todo in an open cell is found, edited in the cell and never saved by the action; a cell the server does not hold answers `null` and never falls back to the `.ipynb` JSON. Tasks 6, 10 and 13.
7. A span whose text no longer matches the document, and a file deleted before the edit: each gives its exact warning and changes nothing. Task 13.

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `crates/clippings-core/src/protocol.rs` | modify | the four methods and their wire types |
| `crates/clippings-core/src/lib.rs` | modify | `PROTOCOL_VERSION = 2`; `pub mod actions; pub mod issue;` |
| `crates/clippings-core/src/settings.rs` | modify | `Actions` |
| `crates/clippings-core/src/comments.rs` | modify | `syntax_for_language` |
| `crates/clippings-core/src/actions.rs` | create | `compose`, `spans` (pure) |
| `crates/clippings-core/src/issue.rs` | create | title, excerpt, todo block, URLs, templates, document |
| `crates/clippings-core/src/fs.rs` | modify | `Fs::read_dir` |
| `crates/clippings-core/src/uri.rs` | modify | `encode_segment` becomes `pub(crate)` |
| `crates/clippings-core/src/server/git.rs` | modify | `repo_info` with a time limit |
| `crates/clippings-core/src/server/mod.rs`, `main_loop.rs` | modify | deferred responses, dispatch, the `closing` flag |
| `crates/clippings-core/src/server/tests.rs` | modify | deferred reply tests, the large-file test |
| `crates/clippings-core/src/server/actions.rs` | create | the four handlers (`impl Server`) |
| `crates/clippings-core/src/view/render.rs` | modify | `contextValue: "todo"` |
| `crates/clippings-core/tests/server.rs`, `tests/support/mod.rs` | modify | protocol tests, fixture templates |
| `extension/src/protocol.ts`, `server/messages.ts`, `server/connection.ts` | modify | mirror, request types, four methods |
| `extension/src/config/configuration.ts`, `config/clientSettings.ts` | modify | `actions` group, client-only keys |
| `extension/src/state/viewState.ts` | modify | `lastInsertTag` |
| `extension/src/actions/text.ts` | create | pure helpers |
| `extension/src/commands/insertTodo.ts`, `commands/todoActions.ts`, `export/issue.ts` | create | the commands |
| `extension/package.json`, `importer/keys.ts` | modify | commands, menus, keybinding, settings |
| `extension/src/testApi.ts` | modify | `resetInsertNotice` test hook |
| `extension/src/test/unit/actions.test.ts`, `test/integration/actions.test.ts` | create | tests |
| `extension/src/test/integration/commands.test.ts`, `test/unit/manifest.test.ts` | modify | command counts and one run per new command |
| `tests/fixtures/workspace/.github/ISSUE_TEMPLATE/bug_report.md` | create | integration fixture |

---

### Task 1: Protocol version 2, wire types and the todo context value

**Files:**
- Modify: `crates/clippings-core/src/lib.rs`, `crates/clippings-core/src/protocol.rs`, `crates/clippings-core/src/view/render.rs`, `crates/clippings-core/src/view/tests.rs`
- Modify (version literal `1` to `2`): `crates/clippings-core/src/server/tests.rs` (2 places), `crates/clippings-core/tests/server.rs:31`, `crates/clippings/tests/lsp.rs` (lines 33, 218), `crates/clippings/tests/cli.rs:12`, `crates/clippings-core/src/protocol.rs` test, `scripts/memprofile.py:318`, `scripts/smoke-tillix.py:289`, `extension/src/test/unit/serverResolution.test.ts` (lines 92, 172), `extension/src/test/integration/server.test.ts` (lines 108, 154, 476)
- Modify: `extension/src/protocol.ts`, `extension/src/server/messages.ts`, `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Produces (Rust, `protocol.rs`, all `Clone, Debug, PartialEq, Serialize, Deserialize`, `rename_all = "camelCase"`):
  - `method::COMPOSE_TODO = "clippings/composeTodo"`, `method::TODO = "clippings/todo"`, `method::ISSUE_TEMPLATES = "clippings/issueTemplates"`, `method::ISSUE = "clippings/issue"`
  - `#[serde(untagged)] enum TodoRef { Node { id: String }, Cursor { uri: String, position: Position } }`
  - `struct Span { range: Range, text: String }`
  - `struct ComposeTodoParams { uri: String, language_id: String, tag: String }`, `struct ComposeTodoResult { text: String, cursor: u32, recognised: bool }`
  - `struct TodoParams { target: TodoRef }`, `struct TodoResult { todo: Option<TodoDetails> }`
  - `struct TodoDetails { uri: String, tag: String, sub_tag: Option<String>, after: String, comment: Span, edit: Span, remove: Span, tag_length: u32 }`
  - `struct IssueTemplatesParams { uri: String }`, `struct IssueTemplatesResult { templates: Vec<IssueTemplate> }`, `struct IssueTemplate { file: String, name: String, description: String }`
  - `struct IssueParams { target: TodoRef, template: Option<String>, permalink: bool }`, `struct IssueResult { issue: Option<Issue> }`, `struct Issue { title: String, body: String, document: String, template: Option<String> }`
- Produces (TypeScript, `protocol.ts`): `PROTOCOL_VERSION = 2`; `Method.composeTodo`, `Method.todo`, `Method.issueTemplates`, `Method.issue`; `type TodoRef = { id: string } | { uri: string; position: Position }`; interfaces `Span`, `ComposeTodoParams`, `ComposeTodoResult`, `TodoParams`, `TodoResult`, `TodoDetails`, `IssueTemplatesParams`, `IssueTemplatesResult`, `IssueTemplate`, `IssueParams`, `IssueResult`, `Issue`, with the camelCase field names above and `null` for `Option`.
- Produces (`messages.ts`): `ComposeTodo`, `Todo`, `IssueTemplates`, `IssueRequest`, each `new RequestType<Params, Result, void>(Method.x)`.

- [ ] **Step 1: Write the failing Rust tests**

In `protocol.rs` `mod tests`:

```rust
#[test]
fn todo_ref_is_a_node_id_or_a_cursor() {
    let node: TodoRef = serde_json::from_str(r#"{"id":"w/t:1:0"}"#).unwrap();
    assert_eq!(node, TodoRef::Node { id: "w/t:1:0".into() });
    let cursor: TodoRef =
        serde_json::from_str(r#"{"uri":"file:///a.ts","position":{"line":2,"character":5}}"#).unwrap();
    assert!(matches!(cursor, TodoRef::Cursor { ref uri, position } if uri == "file:///a.ts" && position.line == 2));
}

#[test]
fn action_results_are_camel_case() {
    let v = serde_json::to_value(TodoDetails { /* any values */ }).unwrap();
    assert!(v.get("subTag").is_some() && v.get("tagLength").is_some());
    let v = serde_json::to_value(IssueResult { issue: None }).unwrap();
    assert_eq!(v["issue"], serde_json::Value::Null);
}
```

In `view/tests.rs`, in the test that asserts `v.nodes[&b].context_value.as_deref() == Some("file")`, add:

```rust
assert_eq!(v.nodes[&format!("{b}/t:1:0")].context_value.as_deref(), Some("todo"));
```

In `crates/clippings/tests/lsp.rs`, add `lsp_rejects_a_version_1_client`: the body of `lsp_rejects_a_mismatched_protocol_version` with `"protocolVersion": 1`. In `crates/clippings/tests/cli.rs` change the probe assertion to `assert_eq!(v["protocolVersion"], 2);`.

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p clippings-core --lib -- protocol:: view::` and `cargo test -p clippings --test lsp --test cli` (cargo takes one test-name filter before `--`; several go after it)
Expected: compile errors for the missing types; after stubbing, `lsp_rejects_a_version_1_client` and the probe test FAIL.

- [ ] **Step 3: Implement**

Set `PROTOCOL_VERSION: u32 = 2` in `lib.rs`. Add the methods and types to `protocol.rs`. In `view/render.rs`, the `Kind::Todo | Kind::Extra` arm sets `context_value: (n.kind == Kind::Todo).then(|| "todo".into())`. Change every version literal listed under Files.

- [ ] **Step 4: Mirror in TypeScript**

Edit `protocol.ts` and `messages.ts` as in Interfaces. In `protocol.test.ts`, extend the `children` test: fetch the children of the root down to the file node and assert one node has `contextValue === 'todo'`.

- [ ] **Step 5: Run both gates**

Run: the Rust gate, then the extension gate.
Expected: all PASS. `scripts/dist/check.sh` reads the version from `protocol.ts` and needs no change.

- [ ] **Step 6: Commit**

```bash
git add -A crates scripts extension/src
git commit -m "feat(protocol): version 2 with todo action messages and a todo context value"
```

---

### Task 2: The `actions` settings group

**Files:**
- Modify: `crates/clippings-core/src/settings.rs`
- Modify: `extension/package.json`, `extension/src/protocol.ts`, `extension/src/config/configuration.ts`, `extension/src/config/clientSettings.ts`, `extension/src/importer/keys.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `importer.test.ts`, `configuration.test.ts`, `protocol.test.ts`

**Interfaces:**
- Produces (Rust): `pub struct Actions { pub insert_format: String, pub issue_title_format: String, pub issue_context_lines: u32 }` with `#[serde(rename_all = "camelCase", default)]` and defaults `"${tag} "`, `"${tag}: ${after}"`, `3`; `Settings.actions: Actions`. `Actions::context_lines(&self) -> u32` returns `issue_context_lines.min(20)`.
- Produces (TypeScript): `interface Actions { insertFormat: string; issueTitleFormat: string; issueContextLines: number }`; `Settings.actions: Actions`; `GROUPS` gains `'actions'`; in `clientSettings.ts`: `type IssueDestination = 'document' | 'clipboard' | 'document and clipboard'`, `issueDestination(settings: Settings): IssueDestination` (default `'document'`), `issueTemplates(settings: Settings): 'ask' | 'never'` (default `'ask'`), both reading the raw `settings.actions` object as `buttons()` reads `tree.buttons`.

- [ ] **Step 1: Write the failing tests**

`settings.rs`:

```rust
#[test]
fn actions_defaults_and_no_server_action_on_change() {
    let base = Settings::default();
    assert_eq!(base.actions.insert_format, "${tag} ");
    assert_eq!(base.actions.issue_title_format, "${tag}: ${after}");
    assert_eq!(base.actions.issue_context_lines, 3);
    let s: Settings = serde_json::from_str(
        r#"{"actions":{"insertFormat":"${tag}(me): ","issueContextLines":99,"issueDestination":"clipboard","issueTemplates":"never"}}"#,
    ).unwrap();
    assert_eq!(s.actions.insert_format, "${tag}(me): ");
    assert_eq!(s.actions.context_lines(), 20);
    assert!(!s.changes_from(&base).any());
}
```

`manifest.test.ts`: rename the settings test to `declares 70 settings, ...` and assert `keys.length === 70` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"); add (with the group assertions changed as "Epic coordination" says):

```ts
it('declares the Actions group at order 7 and moves Server to 8', () => {
  const groups = manifest.contributes.configuration;
  assert.equal(groups.find((g) => g.title === 'Actions')?.order, 7);
  assert.equal(groups.find((g) => g.title === 'Server')?.order, 8);
  assert.equal(settings['clippings.actions.insertFormat']?.default, '${tag} ');
  assert.equal(settings['clippings.actions.issueTitleFormat']?.default, '${tag}: ${after}');
  assert.equal(settings['clippings.actions.issueContextLines']?.default, 3);
  assert.equal(settings['clippings.actions.issueDestination']?.default, 'document');
  assert.equal(settings['clippings.actions.issueTemplates']?.default, 'ask');
});
```

(Add `order: number` to the `Manifest` configuration type.) `protocol.test.ts`: add `actions: {}` to the `groups` literal passed to `buildConfiguration` (line 50); it is a `Record<Group, unknown>`, so typecheck fails without it once `GROUPS` grows. `importer.test.ts`: the key test becomes `61 carried and 9 new` with `NEW_KEYS.length === 9` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"). `configuration.test.ts`: add `actions` to every `groups` literal and assert `buildConfiguration` passes `actions: { insertFormat: 'x', issueDestination: 'clipboard' }` through unchanged; add tests that `issueDestination` and `issueTemplates` return their defaults for a missing or invalid value and the set value otherwise.

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib settings::` and `pnpm -C extension typecheck`
Expected: FAIL (no `actions` field; `Record<Group, unknown>` literals incomplete once `GROUPS` changes).

- [ ] **Step 3: Implement**

Rust as in Interfaces; `changes_from` is not touched. In `package.json` add a configuration object `{ "title": "Actions", "order": 7, "properties": { ... } }` before Server and set Server's `order` to `8`. (On landing, the Languages group already holds order 7: Actions takes 8 and Server 9; see "Epic coordination".) The five properties, all `"scope": "window"`, with the types, defaults, enum values (`document`, `clipboard`, `document and clipboard`; `ask`, `never`) and `minimum: 0`, `maximum: 20` from spec §2.2; use the "Meaning" column as each `markdownDescription`. In `keys.ts` append `'actions.insertFormat'`, `'actions.issueTitleFormat'`, `'actions.issueContextLines'`, `'actions.issueDestination'`, `'actions.issueTemplates'` to `NEW_KEYS`. `buildConfiguration` adds `actions: group<Actions>(src.groups.actions)`. Update the `Settings` doc comment in `protocol.ts` to list the two client-only `actions` keys.

- [ ] **Step 4: Run both gates**

Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src/settings.rs extension/package.json extension/src
git commit -m "feat(settings): the clippings.actions group"
```

---

### Task 3: Compose an inserted comment

**Files:**
- Modify: `crates/clippings-core/src/comments.rs`, `crates/clippings-core/src/lib.rs`
- Create: `crates/clippings-core/src/actions.rs`

**Interfaces:**
- Consumes: `pattern::build(&CoreConfig) -> Result<ScanPattern, CoreError>`, `scanner::scan_text(&ScanPattern, &[u8], &str) -> Vec<Todo>`, `labels::format(&str, &LabelFields) -> String`, `position::utf16_len(&[u8]) -> usize`.
- Produces: `comments::syntax_for_language(id: &str) -> &'static CommentSyntax`; `CommentSyntax::is_none(&self) -> bool` (no line leaders and no block pairs); `actions::compose(pattern: &ScanPattern, syntax: &CommentSyntax, format: &str, tag: &str) -> protocol::ComposeTodoResult`.

- [ ] **Step 1: Write the failing tests**

`comments.rs`:

```rust
#[test]
fn syntax_by_language_id() {
    assert_eq!(syntax_for_language("typescriptreact").line, &["//"]);
    assert_eq!(syntax_for_language("python").line, &["#"]);
    assert_eq!(syntax_for_language("shellscript").line, &["#"]);
    assert_eq!(syntax_for_language("html").block, &[("<!--", "-->")]);
    assert_eq!(syntax_for_language("sql").line, &["--"]);
    assert!(syntax_for_language("plaintext").is_none());
}
```

`actions.rs`, with `fn default() -> ScanPattern { pattern::build(&CoreConfig::default()).unwrap() }` and `fn c(p, path, format) -> (String, u32, bool)` calling `compose(p, syntax_for(path), format, "TODO")`:

```rust
#[test]
fn composes_per_syntax_family() {
    let p = default();
    assert_eq!(c(&p, "a.ts", "${tag} "), ("// TODO ".into(), 8, true));
    assert_eq!(c(&p, "a.py", "${tag} "), ("# TODO ".into(), 7, true));
    assert_eq!(c(&p, "a.html", "${tag} "), ("<!-- TODO  -->".into(), 10, true));
    assert_eq!(c(&p, "notes.txt", "${tag} "), ("TODO ".into(), 5, true));
    assert_eq!(c(&p, "a.ts", "${tag}(me): "), ("// TODO(me): ".into(), 13, true));
}

#[test]
fn reports_a_comment_the_regex_will_not_find() {
    // The default regex has no `--` leader.
    assert_eq!(c(&default(), "q.sql", "${tag} "), ("-- TODO ".into(), 8, false));
    assert_eq!(c(&default(), "a.ts", "${tag:lowercase} "), ("// todo ".into(), 8, false));
}

#[test]
fn picks_the_first_leader_the_regex_accepts() {
    let p = pattern::build(&CoreConfig { regex: r"/\*\s*($TAGS)".into(), ..Default::default() }).unwrap();
    assert_eq!(c(&p, "a.c", "${tag} "), ("/* TODO  */".into(), 8, true));
}
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib -- comments:: actions::`
Expected: FAIL to compile (`syntax_for_language`, `compose` missing).

- [ ] **Step 3: Implement `syntax_for_language`**

> On landing this step is dropped: `SyntaxTable::for_language` already exists. See "Epic coordination", Comment syntax, point 1. The list below is then the set of ids that must resolve through it.

Map VS Code language ids onto the existing constants: C-like for `c`, `cpp`, `csharp`, `java`, `javascript`, `javascriptreact`, `typescript`, `typescriptreact`, `jsonc`, `go`, `rust`, `swift`, `kotlin`, `scala`, `dart`, `php`, `css`, `scss`, `less`, `groovy`, `proto3`, `zig`, `solidity`; `PYTHON` for `python`; `HASH` for `shellscript`, `ruby`, `perl`, `r`, `yaml`, `toml`, `ini`, `properties`, `dockerfile`, `makefile`, `cmake`, `nix`, `powershell`, `terraform`, `elixir`, `julia`; `HTML` for `html`, `xml`, `markdown`, `vue`, `svelte`; `DASH` for `sql`, `ada`, `elm`; `LUA` for `lua`; `HASKELL` for `haskell`; `SEMI` for `lisp`, `clojure`, `scheme`; `PERCENT` for `latex`, `tex`, `erlang`, `matlab`; `QUOTE` for `viml`; anything else `NONE`.

- [ ] **Step 4: Implement `compose`**

The format output is `labels::format(format, &LabelFields { tag, ..Default::default() })`. Candidates are the syntax's line leaders in order, then its block pairs. A candidate's text is `<leader> <output>`, plus ` <closer>` for a block pair; `cursor` is the UTF-16 length of `<leader> <output>`. A candidate is recognised when `scan_text` over its text with `x` inserted at the cursor (path `""`) returns a todo whose `tag` equals `tag`, or any todo when `pattern.tag_re` is `None`. Return the first recognised candidate; if none, the first candidate with `recognised: false`. With `syntax.is_none()` the text is the output alone, checked the same way.

- [ ] **Step 5: Run and commit**

Run: `cargo test -p clippings-core --lib -- comments:: actions::` then the Rust gate. Expected: PASS.

```bash
git add crates/clippings-core/src/comments.rs crates/clippings-core/src/actions.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): compose a todo comment the scan pattern accepts"
```

---

### Task 4: The three spans of a todo

**Files:**
- Modify: `crates/clippings-core/src/actions.rs`

**Interfaces:**
- Consumes: `model::Todo` (`start`, `end`, `tag_start`, `tag_end`), `position::LineIndex` (`offset`, `position`, `line_range`, `line_of`), `protocol::Span`.
- Produces: `pub struct Spans { pub comment: Span, pub edit: Span, pub remove: Span, pub tag_length: u32 }` and `pub fn spans(text: &str, todo: &Todo, syntax: &CommentSyntax) -> Spans`. Every `Span.text` is the exact slice of `text` its range covers.

- [ ] **Step 1: Write the failing tests**

Helper: `fn s(p: &ScanPattern, text: &str, path: &str, n: usize) -> Spans` scans with `scan_text` and calls `spans` on todo `n` with `syntax_for(path)`. Helper `fn at(span: &Span) -> ((u32, u32), (u32, u32), &str)` returns start, end and text. One test per row, named as shown; every row asserts all the listed values with `assert_eq!`. Default pattern unless noted.

| Test | Text, path | comment | edit | remove | tag_length |
|---|---|---|---|---|---|
| `trailing_comment` | `"let x = 1; // TODO fix the thing  \n"`, `a.ts` | (0,11)-(0,32) `// TODO fix the thing` | (0,14)-(0,32) `TODO fix the thing` | (0,10)-(0,34) `" // TODO fix the thing  "` | 4 |
| `comment_on_its_own_line` | `"  // TODO a\nnext\n"`, `a.ts` | (0,2)-(0,11) | (0,5)-(0,11) `TODO a` | (0,0)-(1,0) `"  // TODO a\n"` | 4 |
| `last_line_without_a_terminator` | `"x\n// TODO last"`, `a.ts` | (1,0)-(1,12) | (1,3)-(1,12) | (1,0)-(1,12) | 4 |
| `first_line_of_a_file` | `"# TODO a\nx = 1\n"`, `a.py` | (0,0)-(0,8) | (0,2)-(0,8) | (0,0)-(1,0) | 4 |
| `crlf` | `"// TODO a\r\nnext\r\n"`, `a.ts` | (0,0)-(0,9) `// TODO a` | (0,3)-(0,9) | (0,0)-(1,0) `"// TODO a\r\n"` | 4 |
| `block_comment_with_code_after` | `"/* TODO a */ call();\n"`, `a.c` | (0,0)-(0,12) `/* TODO a */` | (0,3)-(0,9) `TODO a` | (0,0)-(0,13) `"/* TODO a */ "` | 4 |
| `block_comment_between_code` | `"a(); /* TODO x */ b();\n"`, `a.c` | (0,5)-(0,17) | (0,8)-(0,14) | (0,4)-(0,17) `" /* TODO x */"` | 4 |
| `html_comment` | `"<!-- TODO y -->\n"`, `a.md` | (0,0)-(0,15) | (0,5)-(0,11) `TODO y` | (0,0)-(1,0) | 4 |
| `unterminated_block_opener` | `"/* TODO a\n   more\n*/\n"`, `a.c` | (0,0)-(0,9) `/* TODO a` | (0,3)-(0,9) | (0,2)-(0,9) `" TODO a"` | 4 |
| `leader_outside_the_match` | `"x(); // TODO a\n"`, `a.ts`, regex `($TAGS)` | (0,5)-(0,14) `// TODO a` | (0,8)-(0,14) | (0,4)-(0,14) | 4 |
| `multi_line_match` | `"// TODO first\n//   second\nrest\n"`, `a.ts`, regex `(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*` | (0,0)-(1,11) `"// TODO first\n//   second"` | (0,3)-(0,13) `TODO first` | (0,0)-(2,0) | 4 |
| `utf16_columns_after_non_ascii` | `"const é = '𝄞'; // TODO a\n"`, `a.ts` | (0,16)-(0,25) | (0,19)-(0,25) | (0,15)-(0,25) | 4 |
| `no_tag_range` | `"// note\n"`, `a.ts`, regex `//\s*note` with a `Todo` whose `tag_start` and `tag_end` are set to `None` by the test | (0,0)-(0,7) | (0,0)-(0,7) `// note` | (0,0)-(1,0) | 0 |

Review Focus tests:

```rust
#[test]
fn two_todos_in_one_line_comment() {
    let text = "f(); // HACK: two // XXX on one line\n";
    let first = s(&default(), text, "a.rs", 0);
    assert_eq!(first.comment.text, "// HACK: two // XXX on one line");
    assert_eq!(first.edit.text, "HACK: two // XXX on one line");
    let second = s(&default(), text, "a.rs", 1);
    assert_eq!(second.comment.text, "// XXX on one line");
    assert_eq!(second.remove.text, " // XXX on one line");
    assert_eq!(second.remove.range.start, Position { line: 0, character: 17 });
}

#[test]
fn tabs_count_as_whitespace() {
    let own = s(&default(), "\t\t// TODO a\nx\n", "a.ts", 0);
    assert_eq!(own.remove.text, "\t\t// TODO a\n");
    let trailing = s(&default(), "x();\t\t// TODO a\n", "a.ts", 0);
    assert_eq!(trailing.remove.text, "\t\t// TODO a");
}
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib actions::`
Expected: FAIL to compile (`spans` missing).

- [ ] **Step 3: Implement `spans`**

Work in byte offsets through `LineIndex` and convert at the end. The rules, in order:

1. `last` is the line holding the match's last byte. `m` is the match start.
2. **Comment start:** if the text at `m` starts with one of the syntax's line leaders or block openers, `m`. Otherwise skip whitespace left of `m` on its line; if what remains ends with a leader or opener, its start; otherwise `m`.
3. **Comment end:** if the comment starts with a block opener and its closer occurs after the tag on line `last`, the end of that closer (ruling 6). Otherwise the end of line `last` without trailing whitespace.
4. **Edit start:** the tag start, else `m`; then skip blanks forward. **Edit end:** on the match's first line, the comment end if it is on that line, else that line's end without trailing whitespace; when the comment ends in a closer on that line, back over the closer and the whitespace before it.
5. **Remove:** (a) the comment starts with a block opener and no closer was found on `last`: the edit span plus the whitespace run before it. (b) only whitespace surrounds the comment on its first and last lines: from the first line's start to the start of the line after `last` (or the end of the text). (c) something precedes the comment: from the start of the whitespace run before it to the comment end, extended over trailing whitespace when nothing else follows (ruling 7). (d) nothing precedes and code follows: from the comment start to the end of the whitespace run after it.
6. `tag_length` is the UTF-16 length of the tag range, `0` when `tag_start` or `tag_end` is `None`.

- [ ] **Step 4: Run and commit**

Run: `cargo test -p clippings-core --lib actions::` then the Rust gate. Expected: PASS.

```bash
git add crates/clippings-core/src/actions.rs
git commit -m "feat(core): comment, edit and remove spans of a todo"
```

---

### Task 5: Deferred responses and `Fs::read_dir`

**Files:**
- Modify: `crates/clippings-core/src/fs.rs`, `crates/clippings-core/src/server/mod.rs`, `crates/clippings-core/src/server/main_loop.rs`, `crates/clippings-core/src/server/tests.rs`

**Interfaces:**
- Produces: `Fs::read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>` (full paths of the directory's entries, unsorted), implemented by `NativeFs` and the test `RecordingFs`.
- Produces: `Server::handle_request(&mut self, r: Request) -> Option<Response>`; `None` means a worker thread sends the response.
- Produces: `pub(crate) fn spawn_reply(out: Sender<Message>, id: RequestId, job: impl FnOnce() -> serde_json::Value + Send + 'static) -> std::thread::JoinHandle<()>`: runs `job` on a new thread and sends `Response::new_ok(id, value)`, or `Response::new_err(id, ErrorCode::InternalError as i32, "request panicked")` when `job` panics. A failed send (the connection is gone) is ignored.
- Produces: `Server.closing: Arc<AtomicBool>` (`pub(crate)`), `false` from `Server::new`. `main_loop::run` sets it to `true` when its loop ends, on the error return as well (ruling 20). Task 10's worker reads it.

- [ ] **Step 1: Write the failing tests** (`server/tests.rs`)

```rust
#[test]
fn a_deferred_reply_arrives_on_the_server_sender() {
    let (tx, rx) = unbounded();
    spawn_reply(tx, RequestId::from(7), || json!({ "ok": true })).join().unwrap();
    let Message::Response(r) = rx.try_recv().unwrap() else { panic!("a response") };
    assert_eq!(r.id, RequestId::from(7));
    assert_eq!(r.response_result.unwrap(), json!({ "ok": true }));
}

#[test]
fn a_panicking_worker_answers_with_request_panicked() {
    let (tx, rx) = unbounded();
    spawn_reply(tx, RequestId::from(8), || panic!("boom")).join().unwrap();
    let Message::Response(r) = rx.try_recv().unwrap() else { panic!("a response") };
    assert_eq!(r.response_result.unwrap_err().message, "request panicked");
}

#[test]
fn a_deferred_reply_after_the_connection_closed_is_dropped() {
    let (tx, rx) = unbounded();
    drop(rx);
    spawn_reply(tx, RequestId::from(9), || json!(null)).join().unwrap();
}

#[test]
fn a_new_server_is_not_closing() {
    let (_t, root) = workspace();
    let (s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    assert!(!s.closing.load(Ordering::Relaxed));
}
```

In `fs.rs`, add a test `read_dir_lists_full_paths` that writes two files into a `tempfile::tempdir()` and asserts the sorted result of `NativeFs.read_dir` equals the two joined paths.

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib -- server::tests::a_ fs::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement**

Add `read_dir` to the trait and both implementations. Change `handle_request` to return `Option<Response>`, wrapping the existing arms in `Some`. In `main_loop.rs`, send the response only when it is `Some`; a panic in the handler still produces the existing `request panicked` response. Update the two existing callers in `server/tests.rs` (`found` and the responsiveness test) with `.unwrap()`.

Add the `closing` field. In `main_loop::run`, clone it before the loop (`let closing = server.closing.clone();`) and set it on every way out: run the loop inside a closure or block that yields the `Result`, then `closing.store(true, Ordering::Relaxed)` and return the result. This matters because a worker holds a clone of the connection's sender: `run_stdio` ends with `io.join()`, and lsp-server's writer thread finishes only when every sender is dropped. Without the flag an export still waiting on git at shutdown would keep the process alive for up to four 5 second limits; Task 7 makes `repo_info` give up as soon as the flag is set, and Task 10 has the test for a request in flight at exit.

- [ ] **Step 4: Run and commit**

Run: the Rust gate. Expected: PASS.

```bash
git add crates/clippings-core/src/fs.rs crates/clippings-core/src/server
git commit -m "refactor(server): requests may answer later from a worker thread"
```

---

### Task 6: `clippings/composeTodo` and `clippings/todo`

**Files:**
- Create: `crates/clippings-core/src/server/actions.rs` (an `impl Server` block; declare `mod actions;` in `server/mod.rs`)
- Modify: `crates/clippings-core/src/server/mod.rs` (dispatch)
- Test: `crates/clippings-core/tests/server.rs`, `crates/clippings-core/src/server/tests.rs`, `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Consumes: `actions::compose`, `actions::spans`, `comments::{syntax_for, syntax_for_language}`, `uri::{scheme, uri_path, uri_to_path}`, `scanner::{decode, scan_text, HEAP_LIMIT}`, `Fs::{len, read}`, `Server` fields `view`, `docs`, `fs`, `pattern`, `settings`.
- Produces (`pub(super)`, so `server/mod.rs` and `server/tests.rs` can reach them):
  - `struct Located { uri: String, path: Option<PathBuf>, text: String, todo: Todo }`
  - `fn locate(&self, target: &p::TodoRef) -> Option<Located>`
  - `fn compose_todo(&self, q: p::ComposeTodoParams) -> p::ComposeTodoResult`
  - `fn todo_details(&self, target: &p::TodoRef) -> Option<p::TodoDetails>`

- [ ] **Step 1: Write the failing tests** (`tests/server.rs`)

Add a helper `fn node_id(c: &mut Client, labels: &[&str]) -> String` that walks `clippings/children` from the top, matching each label, and returns the last node's `id`. Use the existing `workspace()` (`src/a.ts` is `// TODO alpha\n`). `let a = file_uri(&root.join("src/a.ts"));`

```rust
#[test]
fn compose_todo_uses_the_path_then_the_language_id() {
    // after settled_top()
    let r = c.request("clippings/composeTodo", json!({ "uri": a, "languageId": "plaintext", "tag": "FIXME" }));
    assert_eq!(r, json!({ "text": "// FIXME ", "cursor": 9, "recognised": true }));
    let r = c.request("clippings/composeTodo", json!({ "uri": "untitled:Untitled-1", "languageId": "python", "tag": "TODO" }));
    assert_eq!(r["text"], "# TODO ");
}

#[test]
fn todo_by_node_id_and_by_cursor_from_a_closed_file() {
    let id = node_id(&mut c, &[/* root label */, "src", "a.ts", "TODO alpha"]);
    let by_id = c.request("clippings/todo", json!({ "target": { "id": id } }));
    assert_eq!(by_id["todo"], json!({
        "uri": a, "tag": "TODO", "subTag": null, "after": "alpha",
        "comment": { "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 13 } }, "text": "// TODO alpha" },
        "edit": { "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 13 } }, "text": "TODO alpha" },
        "remove": { "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 1, "character": 0 } }, "text": "// TODO alpha\n" },
        "tagLength": 4
    }));
    let by_cursor = c.request("clippings/todo", json!({ "target": { "uri": a, "position": { "line": 0, "character": 6 } } }));
    assert_eq!(by_cursor, by_id);
    let folder = node_id(&mut c, &[/* root label */, "src"]);
    assert_eq!(c.request("clippings/todo", json!({ "target": { "id": folder } }))["todo"], Value::Null);
}

#[test]
fn todo_reads_the_open_buffer_and_is_null_once_the_comment_moved() {
    // take the node id first, then didOpen `a` with text "x\n// TODO moved\n" (disk unchanged)
    assert_eq!(c.request("clippings/todo", json!({ "target": { "id": id } }))["todo"], Value::Null);
    assert_eq!(c.request("clippings/todo", json!({ "target": { "uri": a, "position": { "line": 0, "character": 0 } } }))["todo"], Value::Null);
    let moved = c.request("clippings/todo", json!({ "target": { "uri": a, "position": { "line": 1, "character": 4 } } }));
    assert_eq!(moved["todo"]["after"], "moved");
}

#[test]
fn todo_uses_the_open_buffer_in_workspace_only_mode() {
    // settings: tree.scanMode "workspace only"; didOpen `a` with "// FIXME buffer\n"
    let r = c.request("clippings/todo", json!({ "target": { "uri": a, "position": { "line": 0, "character": 0 } } }));
    assert_eq!(r["todo"]["tag"], "FIXME");
}

#[test]
fn a_cursor_picks_between_two_todos_on_a_line() {
    // `workspace()` already writes b.ts, so use a new file, written before `Client::start`:
    // src/two.ts = "let x;\n// HACK: two // XXX on one line\n"
    // line 1, character 5 -> tag HACK; line 1, character 20 -> tag XXX; line 0, character 0 -> null
}

#[test]
fn a_notebook_cell_todo_comes_from_the_open_cell_and_never_from_the_ipynb_file() {
    // Before `Client::start`, write nb.ipynb as one line of JSON that the default regex matches:
    //   {"cells":[{"source":["# TODO in json"]}]}
    // `notebook` as in two_notebook_cells_with_todos_at_the_same_position_both_show.
    // didOpen `{notebook}#c1`, languageId python, text "# TODO in c1\n".
    let open = c.request("clippings/todo", json!({ "target": { "uri": format!("{notebook}#c1"), "position": { "line": 0, "character": 3 } } }));
    assert_eq!(open["todo"]["uri"], format!("{notebook}#c1"));
    assert_eq!(open["todo"]["after"], "in c1");
    assert_eq!(open["todo"]["comment"]["text"], "# TODO in c1");
    assert_eq!(open["todo"]["remove"]["text"], "# TODO in c1\n");
    // `{notebook}#c2` was never opened: no fallback to the file on disk (ruling 16).
    let closed = c.request("clippings/todo", json!({ "target": { "uri": format!("{notebook}#c2"), "position": { "line": 0, "character": 0 } } }));
    assert_eq!(closed["todo"], Value::Null);
}
```

In `server/tests.rs`, give `RecordingFs` a field `huge: Mutex<Option<PathBuf>>`; its `len` returns `HEAP_LIMIT as u64 + 1` for that path and `NativeFs.len(path)` otherwise. Add:

```rust
#[test]
fn a_closed_file_above_the_heap_limit_is_not_read_for_an_action() {
    let (_t, root) = workspace();
    let fs = Arc::new(RecordingFs::default());
    let (mut s, _rx) = server(&root, json!({}), fs.clone());
    let a = root.join("src/a.ts");
    let target = json!({ "target": { "uri": file_uri(&a), "position": { "line": 0, "character": 0 } } });
    let ask = |s: &mut Server| {
        s.handle_request(Request::new(RequestId::from(1), method::TODO.to_string(), target.clone()))
            .unwrap()
            .response_result
            .unwrap()
    };
    assert_eq!(ask(&mut s)["todo"]["after"], "alpha");
    fs.reads.lock().unwrap().clear();
    *fs.huge.lock().unwrap() = Some(a.clone());
    assert_eq!(ask(&mut s)["todo"], Value::Null);
    assert!(fs.reads.lock().unwrap().is_empty(), "the file was not read");
}
```

In `protocol.test.ts` add field lists `composeFields`, `spanFields` and `todoFields` (`satisfies Record<keyof ComposeTodoResult, 1>` and so on) and a test that sends `Method.composeTodo` and `Method.todo` (cursor at line 0, character 0 of `a.ts`) and compares `keys(...)` with them, including `keys(todo.comment)`.

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --test server -- todo compose` and `cargo test -p clippings-core --lib -- server::tests::a_closed_file`
Expected: FAIL with `unknown method clippings/todo`.

- [ ] **Step 3: Implement**

- (On landing, read these three bullets together with "Epic coordination", Comment syntax, points 4 to 6, which replace `syntax_for`, `syntax_for_language` and the bare `scan_text` call.)
- `compose_todo`: syntax is `syntax_for(&uri_path(uri))`; when that `is_none()`, `syntax_for_language(&language_id)`. Format is `self.settings.actions.insert_format`.
- `locate`: for `TodoRef::Node`, look the id up in `self.view.arena.by_id`; the node must be `Kind::Todo`, and its `TodoData` gives the URI and start. For `TodoRef::Cursor`, the URI and position as given. The text is the open document's (`self.docs.get(uri)`, whatever the scan mode or its `admitted` flag). Without an open document the file is read from disk only when both of these hold, and otherwise there is no text: `uri::scheme(uri)` is `file` (ruling 16: `uri_to_path` also maps a `vscode-notebook-cell:` URI to the notebook's `.ipynb` path, and that JSON must never be scanned as the cell; the server lacks a cell whenever `vscode-notebook-cell` is not in `general.schemes` or the cell has closed), and `self.fs.len(path)` is at most `HEAP_LIMIT` (ruling 17: `locate` runs on the main loop, and the scanner streams larger files, so they can have todo nodes). Then the text is `decode(self.fs.read(path))`. No text gives `None`. `Located.path` is still `uri_to_path(uri)` for a cell, the notebook's path, used only for display. Scan with `scan_text(&self.pattern, text, path-or-uri)`. A node target picks the todo whose `start` equals the node's start exactly. A cursor target picks, among todos starting on the cursor's line, the last one whose `start.character <= position.character`; if there is none, the first todo starting on that line. The index is never consulted.
- `todo_details`: `locate`, then `spans` with the syntax chosen as in `compose_todo` (no language id: path only).
- Dispatch both methods in `handle_request`, answering inline (`Some`).

- [ ] **Step 4: Run and commit**

Run: the Rust gate, then the extension gate. Expected: PASS.

```bash
git add crates/clippings-core/src/server crates/clippings-core/tests/server.rs extension/src/test/unit/protocol.test.ts
git commit -m "feat(server): composeTodo and todo requests"
```

---

### Task 7: `repo_info` with a time limit

**Files:**
- Modify: `crates/clippings-core/src/server/git.rs`

**Interfaces:**
- Produces:
  - `pub const GIT_TIMEOUT: Duration = Duration::from_secs(5);`
  - `pub struct RepoInfo { pub toplevel: PathBuf, pub prefix: String, pub head: String, pub remote: Option<String>, pub blob: Option<Vec<u8>> }`. `prefix` is the directory's path inside the repository with a trailing `/`, or empty at the top.
  - `pub fn repo_info(dir: &Path, file: &Path, cancel: &AtomicBool) -> Option<RepoInfo>`: `None` when `dir` is not in a work tree, has no `HEAD` commit, git is missing or too slow, or `cancel` is set.
  - `fn run(program: &str, args: &[&str], dir: &Path, timeout: Duration, cancel: &AtomicBool) -> Option<Vec<u8>>`: stdout of a successful run, `None` on a spawn error, a non-zero exit, a timeout, or `cancel` being set before or during the run (the child is killed in the last two cases).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn repo_info_of_a_plain_dir_a_fresh_repo_and_a_commit() {
    let t = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(t.path()).unwrap();
    let sub = root.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("a.txt"), "hello\n").unwrap();
    let go = AtomicBool::new(false);
    assert!(repo_info(&sub, &sub.join("a.txt"), &go).is_none());
    // git init -q: still None, there is no HEAD commit.
    // git add . && commit (with -c user.name=t -c user.email=t@t, as `head`'s test does)
    let info = repo_info(&sub, &sub.join("a.txt"), &go).unwrap();
    assert_eq!(info.head.len(), 40);
    assert_eq!(info.prefix, "sub/");
    assert_eq!(dunce::canonicalize(&info.toplevel).unwrap(), root);
    assert_eq!(info.blob.as_deref(), Some(&b"hello\n"[..]));
    assert_eq!(info.remote, None);
    // git remote add upstream https://example.com/o/r.git
    assert_eq!(repo_info(&sub, &sub.join("a.txt"), &go).unwrap().remote.as_deref(), Some("https://example.com/o/r.git"));
    // git remote add origin git@github.com:owner/repo.git
    assert_eq!(repo_info(&sub, &sub.join("a.txt"), &go).unwrap().remote.as_deref(), Some("git@github.com:owner/repo.git"));
    std::fs::write(sub.join("new.txt"), "x").unwrap();
    assert_eq!(repo_info(&sub, &sub.join("new.txt"), &go).unwrap().blob, None);
    // Once the server is closing, no git command runs at all.
    assert!(repo_info(&sub, &sub.join("a.txt"), &AtomicBool::new(true)).is_none());
}

#[cfg(unix)]
#[test]
fn a_command_past_its_time_limit_is_killed() {
    let started = std::time::Instant::now();
    assert_eq!(run("sleep", &["5"], Path::new("."), Duration::from_millis(100), &AtomicBool::new(false)), None);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[cfg(unix)]
#[test]
fn a_running_command_is_killed_when_the_server_closes() {
    let cancel = Arc::new(AtomicBool::new(false));
    let setter = cancel.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        setter.store(true, Ordering::Relaxed);
    });
    let started = std::time::Instant::now();
    assert_eq!(run("sleep", &["5"], Path::new("."), Duration::from_secs(5), &cancel), None);
    assert!(started.elapsed() < Duration::from_secs(2));
    t.join().unwrap();
}
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib server::git::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement**

`run` returns `None` without spawning when `cancel` is set. Otherwise it spawns with stdin and stderr null and stdout piped, reads stdout on a helper thread (a HEAD blob can exceed the pipe buffer), and polls `try_wait` every 10 ms until the child exits, the deadline passes or `cancel` is set; in the last two cases it kills the child, waits for it and returns `None` (ruling 20). `repo_info` runs, each through `run("git", ..., dir, GIT_TIMEOUT, cancel)`:

1. `rev-parse --show-toplevel --show-prefix HEAD`: three lines.
2. `remote get-url origin`; on failure, `remote` and then `remote get-url <first line>`.
3. `cat-file blob HEAD:./<file name>`.

Steps 2 and 3 failing give `None` fields, not a `None` result.

- [ ] **Step 4: Run and commit**

Run: the Rust gate. Expected: PASS.

```bash
git add crates/clippings-core/src/server/git.rs
git commit -m "feat(server): repository facts for a permalink, each git call time-limited"
```

---

### Task 8: Issue title, excerpt, todo block and permalink

**Files:**
- Create: `crates/clippings-core/src/issue.rs`
- Modify: `crates/clippings-core/src/lib.rs`, `crates/clippings-core/src/uri.rs` (`encode_segment` becomes `pub(crate)`)

**Interfaces:**
- Produces (all in `issue.rs`):
  - `pub fn repo_root(fs: &dyn Fs, dir: &Path) -> Option<PathBuf>`: nearest of `dir` and its ancestors where `.git` exists.
  - `pub fn display_path(path: Option<&Path>, root: Option<&Path>, uri: &str) -> String`: `path` relative to `root` with `/` separators; with no `path`, or a `path` outside `root`, `uri::uri_basename(uri)`.
  - `pub fn title(format: &str, f: &LabelFields, prefix: Option<&str>) -> String`
  - `pub fn excerpt(text: &str, first: u32, last: u32, context: u32) -> String`: lines `first - context` to `last + context`, clamped, joined with `\n`, no `\r`, each cut at `scanner::WINDOW_CAP` bytes on a character boundary.
  - `pub fn web_url(remote: &str) -> Option<String>`
  - `pub fn anchor(head: &str, line_text: &str, first: u32, last: u32) -> Option<String>`
  - `pub fn permalink(base: &str, sha: &str, repo_path: &str, anchor: Option<&str>) -> String`
  - `pub fn fence_info(path: &str) -> String`: `path`'s lowercased extension, empty without one.
  - `pub fn todo_block(tag: &str, path: &str, line: u32, link: Option<&str>, info: &str, excerpt: &str) -> String` (`line` is 0-based; `info` is the fence info string, chosen by the caller: Task 10 passes `fence_info` of the path for a `file:` document and `""` for any other, ruling 16).

- [ ] **Step 1: Write the failing tests**

````rust
fn f<'a>(tag: &'a str, after: &'a str) -> LabelFields<'a> {
    LabelFields { line: 41, column: 1, tag, after, file_path: "/r/src/index.rs", ..Default::default() }
}

#[test]
fn titles() {
    let d = "${tag}: ${after}";
    assert_eq!(title(d, &f("TODO", "fix the thing"), None), "TODO: fix the thing");
    assert_eq!(title(d, &f("TODO", "a \t b"), None), "TODO: a b");
    assert_eq!(title(d, &f("TODO", ""), None), "TODO in index.rs:42");
    assert_eq!(title(d, &f("", "fix it"), None), "fix it");
    assert_eq!(title(d, &f("", ""), None), "index.rs:42");
    assert_eq!(title(d, &f("TODO", "x"), Some("[Bug]: ")), "[Bug]: TODO: x");
    assert_eq!(title(d, &f("TODO", &"é".repeat(300)), Some("[Bug]: ")).chars().count(), 256);
}

#[test]
fn excerpts() {
    assert_eq!(excerpt("a\nb\nc\nd\ne\n", 2, 2, 1), "b\nc\nd");
    assert_eq!(excerpt("a\r\nb\r\n", 0, 0, 3), "a\nb");
    assert_eq!(excerpt("a\nb\nc\nd", 1, 2, 0), "b\nc");
    assert_eq!(excerpt(&"x".repeat(1500), 0, 0, 0).len(), 1000);
}

#[test]
fn todo_blocks() {
    assert_eq!(
        todo_block("TODO", "crates/core/src/index.rs", 41, Some("https://h/o/r/blob/abc/crates/core/src/index.rs#L42"), "rs", "fn a() {}\n// TODO x"),
        "**TODO** at `crates/core/src/index.rs:42`\n\nhttps://h/o/r/blob/abc/crates/core/src/index.rs#L42\n\n```rs\nfn a() {}\n// TODO x\n```"
    );
    assert_eq!(todo_block("", "Makefile", 0, None, "", "# x"), "**TODO** at `Makefile:1`\n\n```\n# x\n```");
    // A notebook cell: the heading keeps the notebook's path, the fence has no info string.
    assert_eq!(todo_block("TODO", "nb.ipynb", 0, None, "", "# TODO x"), "**TODO** at `nb.ipynb:1`\n\n```\n# TODO x\n```");
    assert!(todo_block("TODO", "a.md", 0, None, "md", "```js\n// TODO\n```").contains("\n````md\n"));
    assert!(todo_block("TODO", "a.md", 0, None, "md", "````").contains("\n`````md\n"));
}

#[test]
fn fence_info_strings() {
    assert_eq!(fence_info("crates/core/src/index.rs"), "rs");
    assert_eq!(fence_info("a.MD"), "md");
    assert_eq!(fence_info("Makefile"), "");
    assert_eq!(fence_info("dir.d/Makefile"), "");
}

#[test]
fn remote_urls() {
    for remote in [
        "https://github.com/owner/repo.git",
        "https://github.com/owner/repo",
        "https://user:ghp_token@github.com/owner/repo.git",
        "ssh://git@github.com/owner/repo.git",
        "ssh://git@github.com:2222/owner/repo.git",
        "git@github.com:owner/repo.git",
    ] {
        assert_eq!(web_url(remote).as_deref(), Some("https://github.com/owner/repo"), "{remote}");
    }
    assert_eq!(web_url("git@gitlab.example.com:group/sub/repo.git").as_deref(), Some("https://gitlab.example.com/group/sub/repo"));
    for remote in ["/srv/git/repo.git", "file:///srv/repo.git", "https://github.com/owner", "git@github.com:repo.git", ""] {
        assert_eq!(web_url(remote), None, "{remote}");
    }
}

#[test]
fn anchors() {
    let head = "a\n// TODO x\nb\n";
    assert_eq!(anchor(head, "// TODO x", 1, 1).as_deref(), Some("#L2"));
    assert_eq!(anchor(head, "// TODO x", 1, 3).as_deref(), Some("#L2-L4"));
    assert_eq!(anchor(head, "// TODO x", 5, 5).as_deref(), Some("#L2"), "moved: found at exactly one other line");
    assert_eq!(anchor(head, "// TODO x", 5, 7).as_deref(), Some("#L2-L4"));
    assert_eq!(anchor("// TODO x\na\n// TODO x\n", "// TODO x", 1, 1), None, "two candidates");
    assert_eq!(anchor(head, "// TODO gone", 1, 1), None);
    assert_eq!(anchor("a\r\n// TODO x\r\n", "// TODO x", 1, 1).as_deref(), Some("#L2"));
    // `anchor` compares text as given. The caller decodes the blob first (Task 10), so a BOM never reaches it;
    // a raw one would hide a todo on line 1.
    assert_eq!(anchor("\u{feff}// TODO x\n", "// TODO x", 0, 0), None);
    assert_eq!(anchor("// TODO x\n", "// TODO x", 0, 0).as_deref(), Some("#L1"));
}

#[test]
fn permalink_encodes_each_path_segment() {
    assert_eq!(
        permalink("https://github.com/o/r", "abc", "docs/a b/#1 é.md", Some("#L3")),
        "https://github.com/o/r/blob/abc/docs/a%20b/%231%20%C3%A9.md#L3"
    );
    assert_eq!(permalink("https://github.com/o/r", "abc", "a.ts", None), "https://github.com/o/r/blob/abc/a.ts");
}

#[test]
fn display_paths_and_repo_roots() {
    // tempdir with r/.git/ and r/src/a.ts: repo_root(&NativeFs, r/src) == Some(r); repo_root of the tempdir's parent chain without .git is None when none exists above r (assert only the positive case and `repo_root(&NativeFs, Path::new("/"))` being None)
    assert_eq!(display_path(Some(Path::new("/r/src/a.ts")), Some(Path::new("/r")), "file:///r/src/a.ts"), "src/a.ts");
    assert_eq!(display_path(Some(Path::new("/x/a.ts")), Some(Path::new("/r")), "file:///x/a.ts"), "a.ts");
    assert_eq!(display_path(None, None, "untitled:Untitled-1"), "Untitled-1");
}
````

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib issue::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement**

- `title`: `labels::format`, collapse every whitespace run to one space and trim. If `f.after` is empty: `<tag> in <filename>:<line>`, or `<filename>:<line>` when the tag is empty too (`line` is `f.line + 1`). If only the tag is empty, strip a leading `: `. Put `prefix` in front as written, then cut the whole to 256 characters.
- `web_url`: accept exactly `https://[userinfo@]host[:port]/path`, `ssh://[user@]host[:port]/path` and `user@host:path`. Drop userinfo; drop an `ssh://` port; strip one trailing `.git` and trailing `/`; require at least two non-empty path segments. Result `https://<host>/<path>`.
- `anchor`: compare `line_text` with each line of `head` (terminators and `\r` removed). Same text at line `first`: that line. Else exactly one matching line: that line. Else `None`. A multi-line todo keeps its length: `#L<n>-L<n + last - first>`.
- `permalink`: `<base>/blob/<sha>/<segments>` with each segment through `uri::encode_segment`, then the anchor.
- `fence_info`: the text after the last `.` of the path's last `/` segment, lowercased; empty when that segment has no `.`.
- `todo_block`: the layout in spec §2.5 with `info` after the opening fence; the fence is one backtick longer than the longest backtick run in the excerpt, at least three.

- [ ] **Step 4: Run and commit**

Run: the Rust gate. Expected: PASS.

```bash
git add crates/clippings-core/src/issue.rs crates/clippings-core/src/lib.rs crates/clippings-core/src/uri.rs
git commit -m "feat(core): issue title, excerpt, todo block and permalink"
```

---

### Task 9: Issue templates and the issue document

**Files:**
- Modify: `Cargo.toml` (workspace dependency), `crates/clippings-core/Cargo.toml`, `Cargo.lock`, `crates/clippings-core/src/issue.rs`

**Interfaces:**
- Consumes: `Fs::{read_dir, len, read, is_dir}`, `yaml_rust2::{Yaml, YamlLoader}` (`YamlLoader::load_from_str(&str) -> Result<Vec<Yaml>, ScanError>`; `doc["key"]`, `as_str()`, `as_vec()`, `is_badvalue()`).
- Produces:
  - `pub struct Template { pub file: String, pub name: String, pub description: String, pub title: String, pub labels: Vec<String>, pub assignees: Vec<String>, pub kind: TemplateKind }`
  - `pub enum TemplateKind { Markdown { body: String }, Form { elements: Vec<Element> } }`
  - `pub struct Element { pub kind: String, pub label: String, pub value: Option<String>, pub options: Vec<String> }`
  - `pub const TEMPLATE_LIMIT: u64 = 256 * 1024;`
  - `pub fn parse_template(file: &str, source: &str) -> Result<Template, String>` (`file` is the repository-relative path; its extension picks markdown or form)
  - `pub fn templates(fs: &dyn Fs, root: &Path) -> Vec<Template>`
  - `pub fn body(template: Option<&Template>, block: &str) -> String`
  - `pub fn document(title: &str, template: Option<&Template>, body: &str) -> String`

- [ ] **Step 1: Add the dependency**

In the root `Cargo.toml` `[workspace.dependencies]`: `yaml-rust2 = { version = "=0.13.2", default-features = false }`. In `crates/clippings-core/Cargo.toml`: `yaml-rust2.workspace = true`. Run `cargo build -p clippings-core` once without `--locked` so `Cargo.lock` updates. Its `rust-version` is 1.85.0, the workspace's floor.

- [ ] **Step 2: Write the failing tests**

````rust
const BUG: &str = "---\nname: Bug report\nabout: Something broke\ntitle: \"[Bug]: \"\nlabels: bug, triage\nassignees: [octocat]\n---\n\n## What happened\n\n<!-- clippings -->\n\n## Expected\n";
const FEATURE: &str = r#"name: Feature request
description: Suggest an idea
title: "[Feature]: "
labels: ["enhancement"]
body:
  - type: markdown
    attributes:
      value: Thanks!
  - type: input
    attributes:
      label: Area
  - type: textarea
    attributes:
      label: Details
  - type: textarea
    attributes:
      label: Alternatives
      value: None considered.
  - type: dropdown
    attributes:
      label: Priority
      options: [Low, High]
  - type: checkboxes
    attributes:
      label: Checks
      options:
        - label: I searched existing issues
"#;

#[test]
fn markdown_template_front_matter_and_marker() {
    let t = parse_template(".github/ISSUE_TEMPLATE/bug_report.md", BUG).unwrap();
    assert_eq!((t.name.as_str(), t.description.as_str(), t.title.as_str()), ("Bug report", "Something broke", "[Bug]: "));
    assert_eq!(t.labels, ["bug", "triage"]);
    assert_eq!(t.assignees, ["octocat"]);
    assert_eq!(body(Some(&t), "BLOCK"), "## What happened\n\nBLOCK\n\n## Expected\n");
}

#[test]
fn markdown_template_without_the_marker_gets_the_block_first() {
    let t = parse_template("x/plain.md", "---\nname: Plain\n---\nSteps:\n").unwrap();
    assert_eq!(body(Some(&t), "BLOCK"), "BLOCK\n\nSteps:\n");
    assert_eq!(t.title, "");
}

#[test]
fn form_renders_as_a_submitted_form() {
    let t = parse_template(".github/ISSUE_TEMPLATE/feature.yml", FEATURE).unwrap();
    assert_eq!(t.description, "Suggest an idea");
    assert_eq!(
        body(Some(&t), "BLOCK"),
        "### Area\n\n_No response_\n\n### Details\n\nBLOCK\n\n### Alternatives\n\nNone considered.\n\n### Priority\n\n_No response_\n\n### Checks\n\n- [ ] I searched existing issues\n"
    );
}

#[test]
fn a_form_without_a_textarea_gets_the_block_first() {
    let t = parse_template("f.yaml", "name: N\nbody:\n  - type: input\n    attributes:\n      label: Area\n").unwrap();
    assert_eq!(body(Some(&t), "BLOCK"), "BLOCK\n\n### Area\n\n_No response_\n");
}

#[test]
fn malformed_templates_are_errors() {
    for (file, source) in [
        ("a.md", "no front matter"),
        ("a.md", "---\nname: [unclosed\n---\nx"),
        ("a.md", "---\nabout: no name\n---\nx"),
        ("a.yml", "name: N\n"),
        ("a.yml", ": : :"),
    ] {
        assert!(parse_template(file, source).is_err(), "{file}: {source}");
    }
}

#[test]
fn crlf_and_bom_templates_parse() {
    let source = format!("\u{feff}{}", BUG.replace('\n', "\r\n"));
    let t = parse_template("bug.md", &source).unwrap();
    assert_eq!(t.name, "Bug report");
    assert!(!body(Some(&t), "BLOCK").contains('\r'));
    assert!(body(Some(&t), "BLOCK").contains("\n\nBLOCK\n\n"));
}

#[test]
fn documents() {
    let t = parse_template(".github/ISSUE_TEMPLATE/bug_report.md", BUG).unwrap();
    assert_eq!(
        document("[Bug]: TODO: x", Some(&t), "BODY\n"),
        "# [Bug]: TODO: x\n\n<!-- Issue template: Bug report (bug_report.md). Labels: bug, triage. Assignees: octocat. -->\n\nBODY\n"
    );
    let plain = parse_template("x/plain.md", "---\nname: Plain\n---\nSteps:\n").unwrap();
    assert!(document("T", Some(&plain), "B").contains("<!-- Issue template: Plain (plain.md). -->"));
    assert_eq!(document("TODO: x", None, "BODY"), "# TODO: x\n\nBODY\n");
}

#[test]
fn lists_templates_from_the_issue_template_directory() {
    // tempdir root with: .GitHub/issue_template/{b.md (BUG), a.yml (FEATURE), config.yml, notes.txt,
    // broken.yml (": : :"), big.md (TEMPLATE_LIMIT + 1 bytes), sub/c.md (BUG)}
    let found: Vec<String> = templates(&NativeFs, &root).into_iter().map(|t| t.file).collect();
    assert_eq!(found, [".GitHub/issue_template/a.yml", ".GitHub/issue_template/b.md"]);
    assert!(templates(&NativeFs, &root.join("nowhere")).is_empty());
}
````

- [ ] **Step 3: Run and see them fail**

Run: `cargo test -p clippings-core --lib issue::`
Expected: FAIL to compile.

- [ ] **Step 4: Implement**

- `parse_template`: strip a leading BOM and turn `\r\n` into `\n` first. Markdown: the source must start with a `---` line; the YAML runs to the next `---` line; the body is what follows, without leading blank lines. Keys `name`, `about` (description), `title`, `labels`, `assignees`. Form: keys `name`, `description`, `title`, `labels`, `assignees`, and `body`, a list whose items give `type`, `attributes.label`, `attributes.value` and `attributes.options` (strings, or maps with `label`). `labels` and `assignees` accept a YAML list or one comma-separated string. Errors per ruling 13.
- `templates`: find the entry of `root` named `.github` and, inside it, `ISSUE_TEMPLATE`, both compared ASCII case-insensitively through `fs.read_dir`. Take files directly inside with extension `md`, `yml` or `yaml`, except `config.yml`, at most `TEMPLATE_LIMIT` bytes (`fs.len`). `file` is the path relative to `root` with `/` separators, with the directory names as found on disk. Parse failures are skipped with `tracing::warn!`. Sort by file name.
- `body`: no template: the block. Markdown: replace the first line that is exactly `<!-- clippings -->`, else `block + "\n\n" + body`. Form, per spec §2.5: skip `markdown`; each other element is `### <label>\n\n<value>`; the first `textarea` takes the block; other `textarea` and `input` use `value` or `_No response_`; `dropdown` is `_No response_`; `checkboxes` is one `- [ ] <option>` per line; sections are joined by a blank line and the result ends with `\n`; no `textarea` puts the block and a blank line first.
- `document`: `# <title>`, blank line, the comment line when there is a template (`Labels:` and `Assignees:` parts only when non-empty, the file shown by its base name), blank line, the body, and exactly one trailing `\n`.

- [ ] **Step 5: Run and commit**

Run: the Rust gate (`cargo clippy --locked` now passes with the updated lock file). Expected: PASS.

```bash
git add Cargo.toml Cargo.lock crates/clippings-core/Cargo.toml crates/clippings-core/src/issue.rs
git commit -m "feat(core): GitHub issue templates and the issue document"
```

---

### Task 10: `clippings/issueTemplates` and `clippings/issue`

**Files:**
- Modify: `crates/clippings-core/src/server/actions.rs`, `crates/clippings-core/src/server/mod.rs` (dispatch)
- Modify: `crates/clippings-core/tests/support/mod.rs`, `crates/clippings-core/tests/server.rs`
- Test: `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Consumes: `spawn_reply`, `locate`, `issue::*`, `git::repo_info`, `scanner::decode`, `roots::deepest_root(path, &self.roots.tree_roots)`, `uri::scheme`, `Settings.actions`, `Server.closing`.
- Produces (private to `server`): `struct IssueJob { fs: Arc<dyn Fs>, located: Located, tree_root: Option<PathBuf>, actions: Actions, template: Option<String>, permalink: bool, closing: Arc<AtomicBool> }` and `fn build_issue(job: IssueJob) -> p::Issue`, which runs on the worker.

- [ ] **Step 1: Extend the fixture**

In `build_fixture` (`tests/support/mod.rs`) write three files: `.github/ISSUE_TEMPLATE/bug_report.md` and `.github/ISSUE_TEMPLATE/feature.yml` with the `BUG` and `FEATURE` texts from Task 9, and `.github/ISSUE_TEMPLATE/config.yml` with `blank_issues_enabled: false\n`. None contains a tag. Run `INSTA_UPDATE=no cargo test -p clippings-core --test golden`; expected: PASS with both snapshots unchanged (ruling 4).

- [ ] **Step 2: Write the failing tests** (`tests/server.rs`; add `mod support;`)

````rust
fn fixture() -> (tempfile::TempDir, PathBuf) { /* as in tests/golden.rs */ }

#[test]
fn issue_templates_and_issue_over_the_fixture() {
    let (_t, root) = fixture();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    let main = file_uri(&root.join("src/main.ts"));
    let target = json!({ "uri": main, "position": { "line": 0, "character": 25 } });

    let t = c.request("clippings/issueTemplates", json!({ "uri": main }));
    assert_eq!(t["templates"], json!([
        { "file": ".github/ISSUE_TEMPLATE/bug_report.md", "name": "Bug report", "description": "Something broke" },
        { "file": ".github/ISSUE_TEMPLATE/feature.yml", "name": "Feature request", "description": "Suggest an idea" },
    ]));

    let block = "**TODO** at `src/main.ts:1`\n\n```ts\nexport const x = 1; // TODO rename x\n/* FIXME block comment */\n```";
    let plain = c.request("clippings/issue", json!({ "target": target, "template": null, "permalink": false }));
    assert_eq!(plain["issue"], json!({
        "title": "TODO: rename x", "body": block, "document": format!("# TODO: rename x\n\n{block}\n"), "template": null
    }));

    let bug = c.request("clippings/issue", json!({ "target": target, "template": ".github/ISSUE_TEMPLATE/bug_report.md", "permalink": false }));
    assert_eq!(bug["issue"]["title"], "[Bug]: TODO: rename x");
    assert_eq!(bug["issue"]["template"], ".github/ISSUE_TEMPLATE/bug_report.md");
    assert_eq!(bug["issue"]["body"], format!("## What happened\n\n{block}\n\n## Expected\n"));
    assert!(bug["issue"]["document"].as_str().unwrap().starts_with(
        "# [Bug]: TODO: rename x\n\n<!-- Issue template: Bug report (bug_report.md). Labels: bug, triage. Assignees: octocat. -->\n\n"));

    // A template name is matched against the listing, never joined to a path.
    let escape = c.request("clippings/issue", json!({ "target": target, "template": "../../src/main.ts", "permalink": false }));
    assert_eq!(escape["issue"]["template"], Value::Null);
    assert_eq!(escape["issue"]["body"], block);

    let none = c.request("clippings/issue", json!({ "target": { "uri": main, "position": { "line": 5, "character": 0 } }, "template": null, "permalink": false }));
    assert_eq!(none["issue"], Value::Null);
    c.shutdown();
}

#[test]
fn issue_carries_a_permalink_only_when_asked() {
    // workspace(), plus src/bom.ts = "\u{feff}// TODO bom\n" and nb.ipynb = "{}\n", all written before git runs.
    // A helper `fn commit_with_origin(root: &Path)` runs in root: git init -q, add ., commit (with
    // -c user.name=t -c user.email=t@t), `remote add origin git@github.com:owner/repo.git`.
    let asked = c.request("clippings/issue", json!({ "target": cursor_in_src_a_ts, "template": null, "permalink": true }));
    let body = asked["issue"]["body"].as_str().unwrap();
    let link = regex::Regex::new(r"(?m)^https://github\.com/owner/repo/blob/[0-9a-f]{40}/src/a\.ts#L1$").unwrap();
    assert!(link.is_match(body), "{body}");
    let not_asked = c.request("clippings/issue", json!({ "target": cursor_in_src_a_ts, "template": null, "permalink": false }));
    assert!(!not_asked["issue"]["body"].as_str().unwrap().contains("https://"));

    // The HEAD blob is decoded like the working text, so a BOM does not hide line 1 (ruling 19).
    let bom = c.request("clippings/issue", json!({ "target": cursor_in_src_bom_ts, "template": null, "permalink": true }));
    let body = bom["issue"]["body"].as_str().unwrap();
    assert!(body.lines().any(|l| l.starts_with("https://") && l.ends_with("/src/bom.ts#L1")), "{body}");

    // A notebook cell: the notebook is committed and has a remote, and still gets no link (ruling 9).
    // didOpen `{notebook}#c1` (languageId python) with "# TODO in c1\n", `notebook` as in Task 6.
    let cell = c.request("clippings/issue", json!({ "target": cursor_in_cell_c1, "template": null, "permalink": true }));
    assert_eq!(cell["issue"]["body"], "**TODO** at `nb.ipynb:1`\n\n```\n# TODO in c1\n```");
    // A cell the server does not hold exports nothing; the .ipynb JSON is never read as the cell.
    let unopened = c.request("clippings/issue", json!({ "target": cursor_in_cell_c2, "template": null, "permalink": true }));
    assert_eq!(unopened["issue"], Value::Null);
}

#[test]
fn an_untitled_document_exports_without_templates_or_a_link() {
    // didOpen "untitled:Untitled-1" (languageId typescript) with "// TODO draft\n"
    // issueTemplates -> []; issue with permalink true -> body starts with "**TODO** at `Untitled-1:1`\n\n```\n"
}

#[test]
fn an_export_in_flight_does_not_hold_up_shutdown() {
    // workspace() and commit_with_origin(&root); Client::start; settled_top().
    // Send `clippings/issue` (cursor in src/a.ts, permalink true) with `c.conn.sender.send(...)` directly,
    // without waiting for its response, then:
    c.shutdown(); // asserts the server thread joins with Ok
    // The worker may answer after the loop ended or give up on the `closing` flag; either way its
    // send on the closed connection is ignored and nothing panics.
}
````

Version 1 clients are already covered by `lsp_rejects_a_version_1_client` from Task 1; no harness test repeats it.

In `protocol.test.ts`, add `templateFields` and `issueFields` (`satisfies Record<keyof IssueTemplate, 1>`, `Record<keyof Issue, 1>`); write `.github/ISSUE_TEMPLATE/bug.md` (`---\nname: Bug\n---\nx\n`) into the test directory in `before`; assert the keys of `issueTemplates` entries and of `issue` (cursor in `a.ts`, `permalink: false`).

- [ ] **Step 3: Run and see them fail**

Run: `cargo test -p clippings-core --test server -- issue untitled export_in_flight`
Expected: FAIL with `unknown method clippings/issueTemplates`.

- [ ] **Step 4: Implement**

Both handlers return `None` from `handle_request` and answer through `spawn_reply(self.out.clone(), id, job)`.

- **`issueTemplates`** takes on the main loop: `uri_to_path(uri)`, its tree root, `self.fs.clone()`. On the worker: with no path, no templates; else root = `issue::repo_root(fs, path.parent())`, else the tree root, else none; then `issue::templates`, mapped to `p::IssueTemplate`.
- **`issue`** takes on the main loop: `self.locate(&target)` (answer `{ issue: null }` inline when `None`), the tree root, a clone of `self.settings.actions`, the two flags, and `self.closing.clone()`. `build_issue` on the worker:
  1. Root and templates as above. The requested template is the listed one whose `file` equals the parameter, else none (`Issue.template` is then `null`).
  2. Lines: `first = todo.start.line`; `last = todo.end.line`, minus one when `todo.end.character == 0` and `todo.end.line > first`.
  3. Link: only when `permalink` is true, the URI's scheme is `file`, and there is a path. `repo_info(parent, path, &job.closing)` and `web_url(remote)`; no blob means no link at all. The anchor: pass the blob through `scanner::decode` (UTF-16 transcoding and BOM removal, exactly what the working text went through in `locate`), convert the result with `String::from_utf8_lossy`, and call `anchor` with the first line's text; a blob that decodes to `None` (binary) gives a link without an anchor (ruling 19). Path in the repository: `info.prefix` + file name.
  4. `title` with `LabelFields { line: first, column: start.character + 1, tag, sub_tag, before, after, file_path }` and the template's `title` as prefix when non-empty; `excerpt` with `actions.context_lines()`; `todo_block` with `display_path` and, as `info`, `fence_info` of that path when the URI's scheme is `file`, else `""` (ruling 16: a Python cell must not be fenced as `ipynb`); `body`; `document`.

- [ ] **Step 5: Run and commit**

Run: the Rust gate, then the extension gate. Expected: PASS.

```bash
git add crates/clippings-core extension/src/test/unit/protocol.test.ts
git commit -m "feat(server): issueTemplates and issue requests on a worker thread"
```

---

### Task 11: Client plumbing: requests, pure helpers, last inserted tag

**Files:**
- Modify: `extension/src/server/connection.ts`, `extension/src/state/viewState.ts`
- Create: `extension/src/actions/text.ts`
- Test: `extension/src/test/unit/actions.test.ts` (create), `extension/src/test/unit/viewState.test.ts`

**Interfaces:**
- Produces (`ServerConnection`), each `undefined` with no running server and wrapped in `untilRetired` like `export()`:
  - `composeTodo(uri: string, languageId: string, tag: string): Promise<ComposeTodoResult | undefined>`
  - `todo(target: TodoRef): Promise<TodoDetails | null | undefined>`
  - `issueTemplates(uri: string): Promise<IssueTemplate[] | undefined>`
  - `issue(target: TodoRef, template: string | null, permalink: boolean): Promise<Issue | null | undefined>`
- Produces (`ViewStateStore`): `lastInsertTag(): string | undefined`, `setLastInsertTag(tag: string): Promise<void>`; `WORKSPACE_KEYS` gains `'lastInsertTag'`, so `reset()` and with it `clippings.resetCache` clear it.
- Produces (`actions/text.ts`, no `vscode` import):
  - `needsLeadingSpace(before: string): boolean`
  - `orderTags(tags: readonly string[], last: string | undefined): string[]`
  - `editSelection(value: string, tagLength: number): [number, number]`
  - `editedText(original: string, input: string | undefined): string | undefined`
  - `destinations(setting: IssueDestination): { document: boolean; clipboard: boolean }`
  - `fileName(uri: string): string` (the URI path's last segment, percent-decoded)
  - `NO_TEMPLATE = 'No template'`
  - `templateLabels(templates: readonly IssueTemplate[]): string[]`: one pick label per template, in order, all distinct and none equal to `NO_TEMPLATE` (ruling 18)
  - `templateMissing(requested: string | null, issue: Issue): boolean`: a template was asked for and the server used none

- [ ] **Step 1: Write the failing tests** (`actions.test.ts`)

```ts
describe('todo action helpers', () => {
  it('puts a space before an inserted comment only after code', () => {
    assert.equal(needsLeadingSpace(''), false);
    assert.equal(needsLeadingSpace('    '), false);
    assert.equal(needsLeadingSpace('\t'), false);
    assert.equal(needsLeadingSpace('foo(); '), false);
    assert.equal(needsLeadingSpace('foo();'), true);
  });

  it('moves the last inserted tag to the top', () => {
    assert.deepEqual(orderTags(['BUG', 'TODO', 'FIXME'], 'TODO'), ['TODO', 'BUG', 'FIXME']);
    assert.deepEqual(orderTags(['BUG', 'TODO'], 'GONE'), ['BUG', 'TODO']);
    assert.deepEqual(orderTags(['BUG', 'TODO'], undefined), ['BUG', 'TODO']);
  });

  it('selects the text after the tag', () => {
    assert.deepEqual(editSelection('TODO fix the thing', 4), [5, 18]);
    assert.deepEqual(editSelection('TODO(alice): fix', 4), [4, 16]);
    assert.deepEqual(editSelection('fix', 0), [0, 3]);
  });

  it('turns edit input into a replacement or nothing', () => {
    assert.equal(editedText('TODO a', undefined), undefined);
    assert.equal(editedText('TODO a', 'TODO a'), undefined);
    assert.equal(editedText('TODO a', '   '), undefined);
    assert.equal(editedText('TODO a', '  FIXME b  '), 'FIXME b');
  });

  it('maps the destination setting', () => {
    assert.deepEqual(destinations('document'), { document: true, clipboard: false });
    assert.deepEqual(destinations('clipboard'), { document: false, clipboard: true });
    assert.deepEqual(destinations('document and clipboard'), { document: true, clipboard: true });
  });

  it('names a file from its URI', () => {
    assert.equal(fileName('file:///r/a%20b.ts'), 'a b.ts');
    assert.equal(fileName('untitled:Untitled-1'), 'Untitled-1');
  });

  it('gives every issue template its own pick label', () => {
    const t = (file: string, name: string) => ({ file: `.github/ISSUE_TEMPLATE/${file}`, name, description: '' });
    assert.deepEqual(templateLabels([t('bug.md', 'Bug report'), t('idea.yml', 'Feature request')]), [
      'Bug report',
      'Feature request',
    ]);
    assert.deepEqual(templateLabels([t('bug.md', 'Bug'), t('bug.yml', 'Bug'), t('other.md', 'Other')]), [
      'Bug (bug.md)',
      'Bug (bug.yml)',
      'Other',
    ]);
    assert.deepEqual(templateLabels([t('none.md', 'No template')]), ['No template (none.md)']);
    assert.deepEqual(templateLabels([]), []);
  });

  it('knows when a requested template was not used', () => {
    const issue = (template: string | null) => ({ title: 't', body: 'b', document: 'd', template });
    assert.equal(templateMissing('.github/ISSUE_TEMPLATE/bug.md', issue(null)), true);
    assert.equal(templateMissing('.github/ISSUE_TEMPLATE/bug.md', issue('.github/ISSUE_TEMPLATE/bug.md')), false);
    assert.equal(templateMissing(null, issue(null)), false);
  });
});
```

In `viewState.test.ts`, in the reset test: call `await store.setLastInsertTag('FIXME')`, assert `store.lastInsertTag() === 'FIXME'` before `reset()`, and keep the existing assertion that only `epoch` remains after it.

- [ ] **Step 2: Run and see them fail**

Run: `pnpm -C extension typecheck`
Expected: FAIL (missing module and methods).

- [ ] **Step 3: Implement** as in Interfaces. `editSelection` starts after the tag and any spaces following it. `lastInsertTag` returns a value only when it is a string. `templateLabels` uses a template's `name` as its label, or `<name> (<base name of file>)` when that name occurs more than once in the list or equals `NO_TEMPLATE`; the files are all in one directory, so base names differ and the labels are distinct. `templateMissing` is `requested !== null && issue.template === null`. `text.ts` imports `IssueTemplate` and `Issue` from `protocol.ts` with `import type`.

- [ ] **Step 4: Run and commit**

Run: the extension gate. Expected: PASS.

```bash
git add extension/src
git commit -m "feat(extension): requests and helpers for todo actions"
```

---

### Task 12: Insert TODO

**Files:**
- Modify: `extension/package.json`, `extension/src/extension.ts`, `extension/src/testApi.ts`
- Create: `extension/src/commands/insertTodo.ts`, `extension/src/test/integration/actions.test.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/integration/commands.test.ts`

**Interfaces:**
- Consumes: `ServerConnection.composeTodo`, `ViewStateStore.lastInsertTag` / `setLastInsertTag`, `orderTags`, `needsLeadingSpace`, `Prompts`, `ConfigurationSync.current`.
- Produces: `registerInsertTodo(deps: { server: ServerConnection; sync: ConfigurationSync; store: ViewStateStore; prompts: Prompts }): { disposables: vscode.Disposable[]; resetNotice(): void }`, registering `clippings.insertTodo`. `resetNotice` clears the once-per-session flag of the "does not match" message.
- Produces (`testApi.ts`, `TestHooks`): `resetInsertNotice(): void`, wired to `resetNotice` in `extension.ts`.

This task declares only `clippings.insertTodo`. The other four commands are declared in the tasks that register them (Global Constraints), so the suite is green after every task.

- [ ] **Step 1: Write the failing manifest tests**

In `manifest.test.ts` rename the command count test to `declares 38 commands in the Clippings category` and change both `37` to `38` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"). Add `keybindings: { command: string; key: string; mac: string; when: string }[]` to the `Manifest` type, `group?: string` to `MenuItem`, and:

```ts
it('declares the todo actions, their menu entries and the insert keybinding', () => {
  const titles = Object.fromEntries(manifest.contributes.commands.map((c) => [c.command, c.title]));
  assert.equal(titles['clippings.insertTodo'], 'Insert TODO');
  const palette = manifest.contributes.menus['commandPalette'] ?? [];
  assert.ok(!palette.some((i) => i.command === 'clippings.insertTodo'));
  assert.deepEqual(manifest.contributes.keybindings, [
    { command: 'clippings.insertTodo', key: 'ctrl+k t', mac: 'cmd+k t', when: 'editorTextFocus && !editorReadonly' },
  ]);
});
```

Tasks 13 and 14 add their commands to this test.

In `commands.test.ts` rename the first test to `registers the 38 declared and 3 registration-only commands` and assert `declared.length === 38` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"). In `runs each command at least once without error`, directly after the existing `await vscode.window.showTextDocument(editor.document);` line, add:

```ts
// Seven tags are configured, so the pick shows; cancelling it leaves src/app.ts unedited.
api.test.prompts.script(undefined);
await run('clippings.insertTodo');
assert.equal(editor.document.isDirty, false, 'a cancelled Insert TODO edits nothing');
```

- [ ] **Step 2: Write the failing integration tests** (`actions.test.ts`, suite `describe('todo actions', ...)`)

Setup shared by Tasks 12 to 14: `before` gets the API, runs `clippings.resetCache` (so no last inserted tag is left from an earlier run), waits `whenIdle` and `treeBecomes(api, DEFAULT_TREE)`. Tests write their files under `workspacePath('tmp-actions', ...)`. `afterEach` runs `workbench.action.revertAndCloseActiveEditor` until no editor is open, removes `tmp-actions` with `rmSync(..., { recursive: true, force: true })`, restores any setting it changed with `setSetting(key, undefined)`, and waits `treeBecomes(api, DEFAULT_TREE)`. A helper `openAt(path, line, character)` opens the file and sets one empty selection.

```ts
it('inserts a comment in the document\'s syntax and remembers the tag', async () => {
  // tmp-actions/insert.ts = 'const a = 1;\n\n'; cursor (1, 0)
  api.test.prompts.script('FIXME');
  await vscode.commands.executeCommand('clippings.insertTodo');
  const pick = api.test.prompts.shown.at(-1);
  assert.deepEqual(pick, { kind: 'pick', items: ['BUG', 'HACK', 'FIXME', 'TODO', 'XXX', '[ ]', '[x]'], options: { title: 'Insert TODO' } });
  assert.equal(editor.document.lineAt(1).text, '// FIXME ');
  assert.deepEqual([editor.selection.active.line, editor.selection.active.character], [1, 9]);
  assert.equal(editor.document.isDirty, true, 'the document is not saved');
  // second run, same cursor: the pick lists FIXME first
  api.test.prompts.script('FIXME');
  await vscode.commands.executeCommand('clippings.insertTodo');
  assert.equal((api.test.prompts.shown.at(-1) as { items: string[] }).items[0], 'FIXME');
});

it('puts one space between code and the inserted comment, and keeps the selection', async () => {
  // insert.ts = 'const a = 1;\n'; cursor at (0, 12), script 'TODO':
  //   line 0 becomes 'const a = 1; // TODO ' and the cursor is at (0, 21).
  // Rewrite the document to 'const a = 1;\n'; selection anchored at (0, 12) with its active end at (0, 6)
  // (reversed, non-empty), script 'TODO':
  //   line 0 becomes 'const // TODO a = 1;' : inserted at the selection's start, nothing replaced, and no
  //   extra space because 'const ' already ends in one.
});

it('uses the language id for a Python file and an untitled document', async () => {
  // tmp-actions/insert.py = '\n' -> '# TODO '
  // openTextDocument({ language: 'html', content: '' }) -> '<!-- TODO  -->' with the cursor at character 10
});

it('skips the pick with one tag, and uses TODO when no tags are configured', async () => {
  // tmp-actions/insert.ts = '\n\n'. `picks()` counts the entries of api.test.prompts.shown with kind 'pick'.
  // general.tags ['NOTE'], cursor (0, 0): picks() is unchanged by the command and line 0 is '// NOTE '.
  // general.tags [], cursor (1, 0): picks() is unchanged and line 1 is '// TODO ' (ruling 15: the server
  //   scans for TODO when the list is empty, so that is the tag to insert). No warning is shown.
  // Neither half asserts anything about the "does not match" message: the server may not have applied
  // the new tags yet when it composes, so `recognised` is not fixed here.
});

it('says once when the inserted comment will not be found', async () => {
  // The flag lives for the whole extension session and `shown` accumulates over the whole run, so make
  // the test independent of what ran before it:
  api.test.resetInsertNotice();
  const from = api.test.prompts.shown.length;
  // tmp-actions/q.sql = '\n\n'; insert at (0, 0) and at (1, 0) with script('TODO') each.
  // The default regex has no `--` leader, so `recognised` is false whatever the timing.
  const notices = api.test.prompts.shown.slice(from).filter((s) => s.kind === 'info');
  assert.deepEqual(notices, [{
    kind: 'info',
    message: 'Clippings: the inserted comment does not match clippings.regex.regex, so it will not appear in the tree.',
    actions: [],
  }]);
  // and both lines read '-- TODO '
});

it('does not share the insert chord with a built-in command', async () => {
  await vscode.commands.executeCommand('workbench.action.openDefaultKeybindingsFile');
  const text = vscode.window.activeTextEditor?.document.getText() ?? '';
  const chord = process.platform === 'darwin' ? 'cmd+k t' : 'ctrl+k t';
  const bound = [...text.matchAll(/"key":\s*"([^"]+)",\s*"command":\s*"([^"]+)"/g)]
    .filter((m) => m[1] === chord)
    .map((m) => m[2]);
  assert.ok(text.length > 0, 'the default keybindings document opened');
  assert.deepEqual(bound.filter((command) => command !== 'clippings.insertTodo'), []);
});
```

- [ ] **Step 3: Run and see them fail**

Run: `pnpm -C extension build && pnpm -C extension test:unit`
Expected: the manifest tests FAIL (37 commands, no keybindings).

- [ ] **Step 4: Add the manifest entries**

In `package.json`: one command, `{ "command": "clippings.insertTodo", "title": "Insert TODO", "category": "Clippings" }`, and `"keybindings": [{ "command": "clippings.insertTodo", "key": "ctrl+k t", "mac": "cmd+k t", "when": "editorTextFocus && !editorReadonly" }]`. No menu entry: the command stays in the palette. Do not declare the other four commands yet.

- [ ] **Step 5: Implement `clippings.insertTodo`** (spec §2.3)

1. No active text editor: return.
2. `tags = sync.current.general.tags ?? []`; when that is empty, `tags = ['TODO']` (ruling 15). One tag: use it without a pick. Otherwise `prompts.pickItem(orderTags(tags, store.lastInsertTag()).map((label) => ({ label })), { title: 'Insert TODO' })`; a cancelled pick returns.
3. `server.composeTodo(document.uri.toString(), document.languageId, tag)`; `undefined` returns.
4. `at = editor.selections[0].start`; `lead = needsLeadingSpace(line text before at) ? ' ' : ''`; `editor.edit((b) => b.insert(at, lead + text))`. Then replace only `editor.selections[0]` with an empty selection at `at.character + lead.length + cursor`; the other selections stay as VS Code left them. Do not save.
5. `store.setLastInsertTag(tag)`.
6. When `recognised` is false and the flag is not set: set the flag and fire `void prompts.message('info', 'Clippings: the inserted comment does not match clippings.regex.regex, so it will not appear in the tree.')`. Not awaited (Global Constraints). The flag is a variable in the closure, so the message shows at most once per extension session; `resetNotice` clears it.

Register it in `extension.ts` next to `registerGoToCommands`, pushing `disposables` onto the subscriptions, and add `resetInsertNotice: () => insert.resetNotice()` to the test hooks object with its declaration in `testApi.ts`:

```ts
/** Lets the next unrecognised Insert TODO show its once-per-session message again. */
resetInsertNotice(): void;
```

- [ ] **Step 6: Run the gates and the integration suite**

Run: the extension gate, then `pnpm -C extension test:integration`, and once more with `CLIPPINGS_TEST_VSCODE=1.91.0 pnpm -C extension test:integration` (the `engines.vscode` floor; CI runs both).
Expected: PASS. **If `does not share the insert chord with a built-in command` fails on either version, stop: do not pick another chord. Report the conflicting command to the owner (spec §2.1, decision 9).**

- [ ] **Step 7: Commit**

```bash
git add extension/package.json extension/src
git commit -m "feat(extension): Insert TODO"
```

---

### Task 13: Copy, Edit and Remove

**Files:**
- Create: `extension/src/commands/todoActions.ts`
- Modify: `extension/package.json`, `extension/src/extension.ts`, `extension/src/test/integration/actions.test.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/integration/commands.test.ts`

**Interfaces:**
- Consumes: `ServerConnection.todo`, `editSelection`, `editedText`, `fileName`, `Prompts`, protocol `Span`, `TodoDetails`.
- Produces: `registerTodoActions(deps: { server: ServerConnection; prompts: Prompts }): vscode.Disposable[]`, registering `clippings.copyTodo`, `clippings.editTodo`, `clippings.removeTodo`. Each takes the tree element (a node ID string) as its first argument and returns when it is not a string.
- Produces (exported; it keeps no state, and the integration tests call it directly to reach the branches no command can): `applySpan(uri: string, span: Span, replacement: string, prompts: Prompts): Promise<boolean>`.

- [ ] **Step 1: Write the failing manifest and command tests**

In `manifest.test.ts` rename the count test to `declares 41 commands ...` with both numbers `41` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"), and add to `declares the todo actions, their menu entries and the insert keybinding`:

```ts
assert.equal(titles['clippings.copyTodo'], 'Copy TODO');
assert.equal(titles['clippings.editTodo'], 'Edit TODO...');
assert.equal(titles['clippings.removeTodo'], 'Remove TODO');
const context = manifest.contributes.menus['view/item/context'] ?? [];
const entry = (command: string) => context.find((i) => i.command === command);
const entries: [string, string][] = [
  ['clippings.copyTodo', '0-todo@1'],
  ['clippings.editTodo', '0-todo@2'],
  ['clippings.removeTodo', '0-todo@3'],
];
for (const [command, group] of entries) {
  assert.equal(entry(command)?.when, 'view == clippings-view && viewItem == todo', command);
  assert.equal(entry(command)?.group, group, command);
}
for (const command of ['clippings.copyTodo', 'clippings.editTodo', 'clippings.removeTodo']) {
  assert.equal(palette.find((i) => i.command === command)?.when, 'false', command);
}
```

In `commands.test.ts`: `registers the 41 declared and 3 registration-only commands`, `declared.length === 41` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"), and after the `clippings.insertTodo` lines from Task 12:

```ts
// Without a node ID these return at once.
for (const id of ['copyTodo', 'editTodo', 'removeTodo']) await run(`clippings.${id}`);
```

- [ ] **Step 2: Write the failing integration tests**

Each test writes `tmp-actions/edit.ts` and waits until the tree shows its todos (`itemAt(api, 'workspace', 'tmp-actions', 'edit.ts', '<label>')` inside `waitFor` on `api.test.tree.onDidChange`). `read()` is `readFileSync(workspacePath('tmp-actions', 'edit.ts'), 'utf8')`.

```ts
const SOURCE = 'const a = 1; // TODO fix the thing\n// FIXME drop me\n';

it('copies the comment as written', async () => {
  await vscode.commands.executeCommand('clippings.copyTodo', todo.id);
  assert.equal(await vscode.env.clipboard.readText(), '// TODO fix the thing');
});

it('edits the tag and text and saves a clean file', async () => {
  api.test.prompts.script('FIXME now urgent');
  await vscode.commands.executeCommand('clippings.editTodo', todo.id);
  const shown = api.test.prompts.shown.at(-1) as { kind: 'input'; options: vscode.InputBoxOptions };
  assert.equal(shown.options.title, 'Edit TODO');
  assert.equal(shown.options.value, 'TODO fix the thing');
  assert.deepEqual(shown.options.valueSelection, [5, 18]);
  assert.equal(await shown.options.validateInput?.('  '), 'Use Remove TODO to delete the comment.');
  assert.equal(await shown.options.validateInput?.('x'), undefined);
  assert.equal(read(), 'const a = 1; // FIXME now urgent\n// FIXME drop me\n');
  assert.equal(vscode.window.activeTextEditor, undefined, 'the file is not revealed');
});

it('does nothing for cancelled, unchanged or empty edit input', async () => {
  for (const answer of [undefined, 'TODO fix the thing', '']) {
    api.test.prompts.script(answer);
    await vscode.commands.executeCommand('clippings.editTodo', todo.id);
    assert.equal(read(), SOURCE);
  }
});

it('removes a comment on its own line with its line, and a trailing one with its gap', async () => {
  await vscode.commands.executeCommand('clippings.removeTodo', fixme.id);
  assert.equal(read(), 'const a = 1; // TODO fix the thing\n');
  // wait for the tree, take the TODO node again
  await vscode.commands.executeCommand('clippings.removeTodo', todo.id);
  assert.equal(read(), 'const a = 1;\n');
});

it('warns and edits nothing when the tree is stale', async () => {
  // edit.ts = '// TODO one\n'; take the node id; then writeFileSync(edit.ts, '\n// TODO one\n')
  await vscode.commands.executeCommand('clippings.removeTodo', stale.id);
  assert.deepEqual(api.test.prompts.shown.at(-1), {
    kind: 'warning', message: 'Clippings: that TODO is no longer there.', actions: [],
  });
  assert.equal(read(), '\n// TODO one\n');
});

it('leaves an already dirty document unsaved', async () => {
  // open edit.ts (SOURCE) in an editor, insert 'let b;\n' at (2, 0) without saving
  api.test.prompts.script('TODO later');
  await vscode.commands.executeCommand('clippings.editTodo', todo.id);
  assert.equal(document.lineAt(0).text, 'const a = 1; // TODO later');
  assert.equal(document.isDirty, true);
  assert.equal(read(), SOURCE, 'the file on disk is untouched');
});
```

The stale test passes whether or not the tree has refreshed: the old ID either resolves to a start with no todo, or is unknown.

The server re-reads the same buffer VS Code holds, so no command can make a span's text differ from the document. The check behind spec goal 1 is therefore tested on `applySpan` itself, with the test's own `Prompts` (`import { applySpan } from '../../commands/todoActions'`, `import { Prompts } from '../../ui/prompts'`, value imports as `settings.test.ts` does for `SettingWriter`). `uri(name)` is `vscode.Uri.file(workspacePath('tmp-actions', name)).toString()`; `range(a, b, c, d)` builds a protocol `Range`.

```ts
it('applySpan refuses a span whose text is not what the document holds', async () => {
  // edit.ts = SOURCE
  const prompts = new Prompts();
  const span = { range: range(0, 16, 0, 34), text: 'TODO fix another thing' };
  assert.equal(await applySpan(uri('edit.ts'), span, 'TODO x', prompts), false);
  assert.deepEqual(prompts.shown, [{
    kind: 'warning', message: 'Clippings: edit.ts changed since it was scanned. Refresh and try again.', actions: [],
  }]);
  assert.equal(read(), SOURCE, 'the file is byte-identical');
});

it('applySpan says so when the file cannot be opened', async () => {
  // tmp-actions/gone.ts is never written
  const prompts = new Prompts();
  const span = { range: range(0, 0, 0, 4), text: 'TODO' };
  assert.equal(await applySpan(uri('gone.ts'), span, '', prompts), false);
  assert.deepEqual(prompts.shown, [{ kind: 'warning', message: 'Clippings: could not edit gone.ts.', actions: [] }]);
});

it('applySpan applies a matching span and saves a clean file', async () => {
  // edit.ts = SOURCE
  const prompts = new Prompts();
  const span = { range: range(0, 16, 0, 34), text: 'TODO fix the thing' };
  assert.equal(await applySpan(uri('edit.ts'), span, 'TODO done', prompts), true);
  assert.deepEqual(prompts.shown, []);
  assert.equal(read(), 'const a = 1; // TODO done\n// FIXME drop me\n');
});
```

A notebook cell (rulings 8 and 9), modelled on `notebook.test.ts`:

```ts
it('edits a todo in a notebook cell and does not save the notebook', async () => {
  // tmp-actions/cells.ipynb = JSON.stringify of the NOTEBOOK object in notebook.test.ts, with one code cell
  // whose source is ['# TODO cell one\n', 'x = 1\n']. `onDisk` is that string.
  const notebook = await vscode.workspace.openNotebookDocument(vscode.Uri.file(path));
  await vscode.window.showNotebookDocument(notebook);
  // wait for itemAt(api, 'workspace', 'tmp-actions', 'cells.ipynb', 'TODO cell one') -> cellTodo
  api.test.prompts.script('TODO cell edited');
  await vscode.commands.executeCommand('clippings.editTodo', cellTodo.id);
  assert.equal(notebook.cellAt(0).document.lineAt(0).text, '# TODO cell edited');
  assert.equal(notebook.isDirty, true, 'the action never saves a notebook');
  assert.equal(readFileSync(path, 'utf8'), onDisk);
  // End as notebook.test.ts does, so `afterEach` finds nothing open and no cell buffer holds a todo:
  // empty every cell with one WorkspaceEdit, `await notebook.save()`, `workbench.action.closeAllEditors`.
});
```

- [ ] **Step 3: Run and see them fail**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`, then `pnpm -C extension test:integration`
Expected: the manifest test FAILS (38 commands); the new integration tests FAIL to build (`applySpan` missing) and, once stubbed, with `command 'clippings.copyTodo' not found`.

- [ ] **Step 4: Implement** (spec §2.4)

In `package.json` add the three commands (category `Clippings`, titles as asserted), three `view/item/context` entries at the top of the list (`"when": "view == clippings-view && viewItem == todo"`, groups `0-todo@1` to `0-todo@3`), and three `commandPalette` entries with `"when": "false"`.

Every message below has no actions, so each is fired with `void` and never awaited (Global Constraints).

- Each command calls `server.todo({ id })`. `undefined` (no server): return. `null`: `void prompts.message('warning', 'Clippings: that TODO is no longer there.')` and return.
- Copy: `vscode.env.clipboard.writeText(todo.comment.text)`.
- Edit: `prompts.input({ title: 'Edit TODO', value: todo.edit.text, valueSelection: editSelection(todo.edit.text, todo.tagLength), validateInput: (v) => (v.trim() === '' ? 'Use Remove TODO to delete the comment.' : undefined) })`, then `editedText`; `undefined` returns; otherwise `applySpan(todo.uri, todo.edit, text, prompts)`.
- Remove: `applySpan(todo.uri, todo.remove, '', prompts)`.
- `applySpan`, in this order, with `name = fileName(uri)`:
  1. `openTextDocument(vscode.Uri.parse(uri))`; on a throw, `void prompts.message('warning', \`Clippings: could not edit ${name}.\`)` and `false`.
  2. `wasDirty = document.isDirty`.
  3. If `document.getText(range) !== span.text`: `void prompts.message('warning', \`Clippings: ${name} changed since it was scanned. Refresh and try again.\`)` and `false`.
  4. One `WorkspaceEdit` with one `replace`; `applyEdit` returning `false` gives the `could not edit` warning, fired the same way, and `false`.
  5. If `!wasDirty && document.uri.scheme === 'file'`: `await document.save()`; `false` or a throw gives the `could not edit` warning and `false` (ruling 8). A notebook cell's scheme is `vscode-notebook-cell`, so it is never saved here.
  6. `true`.
  Never call `showTextDocument`.

Register in `extension.ts`.

- [ ] **Step 5: Run and commit**

Run: the extension gate and `pnpm -C extension test:integration`. Expected: PASS.

```bash
git add extension/package.json extension/src
git commit -m "feat(extension): Copy, Edit and Remove TODO from the tree"
```

---

### Task 14: Export as GitHub Issue Markdown

**Files:**
- Create: `extension/src/export/issue.ts`, `tests/fixtures/workspace/.github/ISSUE_TEMPLATE/bug_report.md`
- Modify: `extension/package.json`, `extension/src/extension.ts`, `extension/src/test/integration/actions.test.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/integration/commands.test.ts`

**Interfaces:**
- Consumes: `ServerConnection.todo`, `ServerConnection.issueTemplates`, `ServerConnection.issue`, `issueDestination`, `issueTemplates` (from `config/clientSettings.ts`), `destinations`, `fileName`, `NO_TEMPLATE`, `templateLabels`, `templateMissing`, `Prompts`, `ConfigurationSync.current`.
- Produces: `registerIssueExport(deps: { server: ServerConnection; sync: ConfigurationSync; prompts: Prompts }): vscode.Disposable[]`, registering `clippings.exportIssueMarkdown`.

- [ ] **Step 1: Add the fixture template**

`tests/fixtures/workspace/.github/ISSUE_TEMPLATE/bug_report.md` with the `BUG` text from Task 9. It is in a hidden directory, so `DEFAULT_TREE` and the other integration suites do not change; confirm by running the whole integration suite in Step 4. The test workspace is a copy outside any repository, so the repository root is the workspace folder (ruling 1).

- [ ] **Step 2: Write the failing tests**

In `manifest.test.ts` rename the count test to `declares 42 commands ...` with both numbers `42` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"), and add to `declares the todo actions, their menu entries and the insert keybinding`:

```ts
assert.equal(titles['clippings.exportIssueMarkdown'], 'Export as GitHub Issue Markdown');
assert.equal(entry('clippings.exportIssueMarkdown')?.when, 'view == clippings-view && viewItem == todo');
assert.equal(entry('clippings.exportIssueMarkdown')?.group, '0-todo@4');
assert.ok(!palette.some((i) => i.command === 'clippings.exportIssueMarkdown'));
```

In `commands.test.ts`: `registers the 42 declared and 3 registration-only commands`, `declared.length === 42` (numbers for `main` at `cedca59`; on landing use the ones in "Epic coordination"), import `windowCaughtUp` from `./helpers`, and after the `clippings.reveal` line (src/app.ts is the active editor there):

```ts
// Line 2 of src/app.ts is `  route();`: no todo, so the export stops at its message and opens nothing.
const app = await vscode.window.showTextDocument(editor.document);
app.selection = new vscode.Selection(2, 0, 2, 0);
await windowCaughtUp();
await run('clippings.exportIssueMarkdown');
assert.equal(vscode.window.activeTextEditor?.document.uri.toString(), editor.document.uri.toString());
```

Integration tests, in `actions.test.ts`. `tmp-actions/export.ts` is `'const a = 1;\n// TODO fix the thing\n'`. `BLOCK` is ``'**TODO** at `tmp-actions/export.ts:2`\n\n```ts\nconst a = 1;\n// TODO fix the thing\n```'``.

```ts
it('exports a tree todo into an untitled markdown document', async () => {
  api.test.prompts.script('No template');
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown', todo.id);
  assert.deepEqual(api.test.prompts.shown.at(-1), {
    kind: 'pick', items: ['No template', 'Bug report'], options: { title: 'Issue template' },
  });
  const document = vscode.window.activeTextEditor?.document;
  assert.equal(document?.isUntitled, true);
  assert.equal(document?.languageId, 'markdown');
  assert.equal(document?.getText(), `# TODO: fix the thing\n\n${BLOCK}\n`);
});

it('lays the todo out in a chosen template', async () => {
  api.test.prompts.script('Bug report');
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown', todo.id);
  const text = vscode.window.activeTextEditor?.document.getText() ?? '';
  assert.ok(text.startsWith('# [Bug]: TODO: fix the thing\n\n<!-- Issue template: Bug report (bug_report.md). Labels: bug, triage. Assignees: octocat. -->\n\n## What happened\n\n**TODO** at'), text);
});

it('cancels the export when the template pick is cancelled', async () => {
  api.test.prompts.script(undefined);
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown', todo.id);
  assert.equal(vscode.window.activeTextEditor, undefined);
});

it('copies the body, and the title on request, with the clipboard destination', async () => {
  await setSetting('actions.issueTemplates', 'never');
  await setSetting('actions.issueDestination', 'clipboard');
  api.test.prompts.script(undefined);
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown', todo.id);
  assert.deepEqual(api.test.prompts.shown.at(-1), {
    kind: 'info', message: 'Clippings: copied the issue body. Title: TODO: fix the thing', actions: ['Copy Title'],
  });
  assert.equal(await vscode.env.clipboard.readText(), BLOCK);
  assert.equal(vscode.window.activeTextEditor, undefined, 'no document with the clipboard destination');
  api.test.prompts.script('Copy Title');
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown', todo.id);
  assert.equal(await vscode.env.clipboard.readText(), 'TODO: fix the thing');
});

it('does both with the document and clipboard destination', async () => {
  // issueTemplates never, issueDestination 'document and clipboard', script(undefined)
  // an untitled markdown document is active and the clipboard holds BLOCK
});

it('exports the todo under the cursor from the palette', async () => {
  await setSetting('actions.issueTemplates', 'never');
  await openAt(workspacePath('tmp-actions', 'export.ts'), 1, 8);
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown');
  assert.ok(vscode.window.activeTextEditor?.document.getText().startsWith('# TODO: fix the thing\n'));
});

it('says so when the cursor line has no todo', async () => {
  await setSetting('actions.issueTemplates', 'never');
  await openAt(workspacePath('tmp-actions', 'export.ts'), 0, 0);
  await vscode.commands.executeCommand('clippings.exportIssueMarkdown');
  assert.deepEqual(api.test.prompts.shown.at(-1), { kind: 'info', message: 'Clippings: no TODO on this line.', actions: [] });
  assert.equal(vscode.window.activeTextEditor?.document.isUntitled, false);
});
```

- [ ] **Step 3: Implement** (spec §2.5)

In `package.json` add the command (`"title": "Export as GitHub Issue Markdown"`, category `Clippings`) and one `view/item/context` entry after the three from Task 13 (`"when": "view == clippings-view && viewItem == todo"`, `"group": "0-todo@4"`). No `commandPalette` entry: the command stays in the palette.

Messages without actions are fired with `void` and never awaited; only the `Copy Title` message in step 5 is awaited (Global Constraints).

1. Target: a string argument gives `{ id }`. Otherwise the active editor's `{ uri, position: selections[0].active }`; with no editor, return. Then `server.todo(target)`, before any prompt: `undefined` returns; `null` gives `void prompts.message('warning', 'Clippings: that TODO is no longer there.')` for a tree target and `void prompts.message('info', 'Clippings: no TODO on this line.')` for a cursor target, and returns. Its `uri` is the one used for templates.
2. Template: when `issueTemplates(sync.current) === 'ask'`, `server.issueTemplates(uri)`. With one or more: `labels = templateLabels(templates)`, then `prompts.pickItem([{ label: NO_TEMPLATE }, ...templates.map((t, i) => ({ label: labels[i], description: fileName(t.file), detail: t.description }))], { title: 'Issue template' })`. `undefined` cancels the export. `NO_TEMPLATE` gives `null`; any other answer is resolved by position, `templates[labels.indexOf(answer)]`, never by `name`: names are free text, and two templates may share one (ruling 18).
3. `server.issue(target, template?.file ?? null, vscode.workspace.isTrusted)`. `undefined`: return. `null`: the same two messages as in step 1, fired the same way.
4. If `templateMissing(template?.file ?? null, issue)`: `void prompts.message('warning', 'Clippings: issue template not found; exported without it.')`, and carry on with the export. This branch has no integration test, because nothing can delete the template between the two requests of one command; it is pinned by the `templateMissing` unit test in Task 11 and by the server test in Task 10 that asks for an unlisted template and gets `template: null` with the plain body.
5. `destinations(issueDestination(sync.current))`. Document: `openTextDocument({ language: 'markdown', content: issue.document })`, then `showTextDocument(document, { preview: false })`. Clipboard: `vscode.env.clipboard.writeText(issue.body)`, then `await prompts.message('info', \`Clippings: copied the issue body. Title: ${issue.title}\`, 'Copy Title')`; on `Copy Title`, write `issue.title` to the clipboard. With both, open the document first.

Register in `extension.ts` next to `registerExport`.

- [ ] **Step 4: Run and commit**

Run: the extension gate and `pnpm -C extension test:integration` (the whole suite, to confirm the new fixture file changed no other suite). Expected: PASS.

```bash
git add extension/package.json extension/src tests/fixtures/workspace/.github
git commit -m "feat(extension): Export as GitHub Issue Markdown, with issue templates"
```

---

### Task 15: Documentation and the full run

**Files:**
- Modify: `README.md`, `extension/README.md`
- Modify: `docs/superpowers/specs/2026-09-23-clippings-design.md` (§11.2), `docs/superpowers/specs/2026-12-25-todo-actions-design.md`

- [ ] **Step 1: Document the feature in both READMEs, identically**

Add one bullet at the end of the `## Features` list:

```markdown
- **Actions on a todo**: insert a tagged comment at the cursor, copy, edit or remove a todo from the tree, and export one as GitHub issue markdown.
```

Add this section between `## Features` and `## Coming from Todo Tree`:

```markdown
## Todo actions

- **Clippings: Insert TODO** (`Ctrl+K T`, `Cmd+K T` on macOS) asks for a tag and inserts a comment in the file's own comment syntax, such as `// TODO ` or `<!-- TODO  -->`, with the cursor ready for the text. `clippings.actions.insertFormat` sets what goes inside the comment.
- Right-click a todo in the tree for **Copy TODO**, **Edit TODO...** and **Remove TODO**. Edit changes the tag and the text of the first line; Remove deletes the comment and, when it had a line to itself, the line. A file that was saved before the action is saved again after it; a file with unsaved changes is left unsaved. If the file changed since it was scanned, Clippings changes nothing and says so.
- **Export as GitHub Issue Markdown**, on a todo in the tree or from the command palette for the todo under the cursor, opens a markdown document with an issue title and body: the file and line, a permalink when the file is committed and the workspace is trusted, and the surrounding code. If the repository has issue templates in `.github/ISSUE_TEMPLATE`, Clippings offers them and fills the todo in: at a `<!-- clippings -->` line in a markdown template, or in the first text area of an issue form. Clippings never talks to GitHub; paste the result into a new issue.

| Setting | Default | Meaning |
|---|---|---|
| `clippings.actions.insertFormat` | `${tag} ` | the text Insert TODO puts inside the comment |
| `clippings.actions.issueTitleFormat` | `${tag}: ${after}` | the issue title |
| `clippings.actions.issueContextLines` | `3` | lines of code shown around the todo, 0 to 20 |
| `clippings.actions.issueDestination` | `document` | `document`, `clipboard`, or `document and clipboard` |
| `clippings.actions.issueTemplates` | `ask` | `never` skips the template choice |
```

Run: `cmp README.md extension/README.md`
Expected: no output.

- [ ] **Step 2: Record the feature and the rulings in the specs**

In the base spec §11.2, under "New behaviour", add: `- **Todo actions**: insert, copy, edit, remove and export as GitHub issue markdown (`2026-12-25-todo-actions-design.md`).` In the todo actions spec: set `Status: implemented.`, add `template: string or null` to `Issue` in §3.2, and add a section `## 8. Plan rulings` holding the twenty rulings from this plan, one line each.

- [ ] **Step 3: Run everything**

Run:

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
INSTA_UPDATE=no cargo test --all --locked
pnpm -C extension test
cmp README.md extension/README.md
```

Expected: every command exits 0; `git status` shows no changed snapshot under `crates/clippings-core/tests/snapshots/`.

- [ ] **Step 4: Check the spec's performance claims by reading the diff**

Run: `git diff main --stat -- crates/clippings-core/src/index.rs crates/clippings-core/src/walker.rs crates/clippings-core/src/scanner.rs crates/clippings-core/src/view/delta.rs crates/clippings-core/src/view/shape.rs crates/clippings-core/src/view/place.rs`
Expected: no output (scan, index and view-diff paths untouched, spec §5).

- [ ] **Step 5: Commit**

```bash
git add README.md extension/README.md docs/superpowers/specs
git commit -m "docs: todo actions in the READMEs, with the plan's rulings in the spec"
```
