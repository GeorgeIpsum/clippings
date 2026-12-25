# Problems Panel Entries Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let each todo appear as a diagnostic (Problems panel, squiggle under the tag, F8), with a severity per tag, off by default, built and published by the server.

**Architecture:** A new pure module `crates/clippings-core/src/problems.rs` turns `Todo`s into LSP diagnostics. The server publishes them with the standard `textDocument/publishDiagnostics` notification from two places: the existing per-document decoration pass (open documents, following the buffer) and a new coalesced workspace pass over the index's disk results (unopened files, capped at 5,000). `vscode-languageclient` turns the notifications into Problems entries by itself, so the extension changes only its manifest, its type mirror, its importer key list and its tests.

**Tech Stack:** Rust (serde, lsp-server, crossbeam-channel; tests with tempfile, dunce), TypeScript (vscode-languageclient 10.1.1, mocha, @vscode/test-cli), pnpm 10.27.0.

**Spec:** `docs/superpowers/specs/2026-12-25-problems-panel-design.md` ("the spec"). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` ("the main spec"). Read the spec in full before any task.

## Global Constraints

- The main spec's non-goal "no new features beyond todo-tree" is lifted for this work. The spec's own non-goals stand: no quick fixes, no diagnostic tags, no message format setting, no cap setting, no pull diagnostics, no command, menu or keybinding.
- This plan does not change `PROTOCOL_VERSION` in `crates/clippings-core/src/lib.rs` or `extension/src/protocol.ts`, and adds no `clippings/*` message. On `main` at `cedca59` the constant is `1`; in the roadmap's order the detection plan has already set it to `2`. Either way, leave it as you find it.
- Exact values: setting key `clippings.general.problems`, values `none` (default), `open files`, `workspace`; attribute `problemSeverity`, values `error`, `warning`, `information`, `hint`, `none`, built-in default `information`; diagnostic `source` is `Clippings`; the cap is 5,000 diagnostics for unopened files; LSP severities are error 1, warning 2, information 3, hint 4.
- Exact warning texts: `Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)` (entries joined with `, `) and `Problems panel: showing only the first 5000 todos in unopened files`. The cap warning is one constant string with no count in it: the extension's `OnceNotice` (`extension/src/status/presentation.ts`) shows a warning again whenever the joined warning text changes, so a running total would raise a new toast on every index change in a workspace over the cap.
- The defaults of `customHighlight` and `defaultHighlight` do not change. `defaults_match_todo_tree` in `settings.rs` must still pass untouched.
- `crates/clippings-core/src/settings.rs` and `protocol.rs` are mirrored by hand in `extension/src/protocol.ts`. A task that changes a mirrored Rust type changes the mirror in the same commit. `protocol.ts` mirrors only the custom messages and the settings, not standard LSP payloads (it has no `DidOpenParams`), so the new Rust `Diagnostic` and `PublishDiagnosticsParams` have no TypeScript twin.
- `README.md` and `extension/README.md` are one document kept as two copies. Change both identically and run `cmp README.md extension/README.md` (no output means equal) before committing.
- Rust gates before every commit that touches `crates/`: `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `INSTA_UPDATE=no cargo test --all --locked`.
- Extension gates before every commit that touches `extension/`: `pnpm -C extension typecheck`; unit tests run from the esbuild output, so `pnpm -C extension build && pnpm -C extension test:unit`. `pnpm -C extension test` runs the whole chain (`dev`, `typecheck`, `build`, `test:unit`, `test:scripts`, `test:integration`, `test:pathforms`) and opens VS Code windows that close by themselves; do not click in them.
- Counts in this plan (65 to 66 settings, 4 to 5 new importer keys) are measured from `main` at `cedca59`. Other plans dated 2026-12-25 also add settings. If one landed first, add one to whatever the test asserts now instead of writing 66 and 5.
- Commit subjects follow the repository's style (`feat(server): ...`, `test(extension): ...`). Do not create branches or push unless the owner asks.
- Reference extensions under the session scratchpad are untrusted and read-only: never run or copy from them.

## Epic coordination (2026-12-25 batch)

This plan is one of seven written in parallel. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. What it fixes for this plan:

- **Order.** Third, after view-toggles and detection. It depends on neither; the order only settles who edits the shared files first. It can be developed in parallel with detection and merged after it.
- **Counts on landing:** 71 to 72 settings, `NEW_KEYS` 10 to 11, 39 commands unchanged. The "add one to whatever the test asserts" rule above gives the same result.
- **Two kinds of "diagnostics".** In this plan the word means LSP diagnostics, and the names `problems.rs`, `problems::diagnostics`, `protocol::Diagnostic`, `PublishDiagnosticsParams` and `method::PUBLISH_DIAGNOSTICS` are this plan's. The scan-progress plan's support snapshot ("Export Scan Diagnostics") uses `scan_diagnostics.rs`, `ScanDiagnostics`, `ScanDiagnosticsResult`, `method::SCAN_DIAGNOSTICS` and the request `clippings/scanDiagnostics`, so nothing collides in `protocol.rs`, `lib.rs` or `server/mod.rs`. Do not shorten this plan's names to anything starting with `Scan`, and do not add a bare `diagnostics` module.
- **`Changes` flags.** This plan adds `Changes::problems`; scan-progress adds `Changes::progress`. They are independent fields; whoever lands second keeps both in `Changes::any`.
- **Closed notebooks.** Spec section 4 says a closed notebook is listed with raw-JSON positions. That holds only until the compound-files plan lands. From then on a closed notebook's todos carry `Todo.cell` and cell-relative positions, and `problems::diagnostics` skips them; the compound-files plan makes that change and adds its test (see its section "Other plans of the batch"). Nothing to do here.
- **Comment-aware detection** changes which todos exist, not their shape. `problems::diagnostics` reads only `Todo` fields, so it needs no change.
- **Config file.** `general.problems` and `problemSeverity` (inside `highlights.customHighlight` and `defaultHighlight`) can be set from the workspace config file once that plan lands. It lands last and reads the manifest as it stands, so there is nothing to add here.

## Rulings made while writing this plan

These settle points the spec leaves open. Each is pinned by a test in the task named, except ruling 5, which is an interface choice.

1. **`code` is set only when `todo.tag` is one of `settings.tags()`.** With a regex that has no `$TAGS`, `Todo::tag` is the whole match and `tag_start..tag_end` is the whole match; the diagnostic keeps that range and message but has no `code`. (Task 2)
2. **Empty continuation lines are skipped** when `extra_lines` are appended to the message. (Task 2)
3. **The document pass takes over an equal entry without publishing.** If `problems[uri]` exists with the same fingerprint but `from_document: false` (a file listed from disk that was just opened unchanged), the pass sets `from_document: true` and sends nothing. Without this the next workspace pass would clear the file. (Task 4)
4. **The document pass never clears a disk entry for a document that is not admitted.** For a non-admitted document it clears only an entry with `from_document: true`. A user who removes `file` from `general.schemes` keeps disk diagnostics for a file they open. (Task 4)
5. **`Index` gains one read accessor, `disk_entries`.** The spec's decision 15 keeps revision counters out of the index; a plain iterator does not conflict with it. (Task 4)
6. **`schedule_view` arms the workspace pass.** `didClose` and `recover` already call `schedule_view`, so they get no call of their own. **`recover` also holds unopened files until its walk lands.** `recover` empties the index and starts a walk that refills it later, so a pass run in between would clear every unopened file and then publish them all again. `recover` sets `problems_hold`; the current generation's `Work::Walk` clears it. While it is set and the scope is `workspace`, the pass leaves every `from_document: false` entry as it is and does not read the disk index. (Task 4)
7. **The cap counts diagnostics, not todos.** A todo whose severity is `none` takes no room under the cap. The pass stops at the first file that does not fit and builds nothing after it, so no total is computed and the warning text never changes while the cap is cutting. (Task 4)
8. **The stdio wire test builds its own two-line workspace**, like the other tests in `crates/clippings/tests/lsp.rs`. The fixture builder lives in `crates/clippings-core/tests/support` and is not reachable from that crate. (Task 5)
9. **The perf check measures the public functions** (`diagnostics`, `fingerprint`, `file_uri`) that make up an unchanged pass, because `tests/perf.rs` is an integration test and cannot call private `Server` methods. (Task 5)
10. **A todo whose tag is not one of `settings.tags()` takes its message from `after`, then the tag, then `before`.** This is the whole-match case of ruling 1 and it changes spec 2.4's order for that case only. With `regex.regex = "NOTE.*"` on `// NOTE check this`, `after` is empty and `before` is `//`, so the spec's first order would make the message `//`; the whole match, `NOTE check this`, is the useful text. A todo with a configured tag keeps the order after, before, tag. Both orders end at `TODO`. (Task 2)
11. **The workspace pass has a test-only panic seam.** `tests::maybe_panic("problems pass")` under `#[cfg(test)]` at the top of the pass's computation, the same seam `scan_document` uses, so the `catch_unwind` branch has a test. (Task 4)

## Review Focus

Inputs the spec implies but does not list a test for. Each has a test in the task that owns the code.

1. **A file listed from disk is opened without changes.** It must stay listed once, and still be listed after the next workspace pass. Test `opening_a_file_already_listed_from_disk_keeps_one_entry` (Task 4).
2. **The workspace is opened through a symlink or an 8.3 short path.** An open file must be listed under one URI, not once for the buffer and once for the disk path. Test `lists an open file once in the Problems panel` in `src/test/pathforms/pathforms.test.ts` (Task 7).
3. **A severity is changed while `workspace` scope is on.** Unopened files must be republished or cleared at once, without a rescan. Test `a_severity_change_republishes_unopened_files_without_a_rescan` (Task 4).
4. **Two open documents share one path (notebook cells), and one closes.** The disk result must stay out until the last one closes. Test `two_documents_on_one_path_keep_the_disk_result_out_until_both_close` (Task 4).
5. **`regex.regex` has no `$TAGS`, or a todo has no tag.** The diagnostic must still have a one-line range, a useful message (the whole match, not the comment marker left of it; ruling 10) and no `code`. Tests `a_regex_without_tags_gives_a_range_and_no_code` and `an_untagged_todo_is_cut_at_the_end_of_its_line` (Task 2).

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `crates/clippings-core/src/settings.rs` | modify | `problemSeverity`, `ProblemsScope`, `General::problems`, `Changes::problems` |
| `extension/src/protocol.ts` | modify | mirror of the three settings additions |
| `crates/clippings-core/src/protocol.rs` | modify | `PUBLISH_DIAGNOSTICS`, `Diagnostic`, `PublishDiagnosticsParams` |
| `crates/clippings-core/src/problems.rs` | create | pure: severity, diagnostics, fingerprint, warnings |
| `crates/clippings-core/src/lib.rs` | modify | `pub mod problems;` |
| `crates/clippings-core/src/index.rs` | modify | `Index::disk_entries` |
| `crates/clippings-core/src/server/mod.rs` | modify | state, document pass, workspace pass, status warnings |
| `crates/clippings-core/src/server/tests.rs` | modify | scheduler tests for both passes |
| `crates/clippings/tests/lsp.rs` | modify | wire shape over stdio |
| `crates/clippings-core/tests/perf.rs` | modify | the 10 ms target |
| `extension/package.json` | modify | the setting and both `problemSeverity` schemas |
| `extension/src/importer/keys.ts` | modify | `general.problems` is a new key |
| `extension/src/test/unit/{manifest,importer,protocol}.test.ts` | modify | counts, enums, wire fields |
| `extension/src/test/integration/problems.test.ts` | create | end to end through `vscode.languages.getDiagnostics` |
| `extension/src/test/pathforms/pathforms.test.ts` | modify | one URI per open file |
| `README.md`, `extension/README.md` | modify | the feature, identically |

---

### Task 1: Settings model and its TypeScript mirror

**Files:**
- Modify: `crates/clippings-core/src/settings.rs`
- Modify: `extension/src/protocol.ts`
- Test: `crates/clippings-core/src/settings.rs` (its `mod tests`)

**Interfaces:**
- Produces (Rust):
  - `Attributes::problem_severity: Option<String>` (wire name `problemSeverity`, from the struct's `rename_all = "camelCase"`)
  - `pub enum ProblemsScope { None, OpenFiles, Workspace }` deriving `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default`, serde names `none`, `open files`, `workspace`, `#[default]` on `None`
  - `General::problems: ProblemsScope`, placed after `show_activity_bar_badge`, default `ProblemsScope::None`
  - `Changes::problems: bool`, included in `Changes::any`
- Produces (TypeScript): `Attributes.problemSeverity?: string`, `export type ProblemsScope = 'none' | 'open files' | 'workspace'`, `General.problems: ProblemsScope`

- [ ] **Step 1: Write the failing tests** in `settings.rs`'s `mod tests`

```rust
#[test]
fn problems_settings_deserialize_from_the_client_shape() {
    let s: Settings = serde_json::from_str(
        r#"{"general":{"problems":"open files"},
            "highlights":{"customHighlight":{"TODO":{"problemSeverity":"warning"}},
                          "defaultHighlight":{"problemSeverity":"fatal"}}}"#,
    )
    .unwrap();
    assert_eq!(s.general.problems, ProblemsScope::OpenFiles);
    assert_eq!(s.custom("TODO").unwrap().problem_severity.as_deref(), Some("warning"));
    // A loose string: a misspelt value is kept, and reported later as a warning.
    assert_eq!(s.highlights.default_highlight.problem_severity.as_deref(), Some("fatal"));

    let d = Settings::default();
    assert_eq!(d.general.problems, ProblemsScope::None);
    assert_eq!(d.highlights.default_highlight.problem_severity, None);
    assert!(d.highlights.custom_highlight.values().all(|a| a.problem_severity.is_none()));

    let workspace: Settings = serde_json::from_str(r#"{"general":{"problems":"workspace"}}"#).unwrap();
    assert_eq!(workspace.general.problems, ProblemsScope::Workspace);
    assert!(serde_json::from_str::<Settings>(r#"{"general":{"problems":"everything"}}"#).is_err());
    assert!(serde_json::from_str::<Settings>(
        r#"{"highlights":{"customHighlight":{"TODO":{"problemSeverity":3}}}}"#
    )
    .is_err());
}

#[test]
fn problems_change_classification() {
    let base = Settings::default();
    let mut s = base.clone();
    s.general.problems = ProblemsScope::Workspace;
    let c = s.changes_from(&base);
    assert!(c.problems && c.any());
    assert!(!c.rescan && !c.styles && !c.view && !c.status && !c.timers);

    let mut s = base.clone();
    s.highlights.custom_highlight.get_mut("BUG").unwrap().problem_severity = Some("error".into());
    let c = s.changes_from(&base);
    assert!(!c.problems && c.styles && c.view && !c.rescan);

    let mut s = base.clone();
    s.highlights.default_highlight.problem_severity = Some("hint".into());
    let c = s.changes_from(&base);
    assert!(!c.problems && c.styles && c.view && !c.rescan);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --lib settings::tests::problems`
Expected: does not compile, `ProblemsScope` and `problem_severity` not found.

- [ ] **Step 3: Add the fields, the enum and the flag in `settings.rs`**

`Changes::problems` is set in `changes_from` by `old.general.problems != self.general.problems` and by nothing else. `styles` and `view` need no edit: both already compare `highlights` or its two highlight maps.

- [ ] **Step 4: Run the settings tests**

Run: `cargo test -p clippings-core --lib settings::tests`
Expected: 7 passed, including `defaults_match_todo_tree` and `change_classification` unchanged.

- [ ] **Step 5: Mirror in `extension/src/protocol.ts`**

Add `problemSeverity?: string;` after `hideFromActivityBar` in `Attributes`, the `ProblemsScope` type next to `StatusBarMode`, and `problems: ProblemsScope;` after `showActivityBarBadge` in `General`.

Run: `pnpm -C extension typecheck`
Expected: exits 0. (`config/configuration.ts` builds `General` with `group<General>(...)`, a cast, so no object literal needs the new field.)

- [ ] **Step 6: Run the Rust gates and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked
git add crates/clippings-core/src/settings.rs extension/src/protocol.ts
git commit -m "feat(settings): general.problems and the problemSeverity attribute"
```

---

### Task 2: Wire types and the pure `problems` module

**Files:**
- Modify: `crates/clippings-core/src/protocol.rs`
- Create: `crates/clippings-core/src/problems.rs`
- Modify: `crates/clippings-core/src/lib.rs` (add `pub mod problems;` between `position` and `protocol`)
- Test: both files' own `mod tests`

**Interfaces:**
- Consumes: Task 1's `Attributes::problem_severity`; `Settings::key_of`, `Settings::custom`, `Settings::tags`; `model::Todo`; `position::{Position, Range}`.
- Produces in `protocol.rs`:
  - `method::PUBLISH_DIAGNOSTICS: &str = "textDocument/publishDiagnostics"`
  - `pub struct Diagnostic { pub range: Range, pub severity: u8, pub code: Option<String>, pub source: String, pub message: String }` deriving `Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize`; `code` has `#[serde(default, skip_serializing_if = "Option::is_none")]`
  - `pub struct PublishDiagnosticsParams { pub uri: String, pub version: Option<i32>, pub diagnostics: Vec<Diagnostic> }` deriving `Clone, Debug, PartialEq, Serialize, Deserialize`; `version` has the same serde attribute
- Produces in `problems.rs`:
  - `pub const SOURCE: &str = "Clippings";`
  - `pub const WORKSPACE_CAP: usize = 5000;`
  - `pub enum Severity { Error = 1, Warning = 2, Information = 3, Hint = 4 }` deriving `Clone, Copy, Debug, PartialEq, Eq`
  - `pub fn severity(settings: &Settings, tag: &str) -> Option<Severity>`
  - `pub fn diagnostics(todos: &[Todo], settings: &Settings) -> Vec<Diagnostic>`
  - `pub fn fingerprint(diagnostics: &[Diagnostic]) -> u64`
  - `pub fn severity_warnings(settings: &Settings) -> Vec<String>`
  - `pub fn cap_warning() -> String`: the constant text from Global Constraints, built from `WORKSPACE_CAP`; it takes no total on purpose

- [ ] **Step 1: Write the failing protocol test** in `protocol.rs`'s `mod tests`

```rust
#[test]
fn publish_diagnostics_omits_absent_fields() {
    let r = Range { start: Position { line: 1, character: 3 }, end: Position { line: 1, character: 7 } };
    let d = |code: Option<&str>| Diagnostic {
        range: r, severity: 3, code: code.map(String::from),
        source: "Clippings".into(), message: "fix".into(),
    };
    let v = serde_json::to_value(PublishDiagnosticsParams {
        uri: "file:///w/a.ts".into(), version: None, diagnostics: vec![d(None)],
    }).unwrap();
    assert_eq!(v, serde_json::json!({ "uri": "file:///w/a.ts", "diagnostics": [{
        "range": { "start": { "line": 1, "character": 3 }, "end": { "line": 1, "character": 7 } },
        "severity": 3, "source": "Clippings", "message": "fix" }] }));
    let v = serde_json::to_value(PublishDiagnosticsParams {
        uri: "file:///w/a.ts".into(), version: Some(4), diagnostics: vec![d(Some("TODO"))],
    }).unwrap();
    assert_eq!(v["version"], 4);
    assert_eq!(v["diagnostics"][0]["code"], "TODO");
    assert_eq!(method::PUBLISH_DIAGNOSTICS, "textDocument/publishDiagnostics");
}
```

- [ ] **Step 2: Write the failing `problems.rs` tests**

Create `problems.rs` with only its `mod tests`. Use two helpers: `fn settings(f: impl FnOnce(&mut Settings)) -> Settings` (as in `styles.rs`'s tests) and `fn scan(s: &Settings, text: &str) -> Vec<Todo>` built from `pattern::build(&s.core())` and `scanner::scan_text(&p, text.as_bytes(), "a.ts")`, so ranges come from the real scanner. `sev(s, name)` below sets `customHighlight[name].problemSeverity`.

| Test | Setup | Assertions |
|---|---|---|
| `severity_resolves_custom_then_default_then_information` | defaults; then `defaultHighlight.problemSeverity = "hint"`; then also `customHighlight.BUG = "error"` | `severity(&s, "TODO")` is `Some(Information)`, then `Some(Hint)`; `severity(&s, "BUG")` is `Some(Error)` while `TODO` stays `Some(Hint)`; `Severity::Warning as u8 == 2` |
| `severity_uses_the_group_key` | `tagGroups = { "FIX": ["FIXME", "BUG"] }`, `customHighlight.FIX = "warning"`, `customHighlight.BUG = "error"` | `severity(&s, "BUG")` and `severity(&s, "FIXME")` are `Some(Warning)`; `severity(&s, "TODO")` is `Some(Information)` |
| `severity_none_drops_the_todo` | `customHighlight["[x]"] = "none"`, text `- [ ] open\n- [x] done\n` | `severity(&s, "[x]") == None`; `diagnostics` has one entry, `code == Some("[ ]")` |
| `an_invalid_severity_falls_through_and_is_reported` | `customHighlight.TODO = "fatal"`, `defaultHighlight = "warning"`; then `defaultHighlight = "Error"` too | `severity(&s, "TODO") == Some(Warning)`, then `Some(Information)` (values are case-sensitive); `severity_warnings` is `["Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)"]`, then `["Invalid problem severity: defaultHighlight.problemSeverity (Error), customHighlight.TODO.problemSeverity (fatal)"]`; `severity_warnings(&Settings::default())` is empty |
| `a_tagged_todo_becomes_a_diagnostic_on_its_tag` | defaults, text `let x = 1; // TODO fix the retry loop\n` | one diagnostic: range `(0,14)..(0,18)`, `severity == 3`, `source == "Clippings"`, `code == Some("TODO")`, `message == "fix the retry loop"` |
| `the_message_falls_back_to_before_then_tag_then_todo` | hand-built `Todo`s (copy the `todo` helper shape from `index.rs`'s tests) | With `tag == "FIXME"` (a configured tag): `after` empty and `before == "left"` gives `"left"`; both empty gives `"FIXME"`. With `tag == "NOTE x"` (not in `settings.tags()`), `after` empty and `before == "//"`: `"NOTE x"` (ruling 10); the same todo with `after == "y"` gives `"y"`. With `tag`, `after` and `before` all empty: `"TODO"`; with only `before == "left"`: `"left"` |
| `continuation_lines_are_appended_on_their_own_lines` | `regex.regex = r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*"` (the regex of `multi_line_match_has_extra_lines` in `scanner.rs`) and `regex.enableMultiLine` left `false`, text `// TODO first line\n//   second line\n//   third line\n`. The default regex ends at the tag, so it never yields `extra_lines`; and with `enableMultiLine` true this regex's `.*` would swallow the rest of the file | `message == "first line\nsecond line\nthird line"`; range is still the tag on line 0. A hand-built todo with an empty `ExtraLine::text` adds no blank line |
| `an_untagged_todo_is_cut_at_the_end_of_its_line` | hand-built `Todo`: `tag_start`/`tag_end` `None`, `tag` empty, `start (2,4)`, `end (3,9)`, `text_end (2,20)`, `after == "x"` | range `(2,4)..(2,20)`; `code == None`. With `end (2,10)` the range is `(2,4)..(2,10)` |
| `a_regex_without_tags_gives_a_range_and_no_code` | `regex.regex = "NOTE.*"`, text `// NOTE check this\n` | one diagnostic; range `(0,3)..(0,18)`; `code == None`; `message == "NOTE check this"` (ruling 10: the tag is the whole match, `after` is empty and `before` is `//`) |
| `fingerprints_are_equal_for_equal_lists_only` | two scans of the same text; a third of text with one word changed; a fourth with a blank line inserted above | first two fingerprints equal; third and fourth each differ from the first |
| `the_cap_warning_is_one_constant_text` | none | `cap_warning() == "Problems panel: showing only the first 5000 todos in unopened files"`; `WORKSPACE_CAP == 5000` |

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p clippings-core --lib problems::tests`
Expected: does not compile, the functions and types are not defined. (The filter is `problems::tests`, not `problems`: the shorter one also matches Task 1's two `settings::tests::problems_*` tests.)

- [ ] **Step 4: Implement the wire types in `protocol.rs` and the module in `problems.rs`**

Decisions the signatures leave open:
- `severity`: parse a string with a private `fn parse(v: &str) -> Option<Option<Severity>>` (outer `None` means "not one of the five values"). Look up `settings.custom(settings.key_of(tag))`, then `highlights.default_highlight`, taking the first level whose value parses; otherwise `Some(Severity::Information)`. `styles::Resolver::attr` is private and does not skip invalid values, so do not reuse it.
- `diagnostics`: range is `tag_start..tag_end` when both are `Some`, else `start..min(end, text_end)`. `code` per ruling 1. Message per spec 2.4 and rulings 2 and 10: one check, "is `todo.tag` one of `settings.tags()`", decides both `code` and the fallback order. Output order is input order.
- `fingerprint`: `std::collections::hash_map::DefaultHasher::new()` over the slice (`Diagnostic` derives `Hash`). It is only compared within one process.
- `severity_warnings`: same shape as `styles::colour_warnings`: check `defaultHighlight` first, then `customHighlight` in key order; return one string or none.

- [ ] **Step 5: Run the tests**

Run: `cargo test -p clippings-core --lib problems::tests && cargo test -p clippings-core --lib protocol::tests`
Expected: 11 passed in `problems::tests`; 3 passed in `protocol::tests`.

- [ ] **Step 6: Run the Rust gates and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked
git add crates/clippings-core/src/protocol.rs crates/clippings-core/src/problems.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): build LSP diagnostics from todos"
```

---

### Task 3: Document pass (open documents)

**Files:**
- Modify: `crates/clippings-core/src/server/mod.rs`
- Test: `crates/clippings-core/src/server/tests.rs`

**Interfaces:**
- Consumes: `problems::{diagnostics, fingerprint, severity_warnings}`, `protocol::{Diagnostic, PublishDiagnosticsParams, method::PUBLISH_DIAGNOSTICS}`, `settings::ProblemsScope`, `Changes::problems`.
- Produces in `server/mod.rs`:
  - `struct Published { fingerprint: u64, from_document: bool }` (private, `Clone, Copy, Debug, PartialEq, Eq`)
  - `Server::problems: BTreeMap<String, Published>`, keyed by the URI string last published; starts empty
  - `fn publish(&self, uri: &str, version: Option<i32>, diagnostics: Vec<Diagnostic>)`, the one place that sends `PUBLISH_DIAGNOSTICS`
- Produces in `server/tests.rs`, used by Task 4:
  - `fn published_raw(rx: &Receiver<Message>) -> Vec<Value>`: drains `rx` and returns, oldest first, the `params` of every `textDocument/publishDiagnostics`. This is the only helper that reads the channel
  - `fn summary(raw: &[Value]) -> Vec<(String, Option<i64>, Vec<String>)>`: `(uri, version, messages)` per entry; `version` is `None` when the JSON has no `version` key
  - `fn published(rx: &Receiver<Message>) -> Vec<(String, Option<i64>, Vec<String>)>`: `summary(&published_raw(rx))`. A test that also checks `severity`, `code`, `source` or `range` calls `published_raw` once, keeps the vector, and asserts on `summary(&raw)` and on `raw[i]["diagnostics"][j]`; it does not call `published` as well, because the channel is already drained
  - `fn configure(s: &mut Server, settings: Value, now: Instant)`: sends `method::CONFIGURE`

- [ ] **Step 1: Write the failing tests** in `server/tests.rs`

All use `workspace()`, `server(&root, settings, Arc::new(NativeFs))`, `open(...)` and `notification(...)` already in the file, with `"highlights": { "highlightDelay": 0 }` so the decoration timer is due at `now`. `OPEN` below is `{ "general": { "problems": "open files" }, "highlights": { "highlightDelay": 0 } }`. `change(v, text)` is a full-text `DID_CHANGE` to version `v`, written as in `a_panicking_scan_keeps_the_documents_previous_state`.

| Test | Steps | Assertions |
|---|---|---|
| `with_problems_off_nothing_is_published` | default scope; open `open.ts` with `// TODO one\n`; `s.tick(now)` | `published(&rx)` is empty; `s.problems.is_empty()` |
| `opening_a_document_publishes_its_diagnostics_with_its_version` | `OPEN`; open with `// TODO one\n// FIXME two\n`; `s.tick(now)` | `let raw = published_raw(&rx)`; `summary(&raw) == [(uri, Some(1), ["one", "two"])]`; `raw[0]["diagnostics"][0]` has `severity == 3`, `source == "Clippings"`, `code == "TODO"`, `range == {start:{line:0,character:3}, end:{line:0,character:7}}`. `s.problems[&uri].from_document` |
| `an_edit_that_leaves_the_todos_alone_publishes_nothing` | as above, drain; `change(2, "// TODO one\n// FIXME two\nlet x = 1;\n")`, tick; `change(3, "// TODO three\n")`, tick; `change(4, "let x;\n")`, tick | after v2: empty. After v3: `[(uri, Some(3), ["three"])]`. After v4: `[(uri, Some(4), [])]` and `!s.problems.contains_key(&uri)`. A further `change(5, "let y;\n")` publishes nothing |
| `diagnostics_do_not_depend_on_highlights_enabled` | `OPEN` plus `"enabled": false`; open; tick | one publish with message `one` |
| `a_document_that_is_not_admitted_gets_no_diagnostics` | `OPEN` plus `"filtering": { "excludeGlobs": ["src/**"] }`; open `src/open.ts`; tick | `published(&rx)` is empty |
| `turning_problems_on_publishes_for_documents_already_open` | default scope; open; tick; drain; `configure(&mut s, OPEN, now)`; `s.tick(now)` | `[(uri, Some(1), ["one"])]` |
| `a_panicking_document_keeps_its_diagnostics` | `OPEN`; open `bad.ts`; tick; drain; note `s.problems[&bad]`; set `PANIC_ON`; `change(2, "// TODO two\n")`; `s.tick(now + BUFFER_DELAY)`; clear `PANIC_ON` | `published(&rx)` is empty; `s.problems[&bad]` equals the noted value |
| `an_invalid_problem_severity_is_a_status_warning` | `OPEN` plus `"customHighlight": { "TODO": { "problemSeverity": "fatal" } }`; `s.send_status()`; open; tick | `s.last_status` warnings contain `Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)`; `published_raw(&rx)[0]["diagnostics"][0]["severity"] == 3` |
| `diagnostics_follow_edits_without_auto_refresh` | `OPEN` plus `"tree": { "autoRefresh": false }`; open with `// TODO one\n`; `s.tick(now)`; `change(2, "// TODO two\n")`; `s.tick(now)` | `published(&rx) == [(uri, Some(1), ["one"]), (uri, Some(2), ["two"])]`. In this mode the buffer never enters the index, so only the document pass can produce these |
| `current_file_mode_lists_every_open_document` | `OPEN` plus `"tree": { "scanMode": "current file" }`; open `open.ts` with `// TODO one\n` and `other.ts` with `// FIXME two\n`; send no `clippings/activeEditor`; `s.tick(now)` | `published(&rx)`, sorted by URI, is `[(open, Some(1), ["one"]), (other, Some(1), ["two"])]`: neither document is the active one, and both are listed |

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: does not compile, `s.problems` and `published` not found. After adding the helpers and an empty `problems` field, the eight tests that expect a publish fail (empty lists, or a missing `s.problems` entry); the two that expect none (`with_problems_off_nothing_is_published`, `a_document_that_is_not_admitted_gets_no_diagnostics`) pass already.

- [ ] **Step 3: Add the state and `publish`**

Add `problems` to `Server` and to `Server::new`. `publish` wraps `send_notification(method::PUBLISH_DIAGNOSTICS, PublishDiagnosticsParams { .. })`.

- [ ] **Step 4: Extend `send_decorations`**

Inside the existing `guarded` closure, after `ranges` is computed, also compute `diags: Option<Vec<Diagnostic>>`: `None` when `self.settings.general.problems == ProblemsScope::None`; otherwise `diagnostics(todos, &self.settings)` for an admitted document and an empty vector for one that is not. Use the same `todos` the decorations use (`fresh` or `doc.todos`), so there is one scan. Return it in the closure's tuple; the early `return` on a panic then keeps `self.problems` untouched.

After the decorations are sent, apply `diags` with this table. `entry` is `self.problems.get(doc_uri)`.

| `diags` | Document | `entry` | Action |
|---|---|---|---|
| `None` | any | any | nothing |
| non-empty | admitted | absent, or fingerprint differs | `publish(uri, Some(version), list)`; record `{ fingerprint, from_document: true }` |
| non-empty | admitted | same fingerprint | set `from_document: true`; send nothing (ruling 3) |
| empty | admitted | present | `publish(uri, Some(version), vec![])`; remove the entry |
| empty | not admitted | present with `from_document: true` | same as the row above |
| empty | not admitted | present with `from_document: false` | nothing (ruling 4) |
| empty | any | absent | nothing |

- [ ] **Step 5: Wire configuration and status**

In `configure`, when `changes.problems`: insert every `self.docs.uris()` into `decorations_due` at `now`. In `send_status`, extend `warnings` with `severity_warnings(&self.settings)` right after `colour_warnings`.

- [ ] **Step 6: Run the tests**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: all pass, the 10 new ones included; `decorations_reuse_the_buffer_scan_of_the_same_version` still passes (no second scan).

- [ ] **Step 7: Run the Rust gates and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked
git add crates/clippings-core/src/server/mod.rs crates/clippings-core/src/server/tests.rs
git commit -m "feat(server): publish diagnostics for open documents"
```

---

### Task 4: Workspace pass (unopened files, hand-over, cap)

**Files:**
- Modify: `crates/clippings-core/src/index.rs`
- Modify: `crates/clippings-core/src/server/mod.rs`
- Test: `crates/clippings-core/src/index.rs` (`mod tests`), `crates/clippings-core/src/server/tests.rs`

**Interfaces:**
- Consumes: Task 3's `Published`, `Server::problems`, `publish`, and the test helpers `published`, `published_raw`, `summary` and `configure`; the existing `tests::maybe_panic` and `PANIC_ON`; `problems::{diagnostics, fingerprint, cap_warning, WORKSPACE_CAP}`; `uri::file_uri`.
- Produces:
  - `Index::disk_entries(&self) -> impl Iterator<Item = (&Path, &[Todo])>`, in path order
  - `Server::problems_due: Option<Instant>`, part of `next_deadline`
  - `Server::problems_capped: bool`: true while the cap is cutting; starts `false`
  - `Server::problems_hold: bool`: true from `recover` until the current generation's walk result is handled (ruling 6); starts `false`
  - `fn schedule_problems(&mut self, now: Instant)`
  - `fn sync_problems(&mut self)`
  - test helper `fn settle(s: &mut Server)`: `s.tick(Instant::now() + Duration::from_secs(1))`, which runs every coalescing timer

- [ ] **Step 1: Write the failing index test**

```rust
#[test]
fn disk_entries_are_in_path_order() {
    let mut i = Index::new();
    i.set_disk("/r/b.ts".into(), vec![todo("b")]);
    i.set_disk("/r/a/z.ts".into(), vec![todo("z")]);
    i.set_buffer(buf("file:///r/c.ts", Some("/r/c.ts"), "buffer"));
    let got: Vec<(&Path, &str)> = i.disk_entries().map(|(p, t)| (p, t[0].after.as_str())).collect();
    assert_eq!(got, vec![(Path::new("/r/a/z.ts"), "z"), (Path::new("/r/b.ts"), "b")]);
}
```

Run: `cargo test -p clippings-core --lib index::tests::disk_entries_are_in_path_order`
Expected: does not compile. Add the accessor (the `disk` map is a `BTreeMap`, so iteration order is already path order) and run again: PASS.

- [ ] **Step 2: Write the failing server tests** in `server/tests.rs`

`WS` is `{ "general": { "problems": "workspace" }, "highlights": { "highlightDelay": 0 } }`. `walked(&mut s)` means: `s.full_rescan(); let w = next_walk(&s); s.handle_work(w, Instant::now()); settle(&mut s);`. The `workspace()` helper gives `b.ts` (`// FIXME beta`) and `src/a.ts` (`// TODO alpha`); `b` and `a` below are their `file_uri`s, and `b` sorts first. `many(path, n, muted)` builds a `FileResult` by scanning `n` lines of `// TODO item\n` followed by `muted` lines of `// FIXME item\n`.

| Test | Steps | Assertions |
|---|---|---|
| `a_walk_publishes_per_file_and_a_repeat_walk_publishes_nothing` | `WS`; `walked` | `published(&rx) == [(b, None, ["beta"]), (a, None, ["alpha"])]`; both entries have `from_document == false`. `walked` again: empty |
| `open_files_scope_ignores_the_index` | scope `open files`; `walked` | empty; `s.problems.is_empty()` |
| `closing_a_document_clears_it_in_open_files_scope` | scope `open files`; open `b` with `// FIXME edited\n`; `s.tick(now)`; drain; `DID_CLOSE`; `settle` | `[(b, None, [])]`; `s.problems.is_empty()` |
| `closing_a_document_hands_over_to_the_disk_result_in_workspace_scope` | `WS`; `walked`; drain; open `b` with `// FIXME edited\n`; `s.tick(now)`; `settle`; then `DID_CLOSE`; `settle` | after the open: exactly `[(b, Some(1), ["edited"])]`, nothing more from the `settle`. After the close: exactly `[(b, None, ["beta"])]`: one replacing message, no empty list, no second URI |
| `opening_a_file_already_listed_from_disk_keeps_one_entry` | `WS`; `walked`; drain; open `b` with `// FIXME beta\n`; `s.tick(now)`; `settle` | `published(&rx)` is empty; `s.problems[&b].from_document`; `s.problems.len() == 2` |
| `an_unsaved_buffer_without_todos_keeps_the_disk_result_out` | `WS`; `walked`; drain; open `b` with `let x;\n`; `s.tick(now)`; `settle` | `[(b, Some(1), [])]` once; `!s.problems.contains_key(&b)` after the `settle` |
| `two_documents_on_one_path_keep_the_disk_result_out_until_both_close` | `WS`; write `nb.ipynb` with `// TODO on disk\n`; `walked`; drain; open two cells `c1`, `c2` (URIs built as in `two_notebook_cells_with_todos_at_the_same_position_both_show` in `tests/server.rs`), text `# TODO in c1\n` and `# TODO in c2\n`; `s.tick(now)`; `settle`; drain; close `c1`; `settle`; close `c2`; `settle` | after closing `c1`: `[(c1, None, [])]` only, and no entry for `file_uri(nb.ipynb)`. After closing `c2`: `c2` cleared and `(file_uri(nb.ipynb), None, ["on disk"])` published |
| `a_deleted_file_is_cleared` | `WS`; `walked`; drain; remove `b.ts`; `events(&mut s, &[(&b_path, p::FILE_DELETED)])`; `settle` | `[(b, None, [])]`; `s.problems.len() == 1` |
| `a_severity_change_republishes_unopened_files_without_a_rescan` | `WS`; `walked`; drain; note `s.scan_generation`; `configure` `WS` plus `customHighlight.FIXME.problemSeverity = "none"`; `settle`; then `= "error"`; `settle` | first: `published(&rx) == [(b, None, [])]`. Second: `let raw = published_raw(&rx)`; `summary(&raw) == [(b, None, ["beta"])]` and `raw[0]["diagnostics"][0]["severity"] == 1`. `a` is never republished. `scan_generation` unchanged |
| `switching_to_none_clears_everything_and_stops_the_timer` | `WS`; `walked`; open `untitled:Untitled-1` with `// TODO loose\n`; `s.tick(now)`; `settle`; drain; `configure` with scope `none`; `settle` | the published URIs, as a set, are `{a, b, untitled:Untitled-1}`, each once with an empty list; `s.problems.is_empty()`. Then `s.schedule_view(now, false)` leaves `s.problems_due == None` |
| `the_cap_cuts_in_path_order_and_raises_the_warning` | `WS` plus `customHighlight.FIXME.problemSeverity = "none"`; `s.index.set_disk` for `root/a.ts` (`many(.., 3000, 600)`), `root/b.ts` (`many(.., 1500, 0)`), `root/c.ts` (`many(.., 1000, 0)`), `root/d.ts` (`many(.., 10, 0)`); open `root/open.ts` with 10 todos; `s.tick(now)`; drain; `s.schedule_view(now, false)`; `settle` | `let raw = published_raw(&rx)`: the URIs are `a.ts` then `b.ts` only, and `raw[0]["diagnostics"]` has 3000 entries. The 600 `FIXME` todos take no room (ruling 7): counted, `a.ts` and `b.ts` would make 5100 and `b.ts` would be cut. `c.ts` would pass 5000, so it and `d.ts` are left out. `s.problems_capped`; the last status warnings contain `Problems panel: showing only the first 5000 todos in unopened files`. Note `s.last_status` warnings as `w`. Then `set_disk(c.ts, vec![])` and `set_disk(b.ts, many(.., 2000, 0).todos)`, schedule, `settle`: only `b.ts` is published (`a.ts` and `b.ts` now fill the cap exactly, so `d.ts` is still left out), `s.problems_capped` is still true, `s.last_status` warnings equal `w`, and every `clippings/status` notification this step put in `rx` carries warnings equal to `w`. That is the no-new-toast check: the amount over the cap changed and the warning text did not. Collect those notifications from `rx` before calling `published_raw`, or use one drain that keeps both kinds. Do not assert that no `clippings/status` was sent at all: the status bar summary in it may change with the index. Then `set_disk(d.ts, vec![])`, schedule, `settle`: exactly 5000 fit, nothing is published, `!s.problems_capped` and the warning is gone from `s.last_status` |
| `recover_holds_unopened_files_until_the_walk_lands` | `WS`; `walked`; drain; note `let before = s.problems.clone()`; `s.recover(now)`; `settle`; then `let w = next_walk(&s); s.handle_work(w, Instant::now()); settle(&mut s)`. Separately: a server with the default scope, `s.recover(now)` | right after `recover`: `s.problems_due.is_some()` and `s.problems_hold`. After the first `settle` (the index is still empty): `published(&rx)` is empty and `s.problems == before`. After the walk result and the second `settle`: `!s.problems_hold`, `published(&rx)` is empty and `s.problems == before` (same fingerprints, so nothing is cleared and nothing is sent twice). With scope `none` and an empty map, `problems_due` stays `None` after `recover` |
| `a_document_that_is_not_admitted_leaves_the_disk_entry` | `WS` plus `"general": { "schemes": ["untitled"] }` (merged with the `problems` key); `walked`; drain; open `b` with `// FIXME edited\n`; `s.tick(now)`; `settle` | `published(&rx)` is empty; `s.problems[&b]` is still present with `from_document == false` (ruling 4: the `from_document: false` row of Task 3's table, and the workspace pass still wants the disk result because the document is not admitted) |
| `a_panicking_problems_pass_keeps_the_recorded_state` | `WS`; `walked`; drain; note `let before = s.problems.clone()`; `s.index.set_disk(b_path, vec![])`; set `PANIC_ON` to `"problems pass"`; `s.schedule_view(now, false)`; `settle`; clear `PANIC_ON`; then `s.schedule_view(now, false)`; `settle` | after the panicking pass: `published(&rx)` is empty and `s.problems == before`. After the next pass: `[(b, None, [])]` and `s.problems.len() == 1` |

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: does not compile (`problems_due`, `problems_capped`, `problems_hold`, `settle`). With the fields and helper stubbed, the walk test fails with an empty list.

- [ ] **Step 4: Add the timer**

`schedule_problems` sets `problems_due` to `min(existing, now + VIEW_DELAY)` only when `self.settings.general.problems != ProblemsScope::None || !self.problems.is_empty()`. Call it at the end of `schedule_view`, and from `configure` when `changes.problems`. Add `problems_due` to the array in `next_deadline`. In `tick`, after the `view_due` block (the last one), run:

```rust
if self.problems_due.is_some_and(|d| d <= now) {
    self.problems_due = None;
    self.sync_problems();
}
```

For ruling 6, set `self.problems_hold = true` in `recover`, before its `schedule_view`. In `handle_work`, in the `Work::Walk` arm after the generation check (so only the current generation's result counts, whether it is `Ok`, cancelled or `Err`), set `self.problems_hold = false` before that arm's `schedule_view`.

- [ ] **Step 5: Implement `sync_problems`**

Compute first, inside `catch_unwind(AssertUnwindSafe(..))`, without touching `self`; the closure's first statement is `#[cfg(test)] tests::maybe_panic("problems pass");` (ruling 11); send and record only after it returns `Ok`. On `Err`: `tracing::error!("problems pass panicked; keeping the published diagnostics")` and return.

The computation:

1. `open_paths`: the paths of every document in `self.docs` that is admitted and has a path.
2. `wanted`: in `ProblemsScope::None` it is empty, so everything recorded is cleared. Otherwise start with every `from_document` entry whose document is still in `self.docs` and admitted, unchanged.
3. In `ProblemsScope::Workspace` with `self.problems_hold` set: want every recorded `from_document: false` entry unchanged, do not read `self.index`, and leave the cap flag as it is (`cut = self.problems_capped`). This is ruling 6. The hold has no effect in the other two scopes, so switching to `open files` or `none` during a recovery still clears unopened files.
4. In `ProblemsScope::Workspace` without the hold, walk `self.index.disk_entries()`. Skip a path outside every `self.walked` root and a path in `open_paths`. For each remaining file build `diagnostics(todos, &self.settings)` and skip it when the list is empty. If `count + len <= WORKSPACE_CAP`, add `len` to `count` and want the file under `file_uri(path)` with its fingerprint. Otherwise set `cut = true` and stop the walk: no later file is built or wanted, and no total is computed (ruling 7).
5. `capped = cut`.

Then apply:

1. For each wanted disk URI whose recorded fingerprint differs or is absent: `publish(uri, None, list)` and record `{ fingerprint, from_document: false }`. A wanted disk URI recorded with `from_document: true` and an equal fingerprint is just re-marked `false`: that is the close hand-over with one message.
2. For each recorded URI not wanted: `publish(uri, None, vec![])` and remove it.
3. If `capped != self.problems_capped`, store it and call `self.send_status()`. When it turns true, also `tracing::info!` the path of the first file left out; the count stays out of the status.

In `send_status`, push `cap_warning()` when `self.problems_capped` is true. The text is constant, so while the cap keeps cutting, later passes neither resend the status for it nor change its warnings.

Keep only the lists that will be published; a file whose fingerprint is unchanged needs its fingerprint, not its diagnostics.

- [ ] **Step 6: Run the tests**

Run: `cargo test -p clippings-core --lib server::tests && cargo test -p clippings-core --lib index::tests`
Expected: all pass, the 14 new server tests and the index test included.

- [ ] **Step 7: Run the Rust gates and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked
git add crates/clippings-core/src/index.rs crates/clippings-core/src/server/mod.rs crates/clippings-core/src/server/tests.rs
git commit -m "feat(server): publish diagnostics for unopened files, capped at 5000"
```

---

### Task 5: Wire shape over stdio, and the performance target

**Files:**
- Modify: `crates/clippings/tests/lsp.rs`
- Modify: `crates/clippings-core/tests/perf.rs`

**Interfaces:**
- Consumes: the running server from Tasks 3 and 4; `clippings_core::problems::{diagnostics, fingerprint}`; `clippings_core::uri::file_uri`.
- Produces: nothing later tasks use.

- [ ] **Step 1: Write the stdio test** in `lsp.rs`

`lsp_publishes_diagnostics_with_the_standard_wire_shape`, set up like `lsp_over_stdio_initializes_scans_and_shuts_down`: a temp root holding `a.ts` with `// TODO over stdio\n`, and initialization settings `{ "general": { "problems": "workspace" }, "tree": { "showCurrentScanMode": false } }`. Read messages with a 10 second deadline until the first `textDocument/publishDiagnostics`, and assert its `params` equal this value exactly, which also proves there is no `version` key:

```rust
json!({ "uri": clippings_core::uri::file_uri(&root.join("a.ts")), "diagnostics": [{
    "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 7 } },
    "severity": 3, "code": "TODO", "source": "Clippings", "message": "over stdio" }] })
```

Then send `textDocument/didOpen` for that URI with `"version": 7` and text `// FIXME now open\n`, read until the next `textDocument/publishDiagnostics`, and assert `params["version"] == 7`, `params["diagnostics"][0]["code"] == "FIXME"` and `["message"] == "now open"`. Shut down as the existing test does and assert the process exits successfully.

- [ ] **Step 2: Run it**

Run: `cargo test -p clippings --test lsp lsp_publishes_diagnostics_with_the_standard_wire_shape`
Expected: PASS (the server work is already done). To see it guard something, temporarily change `SOURCE` in `problems.rs` to another string, watch it fail on the `params` comparison, and restore it.

- [ ] **Step 3: Write the perf check** in `perf.rs`

`#[test] #[ignore] fn problems_pass_for_10k_todos_in_1000_files_under_10ms()`: scan one text of 10 todos, pair it with 1,000 paths `/w/d{i % 50}/f{i}.ts`, and record `fingerprint(&diagnostics(&todos, &s))` per path once. Then, 15 times, time a loop over the 1,000 files that calls `file_uri(path)`, rebuilds `diagnostics`, takes the `fingerprint` and compares it with the recorded one (assert every one is equal). Print `problems pass, 10,000 todos unchanged: {m:.2} ms` and assert the median is under `10.0`, using the file's `median` helper.

- [ ] **Step 4: Run it**

Run: `cargo test --release -p clippings-core --test perf -- --ignored --nocapture`
Expected: 3 passed; the new line prints a median under 10 ms. If it does not, stop and report the number; do not raise the bound.

- [ ] **Step 5: Run the Rust gates and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked
git add crates/clippings/tests/lsp.rs crates/clippings-core/tests/perf.rs
git commit -m "test(server): diagnostics wire shape over stdio and the pass time"
```

---

### Task 6: Manifest, importer keys, unit tests and README

**Files:**
- Modify: `extension/package.json`
- Modify: `extension/src/importer/keys.ts`
- Modify: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/unit/importer.test.ts`, `extension/src/test/unit/protocol.test.ts`
- Modify: `README.md`, `extension/README.md`

**Interfaces:**
- Consumes: Task 1's `ProblemsScope` and `Attributes.problemSeverity` in `protocol.ts`; the server from Tasks 3 and 4 (the protocol test spawns the debug binary that `pnpm -C extension dev` builds).
- Produces: the contributed setting `clippings.general.problems` and the `problemSeverity` schema property, which Task 7's integration tests set.

- [ ] **Step 1: Write the failing unit tests**

In `manifest.test.ts`: change the settings test to `declares 66 settings, all window scoped except server.path` with `assert.equal(keys.length, 66)`, widen the `Setting` interface as needed, and add:

```ts
it('declares the problems setting and one severity enum for both highlight settings', () => {
  const problems = settings['clippings.general.problems'] as Setting & { enum: string[]; markdownDescription: string };
  assert.equal(problems.default, 'none');
  assert.deepEqual(problems.enum, ['none', 'open files', 'workspace']);
  const five = ['error', 'warning', 'information', 'hint', 'none'];
  const custom = settings['clippings.highlights.customHighlight'] as unknown as {
    default: Record<string, Record<string, unknown>>;
    additionalProperties: { properties: Record<string, { enum?: string[]; description?: string }> };
  };
  const fallback = settings['clippings.highlights.defaultHighlight'] as unknown as {
    default: Record<string, unknown>;
    properties: Record<string, { enum?: string[]; description?: string }>;
  };
  assert.deepEqual(custom.additionalProperties.properties['problemSeverity']?.enum, five);
  assert.deepEqual(fallback.properties['problemSeverity']?.enum, five);
  assert.match(custom.additionalProperties.properties['problemSeverity']?.description ?? '', /hint/);
  // No shipped tag carries a severity.
  for (const attrs of Object.values(custom.default)) assert.ok(!('problemSeverity' in attrs));
  assert.deepEqual(fallback.default, {});
});
```

In `importer.test.ts`: rename the first test to `cover exactly the manifest settings: 61 carried and 5 new`, assert `NEW_KEYS.length` is `5`, and add `assert.ok('skip' in mapSetting('general.problems', 'workspace'))` to the mapping test: Todo Tree has no such key, so the importer never carries one.

In `protocol.test.ts`: in `before`, pass `general: { problems: 'workspace' }` and `customHighlight: { TODO: { gutterIcon: true, problemSeverity: 'warning' } }`, then add, before the styles test:

```ts
it('publishes standard diagnostics for the problems settings', async () => {
  const sent = await server.waitFor((m) => {
    const p = m.params as { uri?: string; version?: number } | undefined;
    return m.method === 'textDocument/publishDiagnostics' && !!p?.uri?.endsWith('/a.ts') && p.version === undefined;
  });
  const params = sent.params as { diagnostics: Record<string, unknown>[] };
  assert.deepEqual(keys(params), ['diagnostics', 'uri']);
  assert.equal(params.diagnostics.length, 2);
  for (const d of params.diagnostics) assert.deepEqual(keys(d), ['code', 'message', 'range', 'severity', 'source']);
  assert.deepEqual(
    params.diagnostics.map((d) => [d['code'], d['severity'], d['message'], d['source']]),
    [['TODO', 2, 'first', 'Clippings'], ['FIXME', 3, 'second', 'Clippings']],
  );
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
Expected: the manifest test fails with `65 !== 66`, the new manifest test fails on `undefined`, the importer test fails with `4 !== 5`. The new protocol test passes already, because it talks to the server built in Tasks 3 and 4 and does not read the manifest; it is here to pin the wire field names from the TypeScript side.

- [ ] **Step 3: Add the setting to `extension/package.json`**

Directly after `clippings.general.showActivityBarBadge`:

```json
"clippings.general.problems": {
  "default": "none",
  "enum": ["none", "open files", "workspace"],
  "markdownDescription": "Show todos in the Problems panel. `open files` covers open editors; `workspace` adds every scanned file. Severity is set per tag with `problemSeverity` in `clippings.highlights.customHighlight` and `clippings.highlights.defaultHighlight`.",
  "markdownEnumDescriptions": [
    "Do not show todos in the Problems panel",
    "Show the todos of open editors",
    "Show the todos of open editors and of every scanned file, up to 5000 in unopened files"
  ],
  "type": "string",
  "scope": "window"
}
```

After `hideFromActivityBar` in both `customHighlight.additionalProperties.properties` and `defaultHighlight.properties`, the same property:

```json
"problemSeverity": {
  "type": "string",
  "enum": ["error", "warning", "information", "hint", "none"],
  "description": "Severity in the Problems panel when clippings.general.problems is on. Default: information. hint shows only in the editor, because VS Code does not list hints in the Problems panel. none leaves the tag out."
}
```

Format both like the entries around them (one array item per line). Do not change either setting's `default`.

- [ ] **Step 4: Add the importer key**

In `keys.ts`, add `'general.problems'` to `NEW_KEYS`. `CARRIED_KEYS` and `mapSetting` do not change: `problemSeverity` travels inside `highlights.customHighlight` and `highlights.defaultHighlight`, which are already carried whole.

- [ ] **Step 5: Run the unit tests**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: all pass.

- [ ] **Step 6: Document the feature in both READMEs**

Make these three edits to `README.md`, then the identical edits to `extension/README.md`.

After the **Highlights** bullet in "Features":

```markdown
- **Problems panel** entries: todos can show in the Problems panel, as a squiggle under the tag and in Go to Next Problem (F8), with a severity per tag. Off by default.
```

After the `clippings.general.statusBar` row in the "Settings" table:

```markdown
| `clippings.general.problems` | `none` | show todos in the Problems panel: `open files` or `workspace` |
```

After the sentence "Every setting is described in the Settings editor under **Extensions > Clippings**.", a new paragraph:

```markdown
To list todos in the Problems panel, set `clippings.general.problems` to `open files` or `workspace`. Every todo is an information entry unless its tag has a `problemSeverity` (`error`, `warning`, `information`, `hint` or `none`) in `clippings.highlights.customHighlight` or `clippings.highlights.defaultHighlight`. `hint` shows only in the editor, and `none` leaves the tag out. In `workspace` scope, unopened files are listed up to 5,000 todos.
```

Run: `cmp README.md extension/README.md`
Expected: no output.

- [ ] **Step 7: Commit**

```bash
git add extension/package.json extension/src/importer/keys.ts extension/src/test/unit/manifest.test.ts extension/src/test/unit/importer.test.ts extension/src/test/unit/protocol.test.ts README.md extension/README.md
git commit -m "feat(extension): the general.problems setting and problemSeverity attribute"
```

---

### Task 7: Extension integration and path-form tests

**Files:**
- Create: `extension/src/test/integration/problems.test.ts`
- Modify: `extension/src/test/pathforms/pathforms.test.ts`

**Interfaces:**
- Consumes: Task 6's setting; helpers `getApi`, `setSetting`, `waitFor`, `whenIdle`, `workspacePath` from `src/test/integration/helpers.ts`. The fixture is `tests/fixtures/workspace`: `src/app.ts` has `TODO` on line 1 (columns 5 to 9), `FIXME` on line 3 (5 to 10), `HACK` on line 7 (5 to 9); `lib/notes.rs` has one `TODO` at line 0, columns 3 to 7.
- Produces: nothing.

No source file changes in this task: `build.mjs` already bundles every `*.test.ts`, and `.vscode-test.mjs` already globs `out/test/integration/**/*.test.js`.

- [ ] **Step 1: Write `problems.test.ts`**

Shared pieces: `const mine = (uri: vscode.Uri) => vscode.languages.getDiagnostics(uri).filter((d) => d.source === 'Clippings')`; every wait uses `waitFor(what, check, [vscode.languages.onDidChangeDiagnostics])`; `before` gets the API and awaits `whenIdle`; `afterEach` sets `general.problems` and `highlights.customHighlight` back to `undefined` with `setSetting` and closes all editors.

| Test | Steps | Assertions |
|---|---|---|
| `shows nothing while the setting is none` | open `src/app.ts`; wait for its decorations (`api.test.decorations.onApplied`) | `mine(app)` is empty |
| `lists an open file with the severity of each tag` | `setSetting('highlights.customHighlight', { FIXME: { icon: 'flame', problemSeverity: 'warning' }, HACK: { problemSeverity: 'none' } })`; `setSetting('general.problems', 'open files')`; open `src/app.ts`; wait until `mine(app).length === 2` | the `FIXME` entry: `severity === vscode.DiagnosticSeverity.Warning`, `code === 'FIXME'`, `message === 'handle the error path'`, range `(3,5)..(3,10)`. The `TODO` entry: `DiagnosticSeverity.Information`, `code === 'TODO'`, range `(1,5)..(1,9)`. No `HACK` entry. `mine(notes)` is empty: the scope is open files |
| `follows an unsaved edit` | scope `open files`; open `src/app.ts`; wait for 3; insert `// BUG inserted at the top\n` at `(0,0)`; wait for 4; then `workbench.action.files.revert` | a `BUG` entry at `(0,3)..(0,6)`, and the `TODO` entry now on line 2. After the revert, back to 3 |
| `workspace scope adds unopened files, and none clears everything` | `setSetting('general.problems', 'workspace')`; wait until `mine(notes).length === 1`; open `src/app.ts`; wait for 3 there; `setSetting('general.problems', undefined)`; wait until both are empty | the `notes.rs` entry: `message === 'first line of a long note'`, range `(0,3)..(0,7)`, `DiagnosticSeverity.Information`. At the end both lists are empty |

- [ ] **Step 2: Add the path-form test** to `pathforms.test.ts`, after `decorates an open file and keeps one tree node for it`

`lists an open file once in the Problems panel`: `setSetting('general.problems', 'workspace')` in a `try`, restored to `undefined` in `finally`. Open `src/app.ts`, then wait (on `vscode.languages.onDidChangeDiagnostics`) until `vscode.languages.getDiagnostics(editor.document.uri)` filtered to source `Clippings` has 3 entries, then `await whenIdle(api)`. Collect every `[uri, diagnostics]` from `vscode.languages.getDiagnostics()` that has a `Clippings` entry and whose `uri.path` ends with `/src/app.ts`; assert there is exactly one such URI, that it equals `editor.document.uri.toString()`, and that it holds 3 entries.

- [ ] **Step 3: Run the integration suites**

Run: `pnpm -C extension dev && pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:integration`
Expected: every suite passes, the 4 tests of `problems` included.

Run: `pnpm -C extension test:pathforms`
Expected: passes for each path form the machine supports (the Windows forms run in CI), the new test included.

If a test in another suite now fails with stray diagnostics or settings, the `afterEach` here did not restore a setting: fix the cleanup, not the other suite.

- [ ] **Step 4: Run the whole chain and commit**

```bash
pnpm -C extension test
git add extension/src/test/integration/problems.test.ts extension/src/test/pathforms/pathforms.test.ts
git commit -m "test(extension): diagnostics end to end and under other path forms"
```

---

## After the last task

- [ ] `cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked` passes.
- [ ] `pnpm -C extension test` passes.
- [ ] `cmp README.md extension/README.md` prints nothing.
- [ ] `git diff <base>..HEAD -- crates/clippings-core/src/lib.rs extension/src/protocol.ts | grep PROTOCOL_VERSION` prints nothing: this plan did not touch the constant, whatever its value was at the start (`1` on `cedca59`, `2` once the detection plan has landed).
- [ ] By hand, in an Extension Development Host on this repository: set `clippings.general.problems` to `workspace`, give `FIXME` the severity `warning`, and check the Problems panel lists todos with `Clippings(TAG)`, the Explorer colours files with a `FIXME`, F8 steps through them, and setting the scope back to `none` empties the panel.
