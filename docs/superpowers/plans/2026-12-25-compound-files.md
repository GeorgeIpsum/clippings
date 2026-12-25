# Embedded Documents and Whole-Notebook Scanning Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Scan Vue, Svelte, Astro and HTML files per region with each region's comment syntax, and scan closed `.ipynb` files cell by cell so a todo points at its cell and a click opens that cell.

**Architecture:** Everything is decided in the Rust server. A `SyntaxMap` (byte offset to comment syntax) replaces the path the scanner used to pick a syntax; a region parser (`compound.rs`) and a notebook parser (`notebook.rs`) feed it, chosen per file by `Languages::plan`. A notebook todo carries a 0-based cell index through `Todo`, the view and the `reveal` command; the extension only adds one settings group and one branch in `clippings.revealInFile`.

**Tech Stack:** Rust (grep-searcher, serde, serde_json, insta), TypeScript (VS Code API 1.91, vscode-languageclient, mocha, @vscode/test-cli), pnpm.

**Spec:** `docs/superpowers/specs/2026-12-25-compound-files-design.md` (extends `docs/superpowers/specs/2026-09-23-clippings-design.md`, "the base spec"). Read both before starting a task.

## Global Constraints

- Regions choose a comment syntax and never hide text: every todo found before this work is still found. Only label text (`after`, `extraLines`) may change, and only in `.vue`, `.svelte`, `.astro`, `.html`, `.htm` and `.ipynb` files.
- No new commands, menus, keybindings or tree buttons. `clippings.revealInFile` gains an optional third argument and stays out of the palette.
- No LSP notebook sync (`notebookDocument/*`), no nbformat 3, no Markdown fences, no `{ ... }` expression parsing, no `%%` cell magics.
- One new setting, `clippings.languages.embeddedDocuments`: array, default `[]`, window scope, in the **Languages** group placed after **Regex**. The detection plan creates that group for `clippings.languages.customPatterns`; this plan adds its setting to it (and creates the group only in the fallback case where detection has not landed).
- No new Cargo or npm dependencies. CI runs `cargo test --all --locked`.
- `crates/clippings-core/src/protocol.rs` and the Rust types it uses are mirrored by hand in `extension/src/protocol.ts`. A task that changes one changes the other.
- `README.md` and `extension/README.md` are the same document. Change both identically and run `cmp README.md extension/README.md`.
- `PROTOCOL_VERSION` is 2 after this plan. In the roadmap's order the detection plan has already set it to 2, so Task 7 does not touch the constant or the version literals; it only adds the `cell` field. The bump in Task 7 applies only in the fallback case where the constant still says 1.
- This plan is written against `main` at `cedca59`, where `comments.rs` has none of the three things spec section 3 asks for, so Task 1 adds them in the spec's fallback form. The detection plan (`docs/superpowers/plans/2026-12-25-detection.md`) changes the same code. The epic roadmap (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`) fixes the order: **detection lands before this plan**, so the section "If the detection plan landed first" below is binding and overrides the task text wherever the two differ. Before Task 1, confirm it with `grep -n "SyntaxTable" crates/clippings-core/src/comments.rs`. If that prints nothing, detection has not landed: stop and ask the person running the epic before using the fallback form in the tasks, because the detection plan would then have to be rewritten against this plan's `comments.rs`.
- Other plans of the 2026-12-25 batch add settings and commands too. The counts in `manifest.test.ts` and `importer.test.ts` (65 settings, 4 new keys) are the values at `cedca59`; this plan adds one to whatever they are when you start. In the roadmap's order (view-toggles, detection, problems-panel and scan-progress first) that is 73 to 74 settings and `NEW_KEYS` 12 to 13; the command count (40) does not change.
- Other plans of the batch that touch this plan's code are covered row by row in the section "If the detection plan landed first" and in "Other plans of the batch" after it.
- The parity oracle (`tests/oracle/`) does not exist in the repository, so there is no allow file to update. If it has been added by the time you reach Task 10, list the changed compound-file labels in its allow file there.
- Before every commit: `cargo fmt --all --check` and `cargo clippy --locked --all-targets -- -D warnings` pass. For extension changes, `pnpm -C extension typecheck` passes.
- Do not edit `tests/fixtures/workspace/` or `extension/src/test/integration/fixture.ts`. That directory is the extension's integration fixture and six expected-view arrays depend on it. The Rust golden snapshots are built by `crates/clippings-core/tests/support/mod.rs`; the new golden files go there (Task 10). Extension integration tests write their own scratch files, as `notebook.test.ts` already does. This is a deliberate reading of spec section 7, which names the wrong directory for the snapshots.

## Review Focus

Each line names an input the spec implies but does not list as a test, and the task whose tests pin it.

1. **A notebook changed on disk while closed** (saved by Jupyter, `git checkout`): the file event must rescan it by cell, not as raw JSON. Test in Task 6, `a_file_event_rescans_a_closed_notebook_by_cell`.
2. **One malformed cell in an otherwise valid notebook** (`source` is a number, a cell is a string): the other cells' todos must still be found with correct indexes. Test in Task 3, `one_malformed_cell_does_not_drop_the_others`.
3. **CRLF line endings in a compound file**: `---\r\n` must still open and close Astro frontmatter. Test in Task 2, `frontmatter_fences_match_with_crlf_line_endings`.
4. **Non-ASCII text before a region**: the map is in bytes and positions are UTF-16, so `é` before `<script>` must not shift the region. Test in Task 5, `byte_offsets_pick_the_region_after_non_ascii_text`.
5. **Element names that only start like a region** (`<scripts>`, `<script-setup>`, `<style-guide>`) and a `>` inside a quoted attribute: neither may open or cut a region. Tests in Task 2, `element_names_ignore_case_and_need_a_boundary` and `a_quoted_gt_does_not_end_the_tag`.

---

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `crates/clippings-core/src/comments.rs` | modify | Owned `CommentSyntax`, lookup by language name, `SyntaxMap` |
| `crates/clippings-core/src/compound.rs` | create | Descriptors, their validation, the region parser |
| `crates/clippings-core/src/notebook.rs` | create | nbformat 4 parsing into cells |
| `crates/clippings-core/src/languages.rs` | create | `Languages` and `Plan`: which kind of scan a file gets |
| `crates/clippings-core/src/scanner.rs`, `extract.rs` | modify | Scan with a `SyntaxMap`; compound and notebook files from disk |
| `crates/clippings-core/src/model.rs` | modify | `Todo.cell` |
| `crates/clippings-core/src/config.rs`, `settings.rs` | modify | `embedded_documents`, `LanguageSettings` |
| `crates/clippings-core/src/walker.rs`, `report.rs`, `crates/clippings/src/watch.rs`, `main.rs` | modify | Pass `Languages`; CLI text output for cells |
| `crates/clippings-core/src/view/{mod,place,shape,render,export}.rs` | modify | `cell_index`: IDs, order, reveal command, export keys |
| `crates/clippings-core/src/documents.rs`, `server/mod.rs` | modify | `language_id`, per-document maps, warnings |
| `extension/package.json`, `src/protocol.ts`, `src/config/configuration.ts`, `src/importer/keys.ts` | modify | The setting and the mirrored types |
| `extension/src/tree/items.ts`, `src/tree/open.ts`, `src/commands/navigation.ts` | modify | Reveal in a notebook cell |
| `README.md`, `extension/README.md` | modify | Document the feature |

Commands used throughout:

- One Rust unit test module: `cargo test -p clippings-core --lib <module>::`
- Rust integration tests: `cargo test -p clippings-core --test server`, `--test golden`; CLI: `cargo test -p clippings`
- Everything in Rust: `cargo test --all --locked`
- Extension unit tests (some start the real server): `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
- Extension integration tests: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:integration`

## If the detection plan landed first

The detection plan replaces `syntax_for` with a `SyntaxTable` on `ScanPattern` (`p.syntax.resolve(path, language_id) -> Option<&CommentSyntax>`), makes `CommentSyntax` owned, gives `scan_text` the shape `(p, text, path, language_id)`, adds `settings::Languages { custom_patterns }` with `'languages'` in `GROUPS`, stores `Document.language_id`, sets `PROTOCOL_VERSION` to 2 and adds a comment-aware scan path. Spec section 3 says to use its names. The tasks then change as follows; tests and assertions stay as written unless a line here says otherwise.

| Task | Change |
|---|---|
| 1 | Do not re-add `syntax_for` or redefine `CommentSyntax`. Add `with_extra_blocks`, `CommentSyntax::none()` and `SyntaxMap` as specified. `syntax_for_language` becomes `SyntaxTable::for_language(&self, name: &str) -> Option<Arc<CommentSyntax>>`: try `self.resolve("", Some(name))` (so `languages.customPatterns` entries can be named), else map `name` through this plan's alias table and `self.resolve("x.<ext>", None)`. The alias table stays, because the table's own language-id column applies only in comment-aware mode. `SyntaxMap::for_path(path)` becomes `SyntaxMap::for_file(table, path, language_id)`. `resolve` returns `Option<&CommentSyntax>` and this plan's maps hold `Arc<CommentSyntax>`: `for_language` and `for_file` clone the resolved value into a new `Arc` (`for_file` uses `CommentSyntax::none()` for `None`). That is one small allocation per file, not per match. |
| 1 | Keep `scan_text(p, text, path, language_id)` for plain callers and add `scan_text_mapped(p: &ScanPattern, text: &[u8], path: &str, language_id: Option<&str>, map: &SyntaxMap) -> Vec<Todo>`, which `scan_text` calls with a single-entry map. Wherever this plan writes `scan_text(&p, text, &map)`, call `scan_text_mapped`. `extract` and the strip helpers keep detection's `Option<&CommentSyntax>` parameter; pass `None` for a map entry with no leaders and no block pairs. |
| 1 | The comment-aware path must also read its syntax from the map. For a map with more than one entry, call `block_starts` once per map entry over that entry's byte range with that entry's syntax (block state does not cross a region boundary), and give `accept_line` the syntax at the line's first non-blank byte. Add one test: comment-aware on, a `.vue` text with `/* TODO a */` in `<script>` and `<!-- TODO b -->` in the template gives both todos. |
| 2, 3 | No change. |
| 4 | Add `embedded_documents: Vec<serde_json::Value>` to the existing `settings::Languages` and `embeddedDocuments: object[]` to the existing TypeScript `Languages` interface, instead of creating `LanguageSettings`. `GROUPS` already has `'languages'`, and the unit tests' `groups` literals already have `languages: {}`. The manifest's **Languages** group already exists (detection created it after Regex for `clippings.languages.customPatterns`): add `clippings.languages.embeddedDocuments` as its second property, after `customPatterns`. Do not create a group and do not change any group's `order`. In the manifest test, assert that both `clippings.languages.*` settings are properties of the group titled `Languages`. |
| 5 | `languages::Languages::new(cfg: &CoreConfig, table: &SyntaxTable)`: descriptors resolve every language name through `table.for_language`. Refer to the two `Languages` types by module path (`settings::Languages`, `languages::Languages`). `Plan::Plain` is a unit variant in this branch (`enum Plan<'a> { Notebook, Compound(&'a Descriptor), Plain }`): `plan` uses `language_id` only for the Notebook rule and for `Descriptors::find`, and never resolves a plain file's syntax. The caller of a `Plain` plan scans with detection's `scan_text(p, text, path, id)`, which resolves through `p.syntax` itself; `scan_file_with` passes `None` as the id, as detection does for every file on disk. In `plan_picks_notebook_compound_or_plain` the two `Plan::Plain(s) if ...` patterns become `Plan::Plain`. |
| 7 | `PROTOCOL_VERSION` is already 2 and the version literals are already updated: skip step 5's version edits, keep the `cell` and `items.ts` edits. Still run step 5's `grep` over `scripts`: if `scripts/smoke-tillix.py` or `scripts/memprofile.py` still sends `"protocolVersion": 1`, change it to `2` here. |
| 8 | `Document.language_id` exists. Keep detection's rule and call its result `syntax_id`: `Some(&doc.language_id)` only when the URI scheme is `untitled` or `vscode-notebook-cell` and the ID is not empty, else `None`. `scan_document` follows this plan's order with it. A notebook cell: `scan_text_mapped(p, text, path, syntax_id, &map)` with `map = SyntaxMap::single(table.for_language(&doc.language_id).unwrap_or_else(CommentSyntax::none))`. Otherwise `self.languages.plan(&path, Some(&doc.language_id))`, where the full ID only chooses the plan: `Compound(d)` calls `scan_text_mapped(p, text, path, syntax_id, &d.map(text))`; `Plain` (and a stray `Notebook`) calls `scan_text(p, text, path, syntax_id)`, which is detection's own call. Never give the full ID to `resolve` for a `file:` document: `resolve(path, Some(id))` does not look at the path, and with comment-aware off `resolve("a.ts", Some("typescript"))` is `None`, so every open file would lose its syntax and its buffer labels would differ from its disk labels. The test `an_open_file_buffer_resolves_its_syntax_by_path` (Task 8, Step 1) pins this. Add `language_warnings` after `self.syntax_warnings` in `send_status`: detection keeps its table warnings in the server field `Server.syntax_warnings`, recomputed from the current configuration in `rebuild_scan_state`, and `send_status` does not read `self.pattern.syntax_warnings`. Recompute `language_warnings` in the same place and on the same rule, also when `pattern::build` fails, so a fixed descriptor stops being reported while the regex is broken. |
| 10 | Add the compound files to `build_fixture` as written; `build_detection_fixture` stays as it is. |

## Other plans of the batch

The roadmap's order puts view-toggles, detection, problems-panel and scan-progress before this plan, and todo-actions and workspace-config-file after it. Check each condition with the `grep` given; a row applies only when its `grep` prints something.

| Landed plan | Check | Task | Change |
|---|---|---|---|
| problems-panel | `ls crates/clippings-core/src/problems.rs` | 6 | A todo with `cell: Some(_)` has positions relative to its cell, but the Problems panel would show it under the `.ipynb` file's URI, where those positions mean nothing. In `problems::diagnostics`, skip every todo whose `cell` is `Some`. Add the unit test `a_disk_notebook_todo_gets_no_diagnostic` in `problems.rs` (two todos, one with `cell: Some(0)`; one diagnostic comes back). Open cells are separate documents and keep their diagnostics through the document pass. Every `Todo { … }` literal in `problems.rs` and its tests gains `cell: None`. In `README.md` and `extension/README.md`, the Problems panel paragraph gains one sentence: a closed notebook's todos are not listed there until the notebook is open. |
| scan-progress | `grep -n walk_and_scan_observed crates/clippings-core/src/walker.rs` | 5 | `walk_and_scan_observed` is the function that does the walk; `walk_and_scan` only forwards to it. Give both the `languages: &Languages` parameter, directly after `pattern`: `walk_and_scan_observed(cfg, roots, pattern, languages, fs, cancel, progress)`. The scheduler's call in `server/mod.rs` passes `&self.languages`. A compound file or a notebook is one file for `ScanProgress::file_scanned`, called once with the todo count summed over its regions or cells. |
| scan-progress | same | 10 | `scan_diagnostics_for_a_scanned_fixture` and any other test that counts the files or todos of `build_fixture` see the new compound files. Update the expected numbers in the same commit as the regenerated snapshots. |

Two plans land after this one and are told about it in their own coordination sections: todo-actions (its `clippings/todo` request scans compound files through `Languages::plan`, and closed-notebook todo nodes get no todo actions) and workspace-config-file (its `SETTING_KEYS` and schema pick up `languages.embeddedDocuments`). Nothing here needs to prepare for them.

---

### Task 1: Comment syntax by language, and scanning with a `SyntaxMap`

**Files:**
- Modify: `crates/clippings-core/src/comments.rs`, `crates/clippings-core/src/extract.rs`, `crates/clippings-core/src/scanner.rs`
- Modify (callers only): `crates/clippings-core/src/server/mod.rs`, `src/server/tests.rs`, `src/pattern.rs` (tests), `src/decorations.rs` (tests), `tests/perf.rs`, `examples/memprofile.rs`
- Test: the `tests` modules of `comments.rs`, `extract.rs` and `scanner.rs`

**Interfaces:**
- Consumes: nothing new.
- Produces, all in `comments.rs`:
  - `pub struct CommentSyntax { pub line: Vec<String>, pub block: Vec<(String, String)> }` (owned strings; derives `Clone, Debug, Default, PartialEq, Eq`)
  - `impl CommentSyntax { pub fn none() -> Arc<CommentSyntax>; pub fn with_extra_blocks(&self, extra: &[(String, String)]) -> CommentSyntax }` (`extra` goes before the existing pairs)
  - `pub fn syntax_for(path: &str) -> Arc<CommentSyntax>` (same table and same extensionless names as today)
  - `pub fn syntax_for_language(name: &str) -> Option<Arc<CommentSyntax>>`
  - `pub struct SyntaxMap` with `pub fn new(entries: Vec<(usize, Arc<CommentSyntax>)>) -> SyntaxMap`, `pub fn single(syntax: Arc<CommentSyntax>) -> SyntaxMap`, `pub fn for_path(path: &str) -> SyntaxMap`, `pub fn at(&self, offset: usize) -> &CommentSyntax`
  - `pub fn strip_line_comment(text: &str, syntax: &CommentSyntax) -> String`, `pub fn strip_block_comment(text: &str, syntax: &CommentSyntax) -> String`
- Produces, elsewhere:
  - `extract::extract(p: &ScanPattern, window: &str, match_len: usize, syntax: &CommentSyntax) -> Extracted`
  - `scanner::scan_text(p: &ScanPattern, text: &[u8], map: &SyntaxMap) -> Vec<Todo>`
  - `scan_file` and `scan_file_with` keep their signatures in this task and use `SyntaxMap::for_path` inside.

Decisions:
- The static tables become shared `Arc<CommentSyntax>` values built once (`std::sync::LazyLock` or `OnceLock`), so `syntax_for` clones an `Arc` and allocates nothing per file.
- `syntax_for_language` lower-cases `name`, maps it through this alias table, then looks the result up as an extension. A name the extension table does not know gives `None` (so `json` and `""` give `None`). Aliases: `javascript`→`js`, `javascriptreact`→`jsx`, `typescript`→`ts`, `typescriptreact`→`tsx`, `python`→`py`, `shellscript`→`sh`, `markdown`→`md`, `ruby`→`rb`, `rust`→`rs`, `csharp`→`cs`, `kotlin`→`kt`, `perl`→`pl`, `powershell`→`ps1`, `haskell`→`hs`, `latex`→`tex`, `clojure`→`clj`, `elixir`→`ex`, `erlang`→`erl`, `julia`→`jl`, `terraform`→`tf`, `makefile`→`mk`, `viml`→`vim`.
- `SyntaxMap::new` sorts by start byte with a stable sort (`sort_by_key`, not `sort_unstable_by_key`) and, if no entry starts at 0, puts `CommentSyntax::none()` at 0. When several entries have the same start byte, the one given later in the input wins: `at` is a binary search for the last entry whose start is `<= offset` (`partition_point(|e| e.0 <= offset) - 1`), and `new` must not drop a later duplicate in favour of an earlier one. Callers rely on this: `(0, base)` followed by a region that starts at byte 0, and `(content_start, region)` followed by `(content_end, base)` for an empty element such as `<script></script>`.
- `todos_from_lines` gains `base: usize`, the absolute byte offset of its slice, and `map: &SyntaxMap` in place of `path`. `TodoSink` passes `m.absolute_byte_offset() as usize`. The tag text uses `map.at(base + s)` for match start `s`; each continuation line uses `map.at(base + a)` for its line start `a`.

- [ ] **Step 1: Write the failing tests in `comments.rs`**

Change the three existing tests to pass a syntax (`&syntax_for("a.ts")`) where they passed a path, and add:

```rust
#[test]
fn language_lookup_takes_ids_and_extensions() {
    assert_eq!(syntax_for_language("typescript").unwrap().line, ["//"]);
    assert_eq!(syntax_for_language("TS").unwrap().line, ["//"]);
    assert_eq!(syntax_for_language("python").unwrap().line, ["#"]);
    assert_eq!(syntax_for_language("shellscript").unwrap().line, ["#"]);
    assert_eq!(syntax_for_language("markdown").unwrap().block[0].0, "<!--");
    assert!(syntax_for_language("json").is_none());
    assert!(syntax_for_language("").is_none());
}

#[test]
fn syntax_map_switches_at_each_start_byte() {
    let js = syntax_for_language("js").unwrap();
    let html = syntax_for_language("html").unwrap();
    let m = SyntaxMap::new(vec![(20, html.clone()), (0, html.clone()), (10, js.clone())]);
    for (offset, line_leaders) in [(0, 0), (9, 0), (10, 1), (19, 1), (20, 0), (9999, 0)] {
        assert_eq!(m.at(offset).line.len(), line_leaders, "offset {offset}");
    }
    assert_eq!(SyntaxMap::single(js.clone()).at(123).line, ["//"]);
    // Equal start bytes: the entry given later wins.
    assert_eq!(SyntaxMap::new(vec![(0, html.clone()), (0, js.clone())]).at(0).line, ["//"]);
    assert!(SyntaxMap::new(vec![(0, js.clone()), (0, html.clone())]).at(0).line.is_empty());
    // No entry at 0: the gap has no comment syntax.
    assert!(SyntaxMap::new(vec![(5, js)]).at(4).line.is_empty());
}

#[test]
fn extra_block_pairs_come_first() {
    let s = syntax_for_language("html")
        .unwrap()
        .with_extra_blocks(&[("/*".into(), "*/}".into())]);
    assert_eq!(s.block[0], ("/*".to_string(), "*/}".to_string()));
    assert_eq!(s.block[1].0, "<!--");
}
```

- [ ] **Step 2: Write the failing tests in `scanner.rs`**

Change the `scan` helper to `scan_text(&build(&cfg).unwrap(), text.as_bytes(), &SyntaxMap::for_path(path))` and add:

```rust
/// html, then js from `from` to `to`, then html again.
fn js_between(from: usize, to: usize) -> SyntaxMap {
    let (js, html) = (syntax_for_language("js").unwrap(), syntax_for_language("html").unwrap());
    SyntaxMap::new(vec![(0, html.clone()), (from, js), (to, html)])
}

#[test]
fn each_match_uses_the_syntax_at_its_start() {
    let text = "<!-- TODO in markup -->\n<script>\n/* TODO in script */\n</script>\n";
    let p = build(&CoreConfig::default()).unwrap();
    let map = js_between(text.find("<script>").unwrap() + 8, text.find("</script>").unwrap());
    let afters = |t: Vec<Todo>| t.into_iter().map(|t| t.after).collect::<Vec<_>>();
    assert_eq!(afters(scan_text(&p, text.as_bytes(), &map)), ["in markup", "in script"]);
    // One html syntax for the whole file: the closer stays, as before this work.
    assert_eq!(
        afters(scan_text(&p, text.as_bytes(), &SyntaxMap::for_path("a.vue"))),
        ["in markup", "in script */"]
    );
}

#[test]
fn continuation_lines_use_the_syntax_at_their_own_start() {
    let cfg = CoreConfig {
        regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
        ..Default::default()
    };
    let text = "// TODO first\n//   second\n//   third\n";
    // js up to the start of the third line, html after: the match crosses the boundary.
    let map = js_between(0, text.find("//   third").unwrap());
    let t = scan_text(&build(&cfg).unwrap(), text.as_bytes(), &map);
    assert_eq!(t.len(), 1);
    assert_eq!(
        t[0].extra_lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["second", "//   third"]
    );
}
```

- [ ] **Step 3: Run the tests to see them fail**

Run: `cargo test -p clippings-core --lib comments::`
Expected: does not compile (`syntax_for_language`, `SyntaxMap` not found).

- [ ] **Step 4: Implement the `comments.rs` interface above**

- [ ] **Step 5: Thread the map through `extract.rs` and `scanner.rs`**

`extract` takes `syntax: &CommentSyntax`; its tests' `ex` helper passes `&syntax_for(path)`. In `scanner.rs`, `TodoSink.path` becomes `map: &SyntaxMap`, `scan_text_with` takes `map: &SyntaxMap`, and both branches of `scan_file_with` build `SyntaxMap::for_path(&path_str)`.

- [ ] **Step 6: Update the other callers**

Every `scan_text(&p, text, "a.ts")` becomes `scan_text(&p, text, &SyntaxMap::for_path("a.ts"))`. Find them with `grep -rn "scan_text(" crates`. In `server/mod.rs`, `scan_document` builds `SyntaxMap::for_path(&path)` for now (Task 8 replaces it).

- [ ] **Step 7: Run all Rust tests**

Run: `cargo test --all --locked`
Expected: PASS, including the two unchanged golden snapshots (no label changes yet).

- [ ] **Step 8: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates
git commit -m "refactor(core): scan with a syntax map instead of a path"
```

---

### Task 2: Descriptors and the region parser

**Files:**
- Create: `crates/clippings-core/src/compound.rs`
- Modify: `crates/clippings-core/src/lib.rs` (add `pub mod compound;`)
- Test: the `tests` module of `compound.rs`

**Interfaces:**
- Consumes: `comments::{CommentSyntax, SyntaxMap, syntax_for_language}` from Task 1.
- Produces:
  - `pub struct Descriptor { pub id: String, .. }` with `pub fn map(&self, text: &[u8]) -> SyntaxMap` and `pub fn base(&self) -> Arc<CommentSyntax>` (the base language's syntax with `extraBlockComments` in front; no syntax when `baseLanguage` is empty or unknown)
  - `pub struct Descriptors` (derives `Clone, Debug`) with `pub fn new(user: &[serde_json::Value]) -> (Descriptors, Vec<String>)` and `pub fn find(&self, path: &str, language_id: Option<&str>) -> Option<&Descriptor>`

Decisions the spec leaves open:
- **Field names on the wire** are the camelCase names of spec section 2.1 (`baseLanguage`, `extraBlockComments`, `languageIds`, `languageAttribute`, `typeAttribute`, `typeAliases`, `rawText`). Unknown fields are ignored, as `Settings` does.
- **Validation** parses each element with `serde_json::from_value` into a private raw struct, then checks it. The warning is `languages.embeddedDocuments[<index>] (id "<id>"): <reason>`; without a readable `id` the ` (id "...")` part is left out. Read `id` from the raw value first so a type error elsewhere can still name it. Reasons, exactly: `id is required`, `extensions or languageIds is required`, `regions[<i>].element is required`, `frontmatter.start is required`, `frontmatter.end is required`, `replaces an earlier descriptor with the same id`, or serde's own message for a wrong type.
- **Order in `Descriptors`**: valid user descriptors in setting order (a later one with the same `id` takes the earlier one's place), then each built-in whose `id` no user descriptor uses.
- **Matching in `find`**: a descriptor matches when the path's extension is in `extensions` or `language_id` is in `languageIds`, both compared ignoring ASCII case. An empty `language_id` matches nothing.
- **Frontmatter**: lines are compared after removing a trailing `\r` and trailing spaces and tabs. The region runs from the start of the `start` line to the end of the `end` line (or the end of the text). Element parsing starts after it.
- **Opening tag**: `<` + the element name + one of whitespace, `>`, `/`. Anything else (`<scripts>`, `<script-setup>`) is not a region. Attribute names ignore ASCII case; values may be double-quoted, single-quoted or bare; an attribute with an empty value counts as absent. A tag ending in `/>` starts no region.
- **Closing tag**: `</` + the name, ignoring ASCII case, + one of whitespace, `>`, `/`.
- **No nested regions of another name.** Inside a region the parser looks only for its end. Without `rawText` it also counts same-name opening tags and skips `<!-- ... -->`. A nested same-name tag that ends in `/>` does not change the depth: it has no closing tag (Vue's `<template #slot />` inside `<template>`), and counting it would leave the outer element open to the end of the file. Nested opening tags are read to their `>` with the same quote handling as a region's opening tag.
- **Language resolution** is spec section 4.1 step 4, with attribute values lower-cased before the alias lookup. The resolved name goes through `syntax_for_language`; `None` gives the region `CommentSyntax::none()`.
- **Map entries**: `(0, base)`, then for each region `(content_start, region_syntax)` and `(content_end, base)`, pushed in that order. For an empty element both entries have the same start byte and the later one (`base`) wins, by `SyntaxMap::new`'s rule in Task 1.
- **Built-ins** are the table in spec section 2.1 with the five `script` aliases listed under it. Build them from a `serde_json::json!` literal through the same parser as user descriptors, so one code path is tested.

- [ ] **Step 1: Write the failing tests**

Helpers:

```rust
fn builtin() -> Descriptors {
    Descriptors::new(&[]).0
}

/// The syntax in force at the first occurrence of `probe` in `text`, scanned as `file`.
fn at(file: &str, text: &str, probe: &str) -> CommentSyntax {
    let d = builtin();
    let map = d.find(file, None).unwrap().map(text.as_bytes());
    map.at(text.find(probe).unwrap()).clone()
}

fn is_html(s: &CommentSyntax) -> bool {
    s.line.is_empty() && s.block.iter().any(|(open, _)| open == "<!--")
}
fn is_js(s: &CommentSyntax) -> bool {
    s.line == ["//"]
}
fn is_py(s: &CommentSyntax) -> bool {
    s.line == ["#"]
}
fn is_none(s: &CommentSyntax) -> bool {
    s.line.is_empty() && s.block.is_empty()
}
```

Parser tests. Each row is one `#[test]` with the given name; `A`, `B`, `C` are the probes. `at` looks at the first occurrence of the probe, so a probe must not occur earlier in the text, tag names included: the case test uses `Z` because `<SCRIPT>` contains a `C`, and a `C` probe there would pass without `</Script>` ever being matched.

| Test name | File | Text | Assertions |
|---|---|---|---|
| `script_and_markup_get_their_own_syntax` | `a.vue` | `<template>\n<!-- A -->\n</template>\n<script lang="ts">\nB\n</script>\nC` | A html, B js, C html |
| `lang_attribute_in_any_quote_style` | `a.vue` | `<script {attr}>\nB\n</script>` for `attr` in `lang="py"`, `lang='py'`, `lang=py`, `LANG = "py"` | B py each time |
| `type_attribute_resolution` | `a.html` | `<script {attr}>\nB\n</script>` | `type="module"` js; `type="text/x-python"` py; `type="text/python"` py; `type="py"` py; `type="text/x-template"` html; `type="application/ld+json"` none; `type="IMPORTMAP"` none |
| `lang_wins_over_type` | `a.vue` | `<script type="module" lang="py">\nB\n</script>` | B py |
| `an_empty_lang_counts_as_absent` | `a.vue` | `<script lang="">\nB\n</script>` | B js |
| `unknown_language_gives_no_syntax_and_still_a_region` | `a.vue` | `<script lang="brainfuck">\nB\n</script>\nC` | B none, C html |
| `self_closing_tag_starts_no_region` | `a.vue` | `<script src="x.js" />\nB` | B html |
| `a_tag_inside_an_html_comment_starts_no_region` | `a.html` | `<!-- <script> -->\nB` | B html |
| `raw_text_ends_at_the_first_closing_tag` | `a.html` | `<script>\nconst s = "</script>";\nB` | B html |
| `nested_same_name_tags_are_counted_without_raw_text` | `a.vue` | `<template lang="py">\n<template>A</template>\nB\n</template>\nC` | A py, B py, C html |
| `a_nested_self_closing_tag_does_not_change_the_depth` | `a.vue` | `<template>\n<template #x />\nA\n</template>\n<script>\nB\n</script>` | A html, B js |
| `unclosed_element_and_comment_run_to_the_end` | `a.html` | `<script>\nB` and `<!--\n<script>\nB` | first B js, second B html |
| `element_names_ignore_case_and_need_a_boundary` | `a.html` | `<SCRIPT>\nB\n</Script>\nZ`; `<scripts>\nB`; `<script-setup>\nB`; `<style-guide>\nB` | B js and Z html; then B html three times |
| `a_quoted_gt_does_not_end_the_tag` | `a.vue` | `<script data-x="a>b" lang="py">\nB\n</script>` | B py |
| `astro_frontmatter_and_base_block_pair` | `a.astro` | `---\nA\n---\n<p>B</p>` | A js, B html, and B's `block[0] == ("/*", "*/}")` |
| `frontmatter_needs_the_first_non_blank_line` | `a.astro` | `\n\n---\nA\n---\nB` and `<p/>\n---\nA\n---` | first A js, B html; second A html |
| `unclosed_frontmatter_runs_to_the_end` | `a.astro` | `---\nA\n<script>B` | A js, B js |
| `frontmatter_fences_match_with_crlf_line_endings` | `a.astro` | `---\r\nA\r\n---\r\nB` | A js, B html |
| `empty_and_tagless_text_is_one_base_region` | `a.vue` | `` and `plain A` | `map(b"").at(0)` html; A html |

Descriptor tests:

```rust
#[test]
fn builtins_match_by_extension_ignoring_case() {
    let d = builtin();
    for (path, id) in [("a.vue", "vue"), ("A.VUE", "vue"), ("x/w.svelte", "svelte"),
                       ("p.astro", "astro"), ("i.html", "html"), ("i.htm", "html")] {
        assert_eq!(d.find(path, None).unwrap().id, id, "{path}");
    }
    assert!(d.find("a.ts", Some("typescript")).is_none());
    assert!(d.find("a.ts", Some("")).is_none());
}

#[test]
fn user_descriptors_match_first_and_by_language_id() {
    let (d, w) = Descriptors::new(&[json!({ "id": "mine", "languageIds": ["vue"], "baseLanguage": "py" })]);
    assert!(w.is_empty());
    assert_eq!(d.find("untitled:Untitled-1", Some("vue")).unwrap().id, "mine");
    assert_eq!(d.find("a.vue", Some("VUE")).unwrap().id, "mine");
    assert_eq!(d.find("a.vue", None).unwrap().id, "vue");
    assert!(is_py(d.find("x", Some("vue")).unwrap().map(b"A").at(0)));
}

#[test]
fn a_user_descriptor_with_a_builtin_id_replaces_it() {
    let (d, w) = Descriptors::new(&[json!({ "id": "vue", "extensions": ["vue"] })]);
    assert!(w.is_empty());
    let text = b"<script>\n// B\n</script>";
    assert!(is_none(d.find("a.vue", None).unwrap().map(text).at(10)));
    assert_eq!(d.find("a.svelte", None).unwrap().id, "svelte");
}

#[test]
fn invalid_descriptors_are_skipped_one_by_one() {
    let (d, w) = Descriptors::new(&[
        json!({ "id": "mdx", "extensions": ["mdx"], "baseLanguage": "markdown" }),
        json!({ "extensions": ["a"] }),
        json!({ "id": "x" }),
        json!({ "id": "y", "extensions": ["y"], "regions": [{ "element": "" }] }),
        json!({ "id": "z", "extensions": "z" }),
        json!({ "id": "f", "extensions": ["f"], "frontmatter": { "start": "", "end": "---", "language": "yaml" } }),
        json!("not an object"),
    ]);
    assert!(d.find("a.mdx", None).is_some());
    for ext in ["a.a", "a.y", "a.z", "a.f"] {
        assert!(d.find(ext, None).is_none(), "{ext}");
    }
    assert_eq!(w.len(), 6);
    assert_eq!(w[0], "languages.embeddedDocuments[1]: id is required");
    assert_eq!(w[1], r#"languages.embeddedDocuments[2] (id "x"): extensions or languageIds is required"#);
    assert_eq!(w[2], r#"languages.embeddedDocuments[3] (id "y"): regions[0].element is required"#);
    assert!(w[3].starts_with(r#"languages.embeddedDocuments[4] (id "z"): "#));
    assert_eq!(w[4], r#"languages.embeddedDocuments[5] (id "f"): frontmatter.start is required"#);
    assert!(w[5].starts_with("languages.embeddedDocuments[6]: "));
}

#[test]
fn a_later_user_descriptor_with_the_same_id_wins_with_a_warning() {
    let (d, w) = Descriptors::new(&[
        json!({ "id": "a", "extensions": ["one"] }),
        json!({ "id": "a", "extensions": ["two"] }),
    ]);
    assert!(d.find("x.one", None).is_none());
    assert!(d.find("x.two", None).is_some());
    assert_eq!(w, [r#"languages.embeddedDocuments[1] (id "a"): replaces an earlier descriptor with the same id"#]);
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p clippings-core --lib compound::`
Expected: does not compile (`Descriptors` not found).

- [ ] **Step 3: Implement descriptor parsing, validation and the built-ins**

- [ ] **Step 4: Implement `Descriptor::map` as one forward pass over the bytes**

Use `memchr` to jump to the next `<`. The parser must never fail and never index out of bounds on truncated input (`<`, `<script`, `<script lang="`, `</`): each of those ends the pass with the regions found so far.

- [ ] **Step 5: Add a truncation test, then run**

```rust
#[test]
fn every_prefix_of_a_document_parses() {
    let text = "---\nx\n---\n<!-- c --><script lang=\"ts\" data-a='>'>\nB\n</script><template><template></template></template>";
    let d = builtin();
    for file in ["a.astro", "a.vue", "a.html"] {
        let desc = d.find(file, None).unwrap();
        for end in 0..=text.len() {
            let _ = desc.map(&text.as_bytes()[..end]);
        }
    }
}
```

Run: `cargo test -p clippings-core --lib compound::`
Expected: PASS.

- [ ] **Step 6: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates/clippings-core/src/compound.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): embedded-document descriptors and the region parser"
```

---

### Task 3: Notebook parsing

**Files:**
- Create: `crates/clippings-core/src/notebook.rs`
- Modify: `crates/clippings-core/src/lib.rs` (add `pub mod notebook;`)
- Test: the `tests` module of `notebook.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct Cell { pub index: u32, pub text: String, pub language: String }` (derives `Clone, Debug, PartialEq, Eq`)
  - `pub fn parse(bytes: &[u8]) -> Option<Vec<Cell>>`
  - `pub fn parse_reader(reader: impl std::io::Read) -> Option<Vec<Cell>>` (wraps the reader in a `BufReader` and uses `serde_json::from_reader`)

Decisions:
- `None` means "not an nbformat 4 notebook": invalid JSON, a root that is not an object, `nbformat` missing or not the number 4, or no `cells` array. `{"nbformat":4,"cells":[]}` is `Some(vec![])`.
- `language`: a code cell uses `metadata.vscode.languageId`, else the notebook's `metadata.language_info.name`, else `metadata.kernelspec.language`, else `python`. A markdown cell is `markdown`. A raw cell is `""`.
- A cell is skipped, but still counted in `index`, when its `cell_type` is not `code`, `markdown` or `raw`, when it has no `source`, when `source` is neither a string nor an array of strings, or when the cell is not an object.
- Nothing but the named fields is stored. The structs name only those fields, so serde skips `outputs`, `attachments` and the rest as it reads. Do not deserialise a cell through `serde_json::Value` or an untagged enum over the whole cell: both buffer the outputs. Give the cell type a hand-written `Deserialize` whose visitor reads a map and answers any other JSON type with a skipped cell. `source` alone may use an untagged enum (string, array of strings, anything else).
- The notebook's `metadata` may come after `cells` in the file, so resolve code-cell languages after the whole document is read.

- [ ] **Step 1: Write the failing tests**

```rust
use serde_json::json;

fn cells(v: serde_json::Value) -> Option<Vec<Cell>> {
    parse(v.to_string().as_bytes())
}

fn cell(index: u32, text: &str, language: &str) -> Cell {
    Cell { index, text: text.into(), language: language.into() }
}

#[test]
fn sources_as_string_or_lines_join_without_a_separator() {
    let got = cells(json!({ "nbformat": 4, "cells": [
        { "cell_type": "code", "source": ["# TODO a\n", "x = 1\n"] },
        { "cell_type": "code", "source": "# TODO b\ny = 2" },
    ] }));
    assert_eq!(got.unwrap(), [cell(0, "# TODO a\nx = 1\n", "python"), cell(1, "# TODO b\ny = 2", "python")]);
}

#[test]
fn the_language_fallback_chain() {
    let nb = |metadata: serde_json::Value, cell_meta: serde_json::Value| {
        cells(json!({ "nbformat": 4, "metadata": metadata,
            "cells": [{ "cell_type": "code", "source": "x", "metadata": cell_meta }] }))
        .unwrap()[0].language.clone()
    };
    let both = json!({ "language_info": { "name": "julia" }, "kernelspec": { "language": "r" } });
    assert_eq!(nb(both.clone(), json!({ "vscode": { "languageId": "sql" } })), "sql");
    assert_eq!(nb(both, json!({})), "julia");
    assert_eq!(nb(json!({ "kernelspec": { "language": "r" } }), json!({})), "r");
    assert_eq!(nb(json!({}), json!({})), "python");
}

#[test]
fn metadata_after_the_cells_still_applies() {
    let text = r#"{"cells":[{"cell_type":"code","source":"x"}],"nbformat":4,"metadata":{"language_info":{"name":"julia"}}}"#;
    assert_eq!(parse(text.as_bytes()).unwrap()[0].language, "julia");
}

#[test]
fn markdown_and_raw_cells() {
    let got = cells(json!({ "nbformat": 4, "cells": [
        { "cell_type": "markdown", "source": "FIXME m" },
        { "cell_type": "raw", "source": "TODO r" },
    ] }));
    assert_eq!(got.unwrap(), [cell(0, "FIXME m", "markdown"), cell(1, "TODO r", "")]);
}

#[test]
fn unknown_cell_types_and_missing_sources_are_skipped_but_counted() {
    let got = cells(json!({ "nbformat": 4, "cells": [
        { "cell_type": "code", "source": "a" },
        { "cell_type": "heading", "source": "b" },
        { "cell_type": "code" },
        { "cell_type": "code", "source": "d" },
    ] }));
    assert_eq!(got.unwrap().iter().map(|c| c.index).collect::<Vec<_>>(), [0, 3]);
}

#[test]
fn one_malformed_cell_does_not_drop_the_others() {
    let got = cells(json!({ "nbformat": 4, "cells": [
        { "cell_type": "code", "source": 5 },
        "not a cell",
        { "cell_type": "code", "source": ["ok", 7] },
        { "cell_type": "code", "source": "# TODO kept" },
    ] }));
    assert_eq!(got.unwrap(), [cell(3, "# TODO kept", "python")]);
}

#[test]
fn outputs_and_attachments_are_in_no_cell() {
    let got = cells(json!({ "nbformat": 4, "cells": [{
        "cell_type": "code", "source": "x = 1",
        "outputs": [{ "output_type": "stream", "text": ["# TODO in output\n"] }],
        "attachments": { "a.png": { "image/png": "TODO" } },
    }] }));
    assert_eq!(got.unwrap(), [cell(0, "x = 1", "python")]);
}

#[test]
fn what_is_not_an_nbformat_4_notebook() {
    for text in [
        "", "{", "[1,2]", "\"text\"", r#"{"cells":[]}"#,
        r#"{"nbformat":3,"worksheets":[]}"#, r#"{"nbformat":"4","cells":[]}"#,
        r#"{"nbformat":4}"#, r#"{"nbformat":4,"cells":{}}"#,
        "<<<<<<< HEAD\n{\"nbformat\":4,\"cells\":[]}\n=======\n",
    ] {
        assert!(parse(text.as_bytes()).is_none(), "{text}");
    }
    assert_eq!(parse(br#"{"nbformat":4,"cells":[]}"#), Some(vec![]));
}

#[test]
fn the_reader_gives_the_same_cells() {
    let text = json!({ "nbformat": 4, "cells": [{ "cell_type": "code", "source": "# TODO r" }] }).to_string();
    assert_eq!(parse_reader(text.as_bytes()), parse(text.as_bytes()));
    assert!(parse_reader(&b"{"[..]).is_none());
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p clippings-core --lib notebook::`
Expected: does not compile (`parse` not found).

- [ ] **Step 3: Implement `parse` and `parse_reader`**

- [ ] **Step 4: Run the tests**

Run: `cargo test -p clippings-core --lib notebook::`
Expected: PASS.

- [ ] **Step 5: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates/clippings-core/src/notebook.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): parse nbformat 4 notebooks into cells"
```

---

### Task 4: The `clippings.languages.embeddedDocuments` setting

**Files:**
- Modify: `crates/clippings-core/src/settings.rs`, `crates/clippings-core/src/config.rs`
- Modify: `extension/package.json`, `extension/src/protocol.ts`, `extension/src/config/configuration.ts`, `extension/src/importer/keys.ts`
- Test: the `tests` modules of `settings.rs` and `config.rs`; `extension/src/test/unit/configuration.test.ts`, `manifest.test.ts`, `importer.test.ts`, `protocol.test.ts`
- Modify (one `groups` literal each): `extension/src/test/unit/contextKeys.test.ts`, `expansion.test.ts`, `icons.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - Rust: `pub struct LanguageSettings { pub embedded_documents: Vec<serde_json::Value> }` (`#[serde(rename_all = "camelCase", default)]`, derives `Clone, Debug, Default, PartialEq, Serialize, Deserialize`); `Settings.languages: LanguageSettings`; `CoreConfig.embedded_documents: Vec<serde_json::Value>` (default empty), filled by `Settings::core()`.
  - TypeScript: `export interface LanguageSettings { embeddedDocuments: object[] }`; `Settings.languages: LanguageSettings`; `GROUPS` gains `'languages'`.

Decisions:
- The array elements stay untyped here (spec section 8, decision 9). A value that is not an array at all is a type error for the whole configuration object, which base spec 6.3 already handles with a warning.
- `changes_from` needs no new line: `rescan` compares `CoreConfig`, and `view` and `status` follow `rescan`. `styles` stays false, because decoration ranges do not depend on comment syntax.
- The importer maps only `todo-tree.*` keys and Todo Tree has no such setting, so `mapSetting` does not change. The key is one of Clippings' own: it joins `NEW_KEYS`, which the importer test compares with the manifest.
- Manifest: a new group `{ "title": "Languages", "order": 7, ... }` after Regex; add 1 to the `order` of every group that had 7 or more.

- [ ] **Step 1: Write the failing Rust tests**

In `settings.rs`, add to `deserializes_the_client_shape`'s JSON `"languages":{"embeddedDocuments":[{"id":"mdx","extensions":["mdx"]},7]}` and assert:

```rust
assert_eq!(s.languages.embedded_documents.len(), 2);
assert_eq!(s.core().embedded_documents, s.languages.embedded_documents);
```

Add to `change_classification`:

```rust
let mut s = base.clone();
s.languages.embedded_documents = vec![serde_json::json!({ "id": "x", "extensions": ["x"] })];
let c = s.changes_from(&base);
assert!(c.rescan && c.view && c.status && !c.styles && !c.view_mode && !c.timers);
```

`defaults_match_todo_tree` in both files already asserts `s.core() == CoreConfig::default()`; add `assert!(c.embedded_documents.is_empty());` to the one in `config.rs`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --lib settings::`
Expected: does not compile (no field `languages`).

- [ ] **Step 3: Add `LanguageSettings`, `Settings.languages`, `CoreConfig.embedded_documents` and the line in `Settings::core()`**

- [ ] **Step 4: Run the Rust tests**

Run: `cargo test -p clippings-core --lib settings:: && cargo test -p clippings-core --lib config::`
Expected: PASS.

- [ ] **Step 5: Write the failing extension tests**

- `manifest.test.ts`: rename the test to `declares 66 settings, ...`, change `65` to `66`, and add:

```ts
const embedded = settings['clippings.languages.embeddedDocuments'] as Setting & { type?: string };
assert.equal(embedded.type, 'array');
assert.deepEqual(embedded.default, []);
const titles = manifest.contributes.configuration.map((g) => g.title);
assert.equal(titles.indexOf('Languages'), titles.indexOf('Regex') + 1);
```

- `importer.test.ts`: `61 carried and 5 new`, `assert.equal(NEW_KEYS.length, 5)`.
- `configuration.test.ts`: rename `nests the five groups ...` to `nests the six groups ...`, add `languages: { embeddedDocuments: [{ id: 'mdx', extensions: ['mdx'] }] }` to its `groups`, and assert `assert.deepEqual(settings.languages.embeddedDocuments, [{ id: 'mdx', extensions: ['mdx'] }]);`. In `treats a missing group as empty ...` add `languages: undefined` and `assert.deepEqual(settings.languages, {});`.
- `protocol.test.ts`, `contextKeys.test.ts`, `expansion.test.ts`, `icons.test.ts`: add `languages: {}` to the `groups` literal each passes to `buildConfiguration`. `ConfigurationSources.groups` is a `Record<Group, unknown>`, so once `GROUPS` has `'languages'` every such literal needs the key or `typecheck` fails. Find them all with `grep -rn "groups: {" extension/src`.

- [ ] **Step 6: Run them to see them fail**

Run: `pnpm -C extension typecheck`
Expected: FAIL, `languages` does not exist on the `Settings` type.

- [ ] **Step 7: Implement the extension side**

- `protocol.ts`: `LanguageSettings` and `Settings.languages`, under the `settings.rs and config.rs` heading. In the comment above `Settings`, change "The five groups" to "The six groups".
- `configuration.ts`: `'languages'` in `GROUPS`; `languages: group<LanguageSettings>(src.groups.languages)` in `buildConfiguration`.
- `importer/keys.ts`: `'languages.embeddedDocuments'` in `NEW_KEYS`.
- `package.json`: the **Languages** group with one property:

```json
"clippings.languages.embeddedDocuments": {
  "default": [],
  "markdownDescription": "File formats whose files are scanned per region, each region with its own comment syntax. These are added to the built-in formats `vue`, `svelte`, `astro` and `html`; a descriptor with a built-in's `id` replaces it. A language is a VS Code language ID or a file extension without its dot.",
  "type": "array",
  "scope": "window",
  "items": { "type": "object", "required": ["id"], "properties": { } }
}
```

Fill `items.properties` from spec section 2.1: `id` (string), `extensions` and `languageIds` (string arrays), `baseLanguage` (string), `extraBlockComments` (array of 2-string arrays: `"items": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 }`), `frontmatter` (object, required `start` and `end`, plus `language`), `regions` (array of objects, required `element`, with `language`, `languageAttribute`, `typeAttribute`, `typeAliases` as an object of strings, `rawText` boolean). Give each a one-line `description` taken from the spec's "Meaning" column.

- [ ] **Step 8: Run the extension unit tests**

Run: `pnpm -C extension dev && pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: PASS.

- [ ] **Step 9: Commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates extension/package.json extension/src
git commit -m "feat: the clippings.languages.embeddedDocuments setting"
```

---

### Task 5: `Languages`, and compound files scanned from disk

**Files:**
- Create: `crates/clippings-core/src/languages.rs`
- Modify: `crates/clippings-core/src/lib.rs` (add `pub mod languages;`), `src/scanner.rs`, `src/walker.rs`, `src/report.rs`, `src/server/mod.rs`, `src/server/tests.rs`, `tests/golden.rs`, `examples/memprofile.rs`, `crates/clippings/src/watch.rs`
- Test: the `tests` modules of `languages.rs`, `scanner.rs`, `walker.rs`

**Interfaces:**
- Consumes: `compound::{Descriptor, Descriptors}` (Task 2), `comments::{syntax_for, CommentSyntax, SyntaxMap}` (Task 1), `CoreConfig.embedded_documents` (Task 4).
- Produces:
  - `pub struct Languages` (derives `Clone, Debug`; `Default` gives the built-in descriptors only) with `pub fn new(cfg: &CoreConfig) -> (Languages, Vec<String>)` (the warnings are `Descriptors::new`'s) and `pub fn plan(&self, path: &str, language_id: Option<&str>) -> Plan<'_>`
  - `pub enum Plan<'a> { Notebook, Compound(&'a Descriptor), Plain(Arc<CommentSyntax>) }`
  - `scanner::scan_file(fs: &dyn Fs, p: &ScanPattern, languages: &Languages, path: &Path) -> io::Result<Option<Vec<Todo>>>`
  - `scanner::scan_file_with(s: &mut Searcher, fs: &dyn Fs, p: &ScanPattern, languages: &Languages, path: &Path) -> io::Result<Option<Vec<Todo>>>`
  - `walker::walk_and_scan(cfg: &CoreConfig, roots: &[PathBuf], pattern: &ScanPattern, languages: &Languages, fs: Arc<dyn Fs>, cancel: &AtomicBool) -> Result<WalkOutcome, CoreError>`
  - `Server` gains `languages: Arc<Languages>` and `language_warnings: Vec<String>`, both set in `Server::new` and in `rebuild_scan_state`.

Decisions:
- `plan` rules, in order: a path ending in `.ipynb` (ignoring ASCII case) with `language_id == None` is `Notebook`; else a descriptor from `Descriptors::find` is `Compound`; else `Plain(syntax_for(path))`. A user descriptor that claims the `ipynb` extension does not change the first rule.
- In this task `scan_file_with` treats `Plan::Notebook` like `Plain` (Task 6 replaces that arm), so the task stands alone.
- `Compound` at or under `HEAP_LIMIT`: read, `decode`, `descriptor.map(&text)`, scan once. Above it: stream as today with `SyntaxMap::single(descriptor.base())`.
- `scan_report` and the CLI's `watch::run` build `Languages::new(cfg)` themselves and log each warning with `tracing::warn!`.
- The server's worker thread gets a clone of the `Arc<Languages>`, next to the pattern.

- [ ] **Step 1: Write the failing tests in `languages.rs`**

```rust
fn langs(user: serde_json::Value) -> (Languages, Vec<String>) {
    Languages::new(&CoreConfig {
        embedded_documents: user.as_array().unwrap().clone(),
        ..Default::default()
    })
}

#[test]
fn plan_picks_notebook_compound_or_plain() {
    let (l, _) = langs(json!([{ "id": "nb", "extensions": ["ipynb"], "baseLanguage": "py" }]));
    assert!(matches!(l.plan("/w/a.ipynb", None), Plan::Notebook));
    assert!(matches!(l.plan("/w/A.IPYNB", None), Plan::Notebook));
    // Opened in the text editor: not a notebook scan.
    assert!(!matches!(l.plan("/w/a.ipynb", Some("json")), Plan::Notebook));
    assert!(matches!(l.plan("/w/a.vue", None), Plan::Compound(d) if d.id == "vue"));
    assert!(matches!(l.plan("untitled:Untitled-1", Some("svelte")), Plan::Compound(d) if d.id == "svelte"));
    assert!(matches!(l.plan("/w/a.ts", Some("typescript")), Plan::Plain(s) if s.line == ["//"]));
    assert!(matches!(l.plan("/w/a.unknown", None), Plan::Plain(s) if s.line.is_empty()));
}

#[test]
fn new_returns_the_descriptor_warnings() {
    let (_, w) = langs(json!([{ "id": "x" }]));
    assert_eq!(w, [r#"languages.embeddedDocuments[0] (id "x"): extensions or languageIds is required"#]);
    assert!(matches!(Languages::default().plan("a.html", None), Plan::Compound(_)));
}
```

- [ ] **Step 2: Write the failing tests in `scanner.rs`**

Existing `scan_file` and `scan_file_with` calls in this module gain `&Languages::default()`. Add:

```rust
fn scan_disk(name: &str, body: &str) -> Vec<Todo> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    let p = build(&CoreConfig::default()).unwrap();
    scan_file(&crate::fs::NativeFs, &p, &Languages::default(), &path).unwrap().unwrap()
}

fn afters(t: &[Todo]) -> Vec<&str> {
    t.iter().map(|t| t.after.as_str()).collect()
}

#[test]
fn a_vue_file_on_disk_is_scanned_per_region() {
    let t = scan_disk(
        "a.vue",
        "<template>\n<!-- TODO in template -->\n</template>\n<script lang=\"ts\">\n/* FIXME in script */\n</script>\n<style>\n/* HACK in style */\n</style>\n",
    );
    assert_eq!(afters(&t), ["in template", "in script", "in style"]);
    assert_eq!(t[1].start.line, 4);
}

#[test]
fn an_astro_expression_comment_loses_its_closer() {
    let t = scan_disk("a.astro", "---\n// TODO front\n---\n<ul>\n{/* FIXME expr */}\n</ul>\n");
    assert_eq!(afters(&t), ["front", "expr"]);
}

#[test]
fn byte_offsets_pick_the_region_after_non_ascii_text() {
    // The match starts on the region's first byte. The closer is stripped only
    // at the end of a line, so the comment ends its line.
    let t = scan_disk("a.html", "<p>ééé — ünïcödé</p><script>/* TODO x */\n</script>\n");
    assert_eq!(afters(&t), ["x"]);
    // UTF-16 column of `/*`: the 28 characters before it are one unit each,
    // though they take 39 bytes.
    assert_eq!(t[0].start.character, 28);
}

#[test]
fn a_utf16_compound_file_is_decoded_before_it_is_parsed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.vue");
    let mut bytes = vec![0xFF, 0xFE];
    for u in "<script>\n/* TODO wide */\n</script>\n".encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path, bytes).unwrap();
    let p = build(&CoreConfig::default()).unwrap();
    let t = scan_file(&crate::fs::NativeFs, &p, &Languages::default(), &path).unwrap().unwrap();
    assert_eq!(afters(&t), ["wide"]);
}

#[test]
fn a_compound_file_over_the_heap_limit_uses_the_base_syntax() {
    let mut body = "<script>\n/* TODO big */\n".to_string();
    let filler = format!("{}\n", "a".repeat(1023));
    while body.len() <= HEAP_LIMIT {
        body.push_str(&filler);
    }
    let t = scan_disk("big.vue", &body);
    // Streamed with html for the whole file: found, with the closer left in.
    assert_eq!(afters(&t), ["big */"]);
}
```

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p clippings-core --lib languages::`
Expected: does not compile (`Languages` not found).

- [ ] **Step 4: Implement `languages.rs`**

- [ ] **Step 5: Change `scan_file`, `scan_file_with` and `walk_and_scan` to the signatures above**

- [ ] **Step 6: Update every caller**

`report.rs`, `crates/clippings/src/watch.rs`, `tests/golden.rs`, `examples/memprofile.rs`, the two tests in `walker.rs`, and `server/mod.rs` (`Server::new`, `rebuild_scan_state`, `full_rescan`, `rescan_disk_file`, `rewalk_dir`). Find them with `grep -rn "walk_and_scan(\|scan_file(" crates`. In tests that have no settings, pass `&Languages::default()`.

- [ ] **Step 7: Run all Rust tests**

Run: `cargo test --all --locked`
Expected: PASS. The golden snapshots do not change: the golden fixture has no compound files until Task 10.

- [ ] **Step 8: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates
git commit -m "feat(core): scan vue, svelte, astro and html files per region"
```

---

### Task 6: `Todo.cell`, and notebooks scanned from disk

**Files:**
- Modify: `crates/clippings-core/src/model.rs`, `src/scanner.rs`, `crates/clippings/src/main.rs`
- Modify (struct literals only, add `cell: None`): `src/index.rs`, `src/status.rs`, `src/decorations.rs`, `src/view/tests.rs`
- Test: the `tests` modules of `model.rs` (new), `scanner.rs`, `server/tests.rs`; `crates/clippings/tests/cli.rs`

**Interfaces:**
- Consumes: `notebook::{parse, parse_reader, Cell}` (Task 3), `Plan::Notebook` (Task 5), `comments::syntax_for_language` (Task 1).
- Produces: `Todo.cell: Option<u32>`, the 0-based cell index, with `#[serde(default, skip_serializing_if = "Option::is_none")]`. It is `Some` only on todos from a notebook read from disk; their positions are relative to the cell.

Decisions:
- `cell` is left out of the JSON when it is `None`, so `clippings scan --json` and the snapshots do not change for other files. It appears as `"cell": N` on notebook todos.
- `Notebook` at or under `HEAP_LIMIT`: `fs.read`, `decode` (a NUL byte still means binary, `Ok(None)`), `notebook::parse`. Above it: `notebook::parse_reader(fs.open(path)?)`, UTF-8 only.
- For each cell, scan `cell.text` with the reused searcher and `SyntaxMap::single(syntax_for_language(&cell.language).unwrap_or_else(CommentSyntax::none))`, then set `cell = Some(cell.index)` on its todos. Results stay in cell order.
- When parsing gives `None`: `tracing::debug!("{path}: not an nbformat 4 notebook, scanning as text")` and take the `Plain` path, including its rule for files above the limit. No todo from that path has a cell.
- A notebook that parses but holds no todo is `Ok(Some(vec![]))`, so the walk still counts it as seen.
- CLI text output for a todo with a cell: `<path>:cell <N>:<line>:<column>: <tag> <after>`, with `N` counted from 1.

- [ ] **Step 1: Write the failing tests**

In `model.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_is_left_out_of_json_when_absent() {
        let p = Position { line: 0, character: 0 };
        let mut t = Todo {
            start: p, end: p, text_end: p, tag_start: None, tag_end: None, tag: "TODO".into(),
            sub_tag: None, before: String::new(), after: String::new(), extra_lines: vec![], cell: None,
        };
        assert!(serde_json::to_value(&t).unwrap().get("cell").is_none());
        t.cell = Some(2);
        assert_eq!(serde_json::to_value(&t).unwrap()["cell"], 2);
        let back: Todo = serde_json::from_str(r#"{"start":{"line":0,"character":0},"end":{"line":0,"character":0},"textEnd":{"line":0,"character":0},"tagStart":null,"tagEnd":null,"tag":"","subTag":null,"before":"","after":"","extraLines":[]}"#).unwrap();
        assert_eq!(back.cell, None);
    }
}
```

In `scanner.rs` (reusing `scan_disk` and `afters` from Task 5):

```rust
fn notebook_json() -> String {
    serde_json::json!({
        "nbformat": 4, "nbformat_minor": 5, "metadata": { "language_info": { "name": "python" } },
        "cells": [
            { "cell_type": "code", "source": ["x = 1\n", "# TODO cell one\n"],
              "outputs": [{ "output_type": "stream", "text": ["# TODO in an output\n"] }] },
            { "cell_type": "markdown", "source": "FIXME in markdown\n\n<!-- HACK md comment -->" },
            { "cell_type": "raw", "source": "// XXX raw" },
            { "cell_type": "code", "source": "y = 2  # BUG last", "metadata": { "vscode": { "languageId": "r" } } },
        ],
    })
    .to_string()
}

#[test]
fn a_notebook_on_disk_is_scanned_cell_by_cell() {
    let t = scan_disk("nb.ipynb", &notebook_json());
    assert_eq!(afters(&t), ["cell one", "in markdown", "md comment", "raw", "last"]);
    assert_eq!(t.iter().map(|t| t.cell).collect::<Vec<_>>(), [Some(0), Some(1), Some(1), Some(2), Some(3)]);
    // Positions are relative to the cell.
    assert_eq!((t[0].start.line, t[0].start.character), (1, 0));
    assert_eq!(t[2].start.line, 2);
    assert_eq!((t[4].start.line, t[4].start.character), (0, 7));
}

#[test]
fn notebook_continuation_lines_use_the_cell_language() {
    let nb = serde_json::json!({ "nbformat": 4, "cells": [
        { "cell_type": "code", "source": "# TODO first\n#   second\n" },
    ] });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nb.ipynb");
    std::fs::write(&path, nb.to_string()).unwrap();
    let p = build(&CoreConfig {
        regex: r"(#)\s*($TAGS).*(\n\s*#\s{2,}.*)*".into(),
        ..Default::default()
    })
    .unwrap();
    let t = scan_file(&crate::fs::NativeFs, &p, &Languages::default(), &path).unwrap().unwrap();
    assert_eq!(t[0].extra_lines, vec![ExtraLine { line: 1, text: "second".into() }]);
}

#[test]
fn a_notebook_that_does_not_parse_is_scanned_as_text() {
    let t = scan_disk("nb.ipynb", "<<<<<<< HEAD\n# TODO conflict\n=======\n");
    assert_eq!(afters(&t), ["conflict"]);
    assert_eq!((t[0].cell, t[0].start.line), (None, 1));
    assert!(scan_disk("empty.ipynb", r#"{"nbformat":4,"cells":[]}"#).is_empty());
}

#[test]
fn a_notebook_over_the_heap_limit_is_parsed_from_the_reader() {
    let nb = serde_json::json!({ "nbformat": 4, "cells": [{
        "cell_type": "code", "source": "# TODO big notebook",
        "outputs": [{ "output_type": "stream", "text": "a".repeat(HEAP_LIMIT + 1) }],
    }] });
    let t = scan_disk("big.ipynb", &nb.to_string());
    assert_eq!(afters(&t), ["big notebook"]);
    assert_eq!((t[0].cell, t[0].start.line), (Some(0), 0));
}
```

In `server/tests.rs` (Review Focus 1), following the file's existing `workspace`, `server`, `events` and `afters` helpers and the way its other file-event tests settle the first walk:

```rust
#[test]
fn a_file_event_rescans_a_closed_notebook_by_cell() {
    let (_t, root) = workspace();
    let nb = root.join("nb.ipynb");
    let body = |text: &str| json!({ "nbformat": 4, "cells": [
        { "cell_type": "code", "source": "x = 1" },
        { "cell_type": "code", "source": text,
          "outputs": [{ "output_type": "stream", "text": "# TODO output" }] },
    ] }).to_string();
    write(&nb, &body("# TODO before"));
    // ... start the server and apply the first walk as the neighbouring tests do ...
    assert_eq!(afters(&s, &nb), Some(vec!["before".to_string()]));
    write(&nb, &body("# TODO after"));
    events(&mut s, &[(&nb, p::FILE_CHANGED)]);
    assert_eq!(afters(&s, &nb), Some(vec!["after".to_string()]));
    assert_eq!(s.index.disk(&nb).unwrap()[0].cell, Some(1));
}
```

In `crates/clippings/tests/cli.rs`:

```rust
#[test]
fn scan_reports_notebook_todos_by_cell() {
    let t = tempfile::tempdir().unwrap();
    let nb = serde_json::json!({ "nbformat": 4, "cells": [
        { "cell_type": "markdown", "source": "intro" },
        { "cell_type": "code", "source": "x = 1\n# TODO two" },
    ] });
    std::fs::write(t.path().join("nb.ipynb"), nb.to_string()).unwrap();
    std::fs::write(t.path().join("a.ts"), "// TODO plain\n").unwrap();
    let out = bin().args(["scan", "--json"]).arg(t.path()).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"][0]["path"], "a.ts");
    assert!(v["files"][0]["todos"][0].get("cell").is_none());
    assert_eq!(v["files"][1]["path"], "nb.ipynb");
    assert_eq!(v["files"][1]["todos"][0]["cell"], 1);
    assert_eq!(v["files"][1]["todos"][0]["start"]["line"], 1);
    let text = bin().arg("scan").arg(t.path()).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&text.stdout),
        "a.ts:1:1: TODO plain\nnb.ipynb:cell 2:2:1: TODO two\n"
    );
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --lib model::`
Expected: does not compile (no field `cell`).

- [ ] **Step 3: Add `Todo.cell` and `cell: None` to every `Todo { .. }` literal**

Find them with `grep -rn "Todo {" crates --include="*.rs"`.

- [ ] **Step 4: Implement the `Plan::Notebook` arm of `scan_file_with`**

- [ ] **Step 5: Print the cell in the CLI's text output (`main.rs`)**

- [ ] **Step 6: Run all Rust tests**

Run: `cargo test --all --locked`
Expected: PASS.

- [ ] **Step 7: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates
git commit -m "feat(core): scan notebooks on disk cell by cell"
```

---

### Task 7: The cell index in the view and the `reveal` command; protocol version 2

**Files:**
- Modify: `crates/clippings-core/src/view/mod.rs`, `view/place.rs`, `view/shape.rs`, `view/render.rs`, `view/export.rs`, `crates/clippings-core/src/lib.rs`
- Modify: `extension/src/protocol.ts`, `extension/src/tree/items.ts`
- Modify (version literals): `crates/clippings-core/src/protocol.rs` (tests), `src/server/tests.rs`, `tests/server.rs`, `crates/clippings/tests/cli.rs`, `crates/clippings/tests/lsp.rs`, `extension/src/test/unit/serverResolution.test.ts`, `extension/src/test/integration/server.test.ts`, `scripts/smoke-tillix.py`, `scripts/memprofile.py`
- Test: `crates/clippings-core/src/view/tests.rs`, `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Consumes: `Todo.cell` (Task 6).
- Produces:
  - `TodoData.cell_index: Option<u32>`, next to the existing `cell: bool`. `cell` keeps its meaning (the todo came from an open cell buffer); `cell_index` is set only for a disk notebook todo.
  - `NodeCommand::Reveal { uri: String, position: Position, cell: Option<u32> }`, always serialised (`"cell": null` or a number).
  - TypeScript: `{ kind: 'reveal'; uri: string; position: Position; cell: number | null }`; `PROTOCOL_VERSION = 2` on both sides.
  - `treeItem` passes `[command.uri, command.position, command.cell]` to `clippings.revealInFile`.

Decisions:
- Own key of a todo with a cell index: `t:c<cell>:<line>:<column>` under a file node, `t:<uri>:c<cell>:<line>:<column>` elsewhere. Extra-line nodes copy `cell_index` from their todo.
- `SortKey` gains `cell: Option<u32>`; `by_location` compares path, then cell, then position, then ID.
- Export key: `cell N line L`, or `cell N line L:C` when two todos of the same file and the same cell share a line, with `N = cell_index + 1`. In the tags-only export the file prefix applies as for any disk todo: `<file> cell N line L`. Open-cell todos keep their URI prefix.

- [ ] **Step 1: Write the failing view tests**

`todo()` in `view/tests.rs` gains `cell: None`. Add:

```rust
fn cell_todo(cell: u32, line: u32, tag: &str, after: &str) -> Todo {
    Todo { cell: Some(cell), ..todo(line, tag, after) }
}

fn closed_notebook() -> Fixture {
    // Given out of order: placement and sorting must not rely on input order.
    Fixture::new().file(
        "/w/nb.ipynb",
        vec![
            cell_todo(2, 0, "TODO", "third cell"),
            cell_todo(0, 5, "TODO", "first cell, line six"),
            cell_todo(0, 0, "FIXME", "first cell, line one"),
            cell_todo(1, 0, "TODO", "second cell"),
        ],
    )
}

#[test]
fn closed_notebook_todos_have_cell_ids_and_sort_by_cell() {
    let v = closed_notebook().build(&quiet());
    let file = "w:file:///w/f:/w/nb.ipynb";
    assert_eq!(
        ids(&v, Some(file)),
        [format!("{file}/t:c0:0:0"), format!("{file}/t:c0:5:0"), format!("{file}/t:c1:0:0"), format!("{file}/t:c2:0:0")]
    );
    // Same line and column in two cells: two nodes.
    assert_eq!(labels(&v, Some(file)).len(), 4);
}

#[test]
fn tags_only_ids_of_cell_todos_carry_the_uri_and_the_cell() {
    let mut s = quiet();
    s.tree.tags_only = true;
    let v = closed_notebook().build(&s);
    assert!(ids(&v, None).contains(&"t:file:///w/nb.ipynb:c1:0:0".to_string()));
}

#[test]
fn the_reveal_command_carries_the_cell() {
    let v = closed_notebook().build(&quiet());
    let node = &v.nodes["w:file:///w/f:/w/nb.ipynb/t:c1:0:0"];
    assert_eq!(
        node.command,
        Some(NodeCommand::Reveal { uri: "file:///w/nb.ipynb".into(), position: pos(0, 0), cell: Some(1) })
    );
    let plain = Fixture::new().file("/w/a.ts", vec![todo(3, "TODO", "x")]).build(&quiet());
    let node = &plain.nodes["w:file:///w/f:/w/a.ts/t:3:0"];
    assert!(matches!(node.command, Some(NodeCommand::Reveal { cell: None, .. })));
    assert_eq!(serde_json::to_value(node).unwrap()["command"]["cell"], serde_json::Value::Null);
}

#[test]
fn export_keys_name_the_cell() {
    let mut f = closed_notebook();
    f.files[0].1.push(Todo { start: pos(0, 9), ..cell_todo(1, 0, "HACK", "same line") });
    let v = f.build(&quiet());
    let keys: Vec<String> = export_value(&v, false)["w"]["nb.ipynb"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["cell 1 line 1", "cell 1 line 6", "cell 2 line 1:1", "cell 2 line 1:10", "cell 3 line 1"]);
    let mut s = quiet();
    s.tree.tags_only = true;
    let tags_only = export_value(&closed_notebook().build(&s), true);
    assert!(tags_only.as_object().unwrap().contains_key("/w/nb.ipynb cell 3 line 1"));
}

#[test]
fn extra_lines_of_a_cell_todo_reveal_in_the_same_cell() {
    let mut t = cell_todo(4, 0, "TODO", "first");
    t.extra_lines = vec![ExtraLine { line: 1, text: "second".into() }];
    let v = Fixture::new().file("/w/nb.ipynb", vec![t]).build(&quiet());
    let extra = &v.nodes["w:file:///w/f:/w/nb.ipynb/t:c4:0:0/x:0"];
    assert!(matches!(extra.command, Some(NodeCommand::Reveal { cell: Some(4), .. })));
}
```

Check the root and file IDs these tests assume against `notebook_cells_with_todos_at_the_same_position_both_appear` in the same file, which uses the same shape. Existing tests that build or match `NodeCommand::Reveal { uri, position }` gain `cell: None` or `..`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --lib view::`
Expected: does not compile (no field `cell` on `NodeCommand::Reveal`).

- [ ] **Step 3: Implement `cell_index` in `mod.rs`, `place.rs`, `shape.rs`, `render.rs`, `export.rs`**

In `place.rs`, `cell_index` is `t.cell` when `sourced.buffer_uri` is `None`, else `None`.

- [ ] **Step 4: Run the view tests**

Run: `cargo test -p clippings-core --lib view::`
Expected: PASS, including the existing open-cell test, whose IDs and export keys do not change.

- [ ] **Step 5: Bump the protocol version and mirror the command**

- `crates/clippings-core/src/lib.rs`: `PROTOCOL_VERSION: u32 = 2`.
- `extension/src/protocol.ts`: `PROTOCOL_VERSION = 2` and `cell: number | null` on the `reveal` command.
- `extension/src/tree/items.ts`: `arguments: [command.uri, command.position, command.cell]`.
- Update every literal that stands for the current version. Find them with `grep -rn "protocolVersion\|protocol_version" crates extension/src scripts`. Change `1` to `2` where the test wants a matching client or server (the `initializationOptions` in `tests/server.rs`, `server/tests.rs`, `protocol.rs`, `tests/lsp.rs`; `assert_eq!(v["protocolVersion"], 2)` in `tests/cli.rs`; the fake probes in `serverResolution.test.ts` and `server.test.ts` that are meant to be accepted). Leave `0` and `99`, which test a mismatch. Also change `"protocolVersion": 1` to `2` in the `initialize` request of `scripts/smoke-tillix.py` and `scripts/memprofile.py`: no test runs these scripts, and with the old literal the server rejects their handshake. `scripts/dist/check.sh` reads the value from `protocol.ts` and needs no change.

- [ ] **Step 6: Pin the mirror in `extension/src/test/unit/protocol.test.ts`**

In `children nodes carry exactly the ViewNode fields`, after the existing assertions, walk down to a todo node of `a.ts` and add:

```ts
assert.deepEqual(keys(todo.command), ['cell', 'kind', 'position', 'uri']);
assert.equal((todo.command as { cell: unknown }).cell, null);
```

- [ ] **Step 7: Run everything**

Run: `cargo test --all --locked && pnpm -C extension dev && pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: PASS.

- [ ] **Step 8: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates extension/src scripts/smoke-tillix.py scripts/memprofile.py
git commit -m "feat: notebook todos carry their cell to the tree; protocol version 2"
```

---

### Task 8: Open documents and descriptor warnings in the server

**Files:**
- Modify: `crates/clippings-core/src/documents.rs`, `crates/clippings-core/src/server/mod.rs`
- Modify (struct literal only, add `language_id: String::new()`): `crates/clippings-core/examples/memprofile.rs`
- Test: `crates/clippings-core/tests/server.rs`

**Interfaces:**
- Consumes: `Languages::plan`, `Plan`, `Server.languages`, `Server.language_warnings` (Task 5); `syntax_for_language`, `SyntaxMap` (Task 1); `scheme` from `uri.rs`.
- Produces: `Document.language_id: String`, stored from `didOpen`. No new messages.

Decisions:
- `scan_document` picks its map in this order:
  1. URI scheme `vscode-notebook-cell`: `SyntaxMap::single(syntax_for_language(&doc.language_id).unwrap_or_else(CommentSyntax::none))`. Descriptors do not apply to cells.
  2. Otherwise `self.languages.plan(&path, Some(&doc.language_id))`, where `path` is the document's path or, without one, its URI as today. `Compound(d)` gives `d.map(doc.text.as_bytes())`, `Plain(s)` gives `SyntaxMap::single(s)`. Passing `Some` even for an empty ID keeps a `.ipynb` opened in the text editor from being planned as a notebook; if `Plan::Notebook` is returned anyway, treat it as no syntax.
- `send_status` adds `self.language_warnings` to `warnings`, after the colour warnings.
- Nothing changes in `index.rs`: open cell buffers shadow the disk result by path, and `didClose` already rescans the disk file once the last buffer for that path is gone.

- [ ] **Step 1: Write the failing integration tests in `tests/server.rs`**

Use the file's `Client`, `settings()`, `workspace()`, `labels()` helpers. Add two small helpers next to them. `file_todos` reads the children first and waits for `clippings/treeChanged` only when the file node does not yet have `want` todos. The existing notebook test waits before every look; that order would hang here for 10 seconds and panic, because `settled_top()` (and the explicit `c.expect("clippings/treeChanged", ..)` in the descriptor test) has already consumed the only notification.

```rust
/// Children of the first top-level node's child labelled `file`, once it shows `want` todos.
fn file_todos(c: &mut Client, file: &str, want: usize) -> Vec<Value> {
    loop {
        let root_id = c.children(None)["nodes"][0]["id"].as_str().unwrap().to_string();
        let files = c.children(Some(&root_id));
        let node = files["nodes"].as_array().unwrap().iter().find(|n| n["label"] == file);
        if let Some(id) = node.and_then(|n| n["id"].as_str()) {
            let todos = c.children(Some(id))["nodes"].as_array().unwrap().clone();
            if todos.len() == want {
                return todos;
            }
        }
        // Not there yet: only now wait for the next change, then look again.
        c.expect("clippings/treeChanged", |_| true);
    }
}

fn notebook(cells: Value) -> String {
    json!({ "nbformat": 4, "metadata": { "language_info": { "name": "python" } }, "cells": cells }).to_string()
}
```

Tests:

```rust
#[test]
fn a_closed_notebook_lists_its_cell_todos_with_a_cell_index() {
    let (_t, root) = workspace();
    std::fs::write(root.join("nb.ipynb"), notebook(json!([
        { "cell_type": "markdown", "source": "intro" },
        { "cell_type": "code", "source": "x = 1\n# TODO in cell two",
          "outputs": [{ "output_type": "stream", "text": "# TODO in output" }] },
    ]))).unwrap();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    let todos = file_todos(&mut c, "nb.ipynb", 1);
    assert_eq!(todos[0]["label"], "TODO in cell two");
    assert_eq!(todos[0]["command"]["cell"], 1);
    assert_eq!(todos[0]["command"]["position"], json!({ "line": 1, "character": 0 }));
    assert_eq!(todos[0]["command"]["uri"], file_uri(&root.join("nb.ipynb")));
    c.shutdown();
}

#[test]
fn opening_notebook_cells_replaces_the_disk_result_and_closing_restores_it() {
    // Disk: one cell with "# TODO on disk". Open that cell as
    // vscode-notebook-cell:<path>#c1 with text "# TODO in buffer".
    // 1. Before didOpen: labels == ["TODO on disk"], command.cell == 0.
    // 2. After didOpen:  labels == ["TODO in buffer"] (one node, no duplicate),
    //    command.cell == null, command.uri == the cell URI.
    // 3. After didClose: labels == ["TODO on disk"], command.cell == 0.
}

#[test]
fn an_open_notebook_cell_uses_its_language_id() {
    // settings: regex.regex = r"(#|//)\s*($TAGS).*(\n\s*(#|//)\s{2,}.*)*"
    // didOpen vscode-notebook-cell:<root>/nb.ipynb#c1, languageId "python",
    //   text "# TODO first\n#   second\n"
    // The todo node has one child whose label is "second" (today: "#   second").
}

#[test]
fn an_open_vue_buffer_is_scanned_per_region_by_extension_and_by_language_id() {
    // didOpen file:<root>/c.vue, languageId "plaintext",
    //   text "<script>\n/* TODO by extension */\n</script>\n"  -> label "TODO by extension"
    // settings general.schemes includes "untitled" by default:
    // didOpen untitled:Untitled-1, languageId "vue",
    //   text "<script>\n/* FIXME by language */\n</script>\n" -> a top-level file node
    //   whose todo label is "FIXME by language"
}

#[test]
fn a_notebook_opened_as_text_is_scanned_as_plain_text() {
    // Disk nb.ipynb with one code cell "# TODO cell". didOpen file:<root>/nb.ipynb,
    // languageId "json", text = the same JSON pretty-printed.
    // The file node's todo has command.cell == null and command.position.line > 0
    // (a JSON line number), so decorations fit the text editor.
}

#[test]
fn an_open_file_buffer_resolves_its_syntax_by_path() {
    // didOpen file:<root>/o.ts (not on disk), languageId "typescript",
    //   text "/* TODO x */\n"
    // The file node o.ts has one todo whose label is "TODO x": the closer is
    // stripped, as it is for the same text scanned from disk. The language ID
    // of an ordinary file: buffer must not replace the lookup by path.
}

#[test]
fn a_bad_descriptor_warns_and_the_others_still_apply() {
    let (_t, root) = workspace();
    std::fs::write(root.join("n.tpl"), "<script>\n/* TODO in tpl */\n</script>\n").unwrap();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    assert_eq!(file_todos(&mut c, "n.tpl", 1)[0]["label"], "TODO in tpl */");
    c.drain();
    let mut s = settings();
    s["languages"] = json!({ "embeddedDocuments": [
        { "id": "bad" },
        { "id": "tpl", "extensions": ["tpl"], "baseLanguage": "html",
          "regions": [{ "element": "script", "language": "javascript", "rawText": true }] },
    ] });
    c.notify("clippings/configure", s);
    let st = c.expect("clippings/status", |st| st["warnings"].as_array().is_some_and(|w| !w.is_empty()));
    assert_eq!(
        st["warnings"],
        json!([r#"languages.embeddedDocuments[0] (id "bad"): extensions or languageIds is required"#])
    );
    // The configure rescanned: the label lost its closer.
    c.expect("clippings/treeChanged", |_| true);
    assert_eq!(file_todos(&mut c, "n.tpl", 1)[0]["label"], "TODO in tpl");
    c.shutdown();
}

#[test]
fn a_bad_descriptor_at_startup_warns_too() {
    // Client::start with the same `languages` in the initial settings:
    // the first status whose scanning is false carries the same warning.
}
```

Write the six commented tests out in full in the style of `two_notebook_cells_with_todos_at_the_same_position_both_show`, with exactly the assertions the comments state.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core --test server`
Expected: `a_closed_notebook_lists_its_cell_todos_with_a_cell_index` and `an_open_file_buffer_resolves_its_syntax_by_path` pass already (Tasks 6 and 7; the second is a guard that must keep passing after Step 3). The open-buffer and warning tests FAIL: labels keep `*/` or `#`, and `warnings` is empty.

- [ ] **Step 3: Store `language_id` on `Document` (set in the `DID_OPEN` handler) and pick the map in `scan_document`**

`Document` is built as a struct literal in more than one place. Find every one with `grep -rn "Document {" crates --include="*.rs"` (`VersionedDocument` is another type; skip it). The `DID_OPEN` handler in `server/mod.rs` sets the field from `TextDocumentItem.language_id`; `examples/memprofile.rs` sets `language_id: String::new()`. Without the second edit the example does not compile and `cargo test --all` and `cargo clippy --all-targets` fail.

- [ ] **Step 4: Add `language_warnings` to `send_status`**

- [ ] **Step 5: Run all Rust tests**

Run: `cargo test --all --locked`
Expected: PASS.

- [ ] **Step 6: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates
git commit -m "feat(server): per-region and per-cell syntax for open documents, descriptor warnings"
```

---

### Task 9: Reveal a closed notebook's todo in its cell

**Files:**
- Modify: `extension/src/tree/open.ts`, `extension/src/commands/navigation.ts`
- Test: `extension/src/test/integration/notebook.test.ts`

**Interfaces:**
- Consumes: `clippings.revealInFile` arguments `[uri, position, cell]` from `treeItem` (Task 7); the server's `reveal` command with `cell` (Tasks 7 and 8).
- Produces: `export async function revealInFile(flash: LineFlash, uri: unknown, position: unknown, cell?: unknown): Promise<void>`.

Decisions:
- `cell` counts only when it is a non-negative integer (`typeof cell === 'number' && Number.isInteger(cell) && cell >= 0`). Anything else takes the existing `vscode.open` path unchanged.
- With a cell: `openNotebookDocument(target)`. If `cell >= notebook.cellCount` (stale index), `showNotebookDocument(notebook)` with no selection and return. Otherwise `showNotebookDocument(notebook, { selections: [new vscode.NotebookRange(cell, cell + 1)] })`.
- Then, if the position's line is inside the cell document (`line < document.lineCount`), `showTextDocument(notebook.cellAt(cell).document, { selection })` and flash that editor. If the line is past the cell's end, stop with the cell selected.
- Wrap the `showTextDocument` step in `try`/`catch` and log nothing: when it fails the cell stays selected, which is the spec's fallback.
- If `openNotebookDocument` rejects (the file is gone, or is not a notebook), fall back to the existing `vscode.open` path so the click still opens something.

- [ ] **Step 1: Write the failing integration tests**

Add a second `describe('closed notebooks', ...)` to `notebook.test.ts`, with the same `before`/`after` shape as the first (delete the file, wait for `DEFAULT_TREE`). Use a new path, `workspacePath('closed.ipynb')`.

```ts
const CLOSED = {
  cells: [
    {
      cell_type: 'code', execution_count: 1, metadata: {}, source: ['# TODO cell one\n', 'x = 1\n'],
      outputs: [{ output_type: 'stream', name: 'stdout', text: ['# TODO in an output\n'] }],
    },
    { cell_type: 'markdown', metadata: {}, source: ['FIXME in markdown'] },
    { cell_type: 'code', execution_count: null, metadata: {}, outputs: [], source: ['y = 2\n', '# HACK third cell\n'] },
  ],
  metadata: { language_info: { name: 'python' } },
  nbformat: 4,
  nbformat_minor: 5,
};
const CLOSED_TREE = [...DEFAULT_TREE, '  closed.ipynb', '    TODO cell one', '    FIXME in markdown', '    HACK third cell'];

it('lists a notebook on disk by cell without opening it', async () => {
  writeFileSync(path, JSON.stringify(CLOSED));
  await treeBecomes(api, CLOSED_TREE);
  assert.equal(vscode.workspace.notebookDocuments.some((n) => n.uri.fsPath === path), false);
  const todo = await itemAt(api, 'workspace', 'closed.ipynb', 'HACK third cell');
  assert.deepEqual(todo.command?.arguments.slice(1), [{ line: 1, character: 0 }, 2]);
});

it('opens a clicked todo in its cell with the cursor on its line', async () => {
  const todo = await itemAt(api, 'workspace', 'closed.ipynb', 'HACK third cell');
  assert.ok(todo.command);
  await vscode.commands.executeCommand(todo.command.command, ...todo.command.arguments);
  const editor = await waitFor('the notebook editor', () => vscode.window.activeNotebookEditor, [vscode.window.onDidChangeActiveNotebookEditor]);
  assert.equal(editor.notebook.uri.fsPath, path);
  assert.deepEqual([editor.selections[0]?.start, editor.selections[0]?.end], [2, 3]);
  const cell = editor.notebook.cellAt(2).document;
  const text = vscode.window.activeTextEditor;
  assert.equal(text?.document.uri.toString(), cell.uri.toString());
  assert.equal(text?.selection.active.line, 1);
  assert.deepEqual(api.test.tree.lastFlash(), { uri: cell.uri.toString(), line: 1 });
  // The open cells take over from the disk result without duplicates.
  await treeBecomes(api, CLOSED_TREE);
});

it('shows the notebook without a selection when the cell index is stale', async () => {
  await vscode.commands.executeCommand('workbench.action.closeAllEditors');
  await vscode.commands.executeCommand('clippings.revealInFile', vscode.Uri.file(path).toString(), { line: 0, character: 0 }, 99);
  const editor = await waitFor('the notebook editor', () => vscode.window.activeNotebookEditor, [vscode.window.onDidChangeActiveNotebookEditor]);
  assert.equal(editor.notebook.uri.fsPath, path);
  // A line past the cell's end selects the cell only, and does not throw.
  await vscode.commands.executeCommand('clippings.revealInFile', vscode.Uri.file(path).toString(), { line: 500, character: 0 }, 1);
  assert.equal(vscode.window.activeNotebookEditor?.selections[0]?.start, 1);
});
```

`waitFor` in `helpers.ts` runs its check once and again only when one of the listed events fires, so the list must not be empty: with `[]` a notebook editor that becomes active just after the command returns is never seen and the test times out after 15 seconds. End the `describe` by closing all editors before `after` deletes the file. If `tree.test.ts` or `commands.test.ts` assert the full `arguments` array of `clippings.revealInFile`, add the trailing `null`.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:integration`
Expected: the first new test PASSES (the server already lists the notebook). The second FAILS: `vscode.open` shows the notebook without selecting cell 2, so the selection or the active text editor assertion fails.

- [ ] **Step 3: Implement the cell branch in `revealInFile`; pass the third argument in `navigation.ts`**

`registerCommand('clippings.revealInFile', (uri: unknown, position: unknown, cell: unknown) => revealInFile(flash, uri, position, cell))`.

- [ ] **Step 4: Run the integration tests on stable**

Run: `pnpm -C extension build && pnpm -C extension test:integration`
Expected: PASS.

- [ ] **Step 5: Run them at the `engines.vscode` floor**

Run: `CLIPPINGS_TEST_VSCODE=1.91.0 pnpm -C extension test:integration`
Expected: PASS. If only the two assertions on `activeTextEditor` and `lastFlash` fail at 1.91.0, the cell editor does not take focus there: keep the code, and change those two assertions to run only when `vscode.window.activeTextEditor?.document.uri.toString() === cell.uri.toString()`, with a comment naming 1.91.0 and spec section 4.3. The selection assertion `[2, 3]` must hold on both versions.

- [ ] **Step 6: Commit**

```bash
pnpm -C extension typecheck
git add extension/src
git commit -m "feat(extension): open a closed notebook's todo in its cell"
```

---

### Task 10: Golden fixtures, the benchmark and the README

**Files:**
- Modify: `crates/clippings-core/tests/support/mod.rs`, `crates/clippings-core/tests/perf.rs`
- Modify (regenerated): `crates/clippings-core/tests/snapshots/golden__default_scan.snap`, `golden__sub_tag_multi_line_scan.snap`
- Modify: `README.md`, `extension/README.md`

**Interfaces:**
- Consumes: everything above.
- Produces: no code interface.

- [ ] **Step 1: Add the compound files to `build_fixture`**

Under `web/`, written with the module's `write` helper:

| File | Contents |
|---|---|
| `web/component.vue` | `<template>\n  <!-- TODO vue template -->\n</template>\n<script lang="ts">\n/* FIXME vue script block */\n// TODO vue script line\n//   continued in script\n</script>\n<style scoped>\n/* HACK vue style */\n</style>\n` |
| `web/widget.svelte` | `<script>\n  /* TODO svelte script */\n</script>\n<!-- FIXME svelte markup -->\n<style>\n  /* HACK svelte style */\n</style>\n` |
| `web/page.astro` | `---\n// TODO astro frontmatter\nconst x = 1; /* FIXME astro block */\n---\n<ul>\n  {/* HACK astro expression */}\n</ul>\n<!-- TODO astro markup -->\n` |
| `web/index.html` | `<!-- TODO html body -->\n<script type="module">\n/* FIXME html script */\n</script>\n<style>\n/* HACK html style */\n</style>\n` |
| `web/analysis.ipynb` | `serde_json::json!` of an nbformat 4 notebook with `metadata.language_info.name` `python` and three cells: code with `source` `["# TODO load the data\n", "df = load()\n"]` and one `stream` output whose text is `# TODO in an output\n`; markdown with `source` `"FIXME explain the method"`; code with `source` `"y = 2  # HACK second code cell"` |

- [ ] **Step 2: Run the golden tests to see the snapshots differ**

Run: `cargo test -p clippings-core --test golden`
Expected: the two snapshot tests FAIL with new `web/...` entries; `walk_and_admission_agree_on_every_file` PASSES.

- [ ] **Step 3: Regenerate and review the snapshots**

Run: `INSTA_UPDATE=always cargo test -p clippings-core --test golden`, then `git diff crates/clippings-core/tests/snapshots`.

The diff must add only `web/` files and must show, in `default_scan`:
- `web/component.vue`: `after` values `vue template`, `vue script block`, `vue script line`, `vue style`. None ends in `*/` or `-->`.
- `web/widget.svelte`: `svelte script`, `svelte markup`, `svelte style`.
- `web/page.astro`: `astro frontmatter`, `astro block`, `astro expression`, `astro markup`.
- `web/index.html`: `html body`, `html script`, `html style`.
- `web/analysis.ipynb`: three todos with `"cell": 0`, `1`, `2`, each on `line` 0, `after` values `load the data`, `explain the method`, `second code cell`. No entry contains `in an output`.
- No todo outside `web/` has a `cell` key, and no entry outside `web/` changed.

In `sub_tag_multi_line_scan`, `web/component.vue`'s `vue script line` todo has `extraLines` `[{ "line": 6, "text": "continued in script" }]`.

If any of these does not hold, the bug is in an earlier task: fix it there, not in the snapshot.

- [ ] **Step 4: Add the benchmark case to `tests/perf.rs`**

`#[test] #[ignore] fn compound_files_and_notebooks_cost_little_more_than_plain_text()`:

- In a temp directory, write 1,000 files with the `web/component.vue` body repeated 50 times, once as `vue/f{i}.vue` and once as `vue_plain/f{i}.txt`.
- Write the no-match pair: the same 1,000 files with `TODO`, `FIXME` and `HACK` in the body replaced by `NOTE`, as `vue_quiet/f{i}.vue` and `vue_quiet_plain/f{i}.txt`. These files have the same regions and the same size but no tag, which is the case spec section 6 names: a compound file with no match still pays the region pass.
- Write 100 notebooks with 20 code cells of `# TODO cell {n}\nx = {n}\n` and, per cell, one stream output of 50,000 bytes of text, as `nb/n{i}.ipynb` and as `nb_plain/n{i}.txt`.
- Time `walk_and_scan` (default config, `Languages::default()`, `NativeFs`) on each of the six directories: median of 7 runs after one warm-up, using the file's `median` helper.
- Print the six medians and the three ratios.
- Assert `vue <= 1.25 * vue_plain + 5.0` (milliseconds; the constant absorbs timer noise).
- Assert `vue_quiet <= 1.25 * vue_quiet_plain + 5.0`, and assert both quiet walks found no todo.
- Assert the notebook walk found exactly 100 × 20 todos and the plain walk at least as many. Do not assert a notebook ratio: parsing JSON is expected to cost more than a regex over raw bytes, and spec section 6 sets no number for it. Record the printed ratio in the commit message.

Run: `cargo test --release -p clippings-core --test perf -- --ignored --nocapture compound_files`
Expected: PASS. If the `vue_quiet` assertion fails, apply spec section 6's remedy in `scanner.rs`: build the compound map on the first match instead of before the scan (hold the descriptor and the text in the sink and create the map lazily), rerun `cargo test --all --locked`, and rerun the benchmark. The lazy map helps only that pair, because a file with a match builds the map either way. If the `vue` assertion (files with matches) fails, the cost is in `Descriptor::map` or in `SyntaxMap::at` per match: profile those two and fix them there; do not loosen the bound.

- [ ] **Step 5: Document the feature in both READMEs**

Add this bullet to **Features**, after the **Never-index list** bullet:

```markdown
- **Embedded languages and notebooks**: `<script>` and `<style>` blocks in Vue, Svelte, Astro and HTML files use their own comment syntax, and Jupyter notebooks are scanned cell by cell without opening them, so a click goes to the right cell. Describe further formats with `clippings.languages.embeddedDocuments`.
```

Add this row to the **Settings** table, after `clippings.regex.regex`:

```markdown
| `clippings.languages.embeddedDocuments` | empty | file formats scanned per region, added to the built-in Vue, Svelte, Astro and HTML |
```

Add this paragraph after the sentence "Every setting is described in the Settings editor under **Extensions > Clippings**.":

```markdown
To leave notebooks out, add `**/*.ipynb` to `clippings.filtering.excludeGlobs`. To scan a built-in format as plain text again, add a descriptor with its `id` and extensions and nothing else, for example `{ "id": "vue", "extensions": ["vue"] }`.
```

Make the same three edits in `README.md` and `extension/README.md`.

- [ ] **Step 6: Check the copies match and run everything**

Run: `cmp README.md extension/README.md`
Expected: no output, exit status 0.

Run: `cargo test --all --locked && pnpm -C extension test`
Expected: PASS.

- [ ] **Step 7: Lint and commit**

```bash
cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings
git add crates/clippings-core/tests README.md extension/README.md
git commit -m "test(core): golden compound files and a benchmark; docs for embedded languages and notebooks"
```

---

## Spec coverage

| Spec section | Task |
|---|---|
| 2.1 setting, descriptor and region fields, built-ins | 2 (parsing, built-ins), 4 (setting) |
| 2.2 embedded documents on disk and in open buffers | 5, 8 |
| 2.3 notebooks: cells, positions, order, shadowing, cell syntax, export | 3, 6, 7, 8 |
| 2.4 `revealInFile` third argument | 7, 9 |
| 3 lookup by language, run-time syntaxes, syntax by offset | 1 |
| 4.1 `SyntaxMap`, `compound.rs`, `notebook.rs`, `languages.rs`, scanner, model, config, documents, server, view | 1, 2, 3, 5, 6, 4, 8, 7 |
| 4.2 protocol additions and version 2 | 4 (`languages`), 7 (`cell`, version) |
| 4.3 extension | 4, 7, 9, 10 (README) |
| 5 edge cases | 2 (descriptors, markup), 1 (boundary crossing), 3 and 6 (bad notebooks), 8 (`.ipynb` as text), 9 (stale index), 5 and 6 (encoding, heap limit) |
| 6 performance, benchmark | 10 |
| 7 testing | each task; golden files in 10; no parity oracle exists (Global Constraints) |

`workspace only` mode with an open notebook (spec section 5) needs no code: `Index::effective` already ignores buffers in that mode, so the tree shows the disk result of Task 6.
