# Comment-Aware Detection, Whole-Word Matching and Custom Comment Patterns Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let Clippings count a tag only when it is the first token of a real comment (opt-in), match tags as whole words (opt-in, per tag), and learn comment syntax for languages it does not know, all decided in the Rust server.

**Architecture:** Four new settings flow from `package.json` through the configuration object into `CoreConfig`. `pattern::build` turns them into three things on `ScanPattern`: a tag alternation with `\b` where asked, a `SyntaxTable` (built-in table plus custom entries) that replaces the free function `syntax_for`, and, only when comment-aware detection is active, a `CommentDetector`. The scanner then picks one of two paths per file: the regex path as today, or a comment path that searches for bare tags, lexes only the lines that hit, and builds the same `Todo` shape through the existing extraction code.

**Tech Stack:** Rust (`grep-regex`, `grep-searcher`, `regex`, `regex-syntax`, `globset`, `memchr`, `serde`, `insta`), TypeScript (VS Code extension API, `vscode-languageclient`, mocha, `@vscode/test-cli`), pnpm, esbuild.

**Spec:** `docs/superpowers/specs/2026-12-25-detection-design.md` (extends `docs/superpowers/specs/2026-09-23-clippings-design.md`, "the base spec"). Read both sections 2 to 4 of the detection spec before any task.

## Global Constraints

- With every new setting at its default, scan results, labels, decorations and the two existing goldens (`golden__default_scan.snap`, `golden__sub_tag_multi_line_scan.snap`) are byte-identical to today. No task may regenerate those two snapshots.
- New settings, all window scope: `clippings.regex.commentAware` (boolean, `false`), `clippings.regex.wholeWord` (boolean, `false`) and `clippings.regex.wholeWordByTag` (object tag to boolean, `{}`) in the existing **Regex** group of `contributes.configuration`; `clippings.languages.customPatterns` (array of objects, `[]`) in a new **Languages** group placed directly after Regex. The compound-files plan later adds `clippings.languages.embeddedDocuments` to that same group (see "Epic coordination" below).
- Comment-aware detection is active only when `regex.commentAware` is true **and** `regex.regex` equals `DEFAULT_REGEX` exactly. Otherwise the regex path runs as today.
- Whole-word for a tag: `wholeWordByTag[tag]` if present, else `true` when comment-aware detection is active, else `wholeWord`. `\b` goes only on a side where the tag starts or ends with a word character (regex Unicode `\w`). No look-around.
- No parser, no tree-sitter, no embedded-language regions, no multi-line comment todos, no new commands, menus, keybindings, context keys or protocol messages.
- `PROTOCOL_VERSION` is 2 on both sides. If another plan of the 2026-12-25 batch has already set it to 2 and no release was cut in between, do not bump it again: skip the constant and literal edits of Task 6 and keep only its new tests. Rust wire types (`crates/clippings-core/src/settings.rs`, `protocol.rs`) and `extension/src/protocol.ts` are mirrored by hand: a task that changes one changes the other.
- A new setting is added in three places: `extension/package.json`, the Rust settings model, and `NEW_KEYS` in `extension/src/importer/keys.ts`.
- Setting counts in this plan are written for today's tree (65 settings: 61 carried, 4 new). Other plans of the 2026-12-25 batch add settings too. Before Task 8, read the current numbers from `extension/src/test/unit/manifest.test.ts` and `importer.test.ts`; the targets are **the current total plus 4** and **the current `NEW_KEYS` count plus 4**. `CARRIED_KEYS` stays at 61.
- `README.md` and `extension/README.md` are one document in two copies. A task that edits one applies the identical edit to the other and runs `cmp README.md extension/README.md`.
- Lexer limits are biased towards keeping a todo, never losing one (spec 4.2).
- Performance: a cold scan with `--comment-aware` is within 1.10 times the regex-mode time on every scan set; nothing new runs with the defaults.
- Commit messages follow the repository's style: `feat(core): …`, `feat(extension): …`, `test(…): …`, `docs: …`.
- Before each commit of Rust code: `cargo fmt --all --check` and `cargo clippy --locked --all-targets -- -D warnings` pass. Before each commit of extension code: `pnpm -C extension typecheck` passes.

### Epic coordination (2026-12-25 batch)

This plan is one of seven written in parallel. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. What it fixes for this plan:

- **Order.** This plan lands second, after view-toggles and before every other plan that touches `crates/`. The compound-files and todo-actions plans consume its `comments.rs` interface (`SyntaxTable`, owned `CommentSyntax`, `scan_text(p, text, path, language_id)`, `Document.language_id`, `settings::Languages`, `'languages'` in `GROUPS`) under exactly the names given in Tasks 1, 3 and 6. Do not rename any of them while implementing; if a name must change, change it in those two plans in the same commit.
- **Protocol version.** In the roadmap's order this plan is the one that takes `PROTOCOL_VERSION` from 1 to 2. Every later plan of the batch leaves it at 2.
- **The Languages group.** Task 8 creates the manifest group `{ "title": "Languages", "order": 7 }` directly after Regex and raises the `order` of every group that had 7 or more by one (today that is only Server, 7 to 8). It holds `clippings.languages.customPatterns`. The three `clippings.regex.*` settings stay in Regex. This replaces the earlier choice of putting `customPatterns` in the Regex group, which left the two `clippings.languages.*` settings of the batch in different groups.
- **Counts on landing** (view-toggles first): 67 to 71 settings, `NEW_KEYS` 6 to 10, 39 commands unchanged. The "current number plus 4" rule of the constraint above gives the same result.
- **Mixed files and the compound-files plan.** The merged syntaxes for `html`, `htm`, `vue` and `svelte` (decision 1 below, spec 4.3) stay. Once compound-files lands, those files are scanned per region and the merged entry is only what the base language `html` resolves to under comment-aware detection; the roadmap lists that as a known imprecision.
- **CLI.** The workspace-config-file plan lands last and extends `load_config`; it keeps this plan's `comment_aware` and `whole_word` parameters and applies the two flags on top of the file.

### Decisions this plan makes where the spec leaves a gap or contradicts itself

1. **Built-in table additions are gated on comment-aware being active.** The spec wants defaults byte-identical (goal 1) and also adds merged syntaxes for `html`/`htm`/`vue`/`svelte`/`php`, an `mdx` entry and a language-id column (3.4, 4.3). Those additions would change label cleanup (block-closer and extra-line leader stripping) for such files with defaults. So `SyntaxTable` applies them only when `CoreConfig::comment_aware_active()` is true. Custom entries apply in both modes, as spec 2.4 says.
2. **`scan_file` keeps its signature.** Spec 3.6 says a file on disk resolves by path only, so a language-id parameter would always be `None` (spec 3.4 now says the same). Only `scan_text` gains `language_id: Option<&str>`, and the server passes `Some` only for `untitled` and `vscode-notebook-cell` documents.
3. **One alternation per pattern.** When comment-aware is active, files with no known syntax fall back to the default regex with the same whole-word alternation (spec 2.2), not a second "exactly as today" alternation.
4. **`regex.enableMultiLine` is treated as `false` while comment-aware is active** (spec 2.3), for both paths, so one line-mode searcher serves the whole scan.
5. **Rust goldens get their own fixture builder.** The spec names `tests/fixtures/workspace/`, but that directory is the extension's integration fixture (its views are pinned in `extension/src/test/integration/fixture.ts`), and the Rust goldens build their fixture in code (`crates/clippings-core/tests/support/mod.rs`). New files go in a new `build_detection_fixture`, so no existing golden or extension view changes.
6. **There is no `clippings bench` subcommand.** Benchmarks time `clippings scan --json` (see `docs/benchmarks/2026-09-core.md`). The new flags go on `scan` and `watch`, which share `load_config`.
7. **The Markdown list-item rule depends on the file being Markdown** (`is_markdown`), not on which `CommentSyntax` it resolved to, so a custom entry for `.md` keeps list items.
8. **Every qualifying comment on a line yields a todo**, as spec 2.3 says and as regex mode does today: `/* TODO a */ x /* FIXME b */` and `/* TODO a */ foo(); // FIXME b` give two todos each. Only a line comment ends the line, because it runs to the line end: `// TODO a # FIXME b` gives one. Each todo's text window runs to the line end, as in regex mode.
9. **A comment-path todo starts where the default regex would start whenever the regex matches there.** For a decorated leader that is the last leader repeat directly before the tag: `/// TODO` starts at character 1 with `before` `/`, `## TODO` at 1, `;;; TODO` at 2, exactly as today. So `start`, `before`, decoration ranges and `capture-groups:n,m` highlights do not move when comment-aware is turned on. `//! TODO` and `/** TODO`, which the default regex does not match, start at the leader or opener.
10. **A language id that resolves to nothing falls back to the path** (spec 3.6, as amended). The language id decides first for `untitled` and `vscode-notebook-cell` documents. But `untitled:/w/new.ts` (what `code new.ts` opens for a missing file) resolves by its `.ts` today, and with the defaults the built-in id column is off, so "id only" would change its label cleanup. The id is tried first; when it finds nothing, the path rules run.
11. **The table warnings and the "has no effect" log line live on the server, not on the last good pattern.** When `pattern::build` fails the server keeps the old `ScanPattern`; warnings read from it would be stale. `Server::rebuild_scan_state` recomputes them from the current configuration every time.

## Review Focus

Inputs the spec implies but does not list a test for, most likely first. Each is pinned by a named test in the task that owns the code.

1. **A comment after a closed block on the same line**, `/* a */ // TODO b`: the todo is kept. (Task 4, `a_closed_block_does_not_hide_a_later_comment`.)
2. **CRLF files under comment-aware**, including a block continuation line that ends `*/\r\n`: `after` has no `\r` and no closer. (Task 5, `crlf_comment_lines_keep_clean_afters`.)
3. **Non-ASCII or invalid UTF-8 before the tag on a comment-path line**: no panic, and positions equal the regex path's. (Task 5, `invalid_utf8_and_non_ascii_before_the_tag_keep_positions`.)
4. **A custom leader that is a word**, `lineComments: ["REM"]`: `REM TODO x` counts; `REMOVE TODO`, `REMTODO` and `LOREM TODO x` (the leader inside a longer word) do not. (Task 4, `a_word_leader_needs_its_tag_as_first_token`; Task 5, `tag_at_checks_the_leading_boundary`.)
5. **The same file on disk and in an open buffer with a custom `languageIds` entry**: equal todos, whatever language id the editor reports for the buffer. (Task 6, `disk_and_buffer_agree_for_a_custom_language_id`.)
6. **A false block opened by a single-quoted glob**, `const a = '**/*.ts';`: single quotes are not tracked, so the `/*` in the glob opens a block that runs to the next `*/` anywhere later. Real comments on the lines in between are kept, whether they use a line leader, a one-line block (`/* TODO x */`) or an opener (`/** TODO x`). (Task 4, `a_false_block_does_not_hide_block_comments`; Task 5, `a_false_block_from_a_single_quoted_glob_keeps_real_comments`.)
7. **Two comments on one line**, `/* TODO a */ foo(); // FIXME b`: two todos, equal to regex mode. (Task 4, `every_qualifying_comment_on_a_line_counts`; Task 5 equivalence corpus.)
8. **Decorated leaders**, `/// TODO`, `## TODO`, `;;; TODO`: the todo starts where the default regex starts, so `before` and capture-group highlights are unchanged. (Task 4, `decoration_characters_may_precede_the_tag`; Task 5 equivalence corpus and the capture-groups test.)
9. **An untitled document with a path**, `untitled:/w/new.ts`, with the defaults: block closers are still stripped by the `.ts` rule. (Task 3, `a_language_id_decides_first_and_the_path_is_the_fallback`; Task 6, `an_untitled_document_with_a_path_keeps_its_path_syntax`.)

---

## File Structure

| File | Responsibility after this plan |
|---|---|
| `crates/clippings-core/src/config.rs` | `CustomPattern`, `LanguageAssociation`, five new `CoreConfig` fields, `comment_aware_active`, `comment_aware_ignored`, `whole_word_for` |
| `crates/clippings-core/src/settings.rs` | wire shape: three `RegexSettings` fields, `Languages` group, `language_associations`; change classification |
| `crates/clippings-core/src/pattern.rs` | whole-word alternation; `ScanPattern.syntax`, `.syntax_warnings`, `.comments`; `CommentDetector` |
| `crates/clippings-core/src/comments.rs` | owned `CommentSyntax`; `SyntaxTable` (build, validate, resolve); `is_markdown`; strip helpers |
| `crates/clippings-core/src/detect.rs` (new) | the lexer: `block_starts`, `accept_line`. Pure functions over bytes |
| `crates/clippings-core/examples/memprofile.rs` | kept compiling: the new `scan_text` argument (Task 3) and `Document` field (Task 6) |
| `crates/clippings-core/src/extract.rs` | `extract` takes the resolved syntax; new `extract_at` for an already-found tag |
| `crates/clippings-core/src/scanner.rs` | path choice per file; the comment path |
| `crates/clippings-core/src/server/mod.rs`, `documents.rs` | `Document.language_id`; `Server.syntax_warnings` in status; the info log, once per change |
| `crates/clippings-core/src/lib.rs` | `PROTOCOL_VERSION = 2`; `pub mod detect` |
| `crates/clippings/src/main.rs` | `--comment-aware`, `--whole-word` |
| `extension/src/protocol.ts` | mirror of the new wire fields and version |
| `extension/src/config/languages.ts` (new) | pure: association map for the configured language ids |
| `extension/src/config/configuration.ts`, `read.ts`, `sync.ts`, `extension/src/extension.ts` | `languages` group, `languageAssociations`, re-send triggers |
| `extension/src/test/unit/contextKeys.test.ts`, `expansion.test.ts`, `icons.test.ts` | their `buildConfiguration` calls gain the `languages` group and the two thunks (Task 8) |
| `extension/package.json`, `extension/src/importer/keys.ts` | the four settings |

Test commands used throughout:

- One Rust unit test: `cargo test -p clippings-core --lib <module>::tests::<name>`
- Several Rust test filters at once go after `--`: `cargo test -p clippings-core --lib -- config::tests settings::tests`. `cargo test` rejects a second filter before `--`.
- Rust integration: `cargo test -p clippings-core --test server <name>`, `cargo test -p clippings-core --test golden`, `cargo test -p clippings --test cli`
- Everything Rust: `cargo test --all --locked`
- Extension unit: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit` (the unit tests run from `extension/out` and the protocol test starts the debug server)
- Extension integration: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:integration`

---

### Task 1: Settings model for the four settings

**Files:**
- Modify: `crates/clippings-core/src/config.rs`
- Modify: `crates/clippings-core/src/settings.rs`
- Modify: `extension/src/protocol.ts`
- Test: unit tests in `config.rs` and `settings.rs`; `pnpm -C extension typecheck`

**Interfaces:**
- Consumes: nothing new.
- Produces (in `config.rs`, all `#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]`, `#[serde(rename_all = "camelCase", default)]`):
  - `pub struct CustomPattern { pub language_ids: Vec<String>, pub extensions: Vec<String>, pub filenames: Vec<String>, pub filename_globs: Vec<String>, pub line_comments: Vec<String>, pub block_comments: Vec<(String, String)> }`
  - `pub struct LanguageAssociation { pub extensions: Vec<String>, pub filenames: Vec<String>, pub filename_patterns: Vec<String> }`
  - `CoreConfig` gains `pub comment_aware: bool`, `pub whole_word: bool`, `pub whole_word_by_tag: BTreeMap<String, bool>`, `pub custom_patterns: Vec<CustomPattern>`, `pub language_associations: BTreeMap<String, LanguageAssociation>`; all default to false or empty.
  - `impl CoreConfig { pub fn comment_aware_active(&self) -> bool; pub fn comment_aware_ignored(&self) -> bool; pub fn whole_word_for(&self, tag: &str) -> bool }`
- Produces (in `settings.rs`): `RegexSettings` gains `comment_aware`, `whole_word`, `whole_word_by_tag`; `pub struct Languages { pub custom_patterns: Vec<CustomPattern> }`; `Settings` gains `pub languages: Languages` and `pub language_associations: BTreeMap<String, LanguageAssociation>`.
- Produces (in `protocol.ts`): `RegexSettings` gains `commentAware: boolean; wholeWord: boolean; wholeWordByTag: Record<string, boolean>`; `export interface CustomPattern { languageIds?: string[]; extensions?: string[]; filenames?: string[]; filenameGlobs?: string[]; lineComments?: string[]; blockComments?: [string, string][] }`; `export interface Languages { customPatterns: CustomPattern[] }`; `export interface LanguageAssociation { extensions: string[]; filenames: string[]; filenamePatterns: string[] }`; `Settings` gains `languages: Languages` and `languageAssociations: Record<string, LanguageAssociation>`.

- [ ] **Step 1: Write the failing tests**

In `config.rs` tests:

```rust
#[test]
fn comment_aware_is_active_only_with_the_default_regex() {
    let on = CoreConfig { comment_aware: true, ..Default::default() };
    assert!(on.comment_aware_active());
    assert!(!CoreConfig::default().comment_aware_active());
    let custom = CoreConfig { comment_aware: true, regex: r"($TAGS)".into(), ..Default::default() };
    assert!(!custom.comment_aware_active());
    // The setting is on but does nothing: this is what the server's info line reports.
    assert!(custom.comment_aware_ignored());
    assert!(!on.comment_aware_ignored() && !CoreConfig::default().comment_aware_ignored());
    let off_custom = CoreConfig { regex: r"($TAGS)".into(), ..Default::default() };
    assert!(!off_custom.comment_aware_ignored());
}

#[test]
fn whole_word_formula() {
    let mut c = CoreConfig::default();
    assert!(!c.whole_word_for("TODO"));
    c.whole_word = true;
    assert!(c.whole_word_for("TODO"));
    c.whole_word_by_tag.insert("TODO".into(), false);
    assert!(!c.whole_word_for("TODO") && c.whole_word_for("BUG"));
    let mut aware = CoreConfig { comment_aware: true, ..Default::default() };
    assert!(aware.whole_word_for("BUG"), "comment-aware implies whole-word");
    aware.whole_word_by_tag.insert("BUG".into(), false);
    assert!(!aware.whole_word_for("BUG"), "the per-tag map wins");
}
```

In `settings.rs` tests:

```rust
#[test]
fn detection_settings_deserialize() {
    let s: Settings = serde_json::from_str(
        r#"{"regex":{"commentAware":true,"wholeWord":true,"wholeWordByTag":{"BUG":true,"TODO":false}},
            "languages":{"customPatterns":[{"languageIds":["bicep"],"extensions":["bicep"],
              "lineComments":["//"],"blockComments":[["/*","*/"]]}]},
            "languageAssociations":{"bicep":{"extensions":[".bicep"],"filenames":[],"filenamePatterns":[]}}}"#,
    ).unwrap();
    let core = s.core();
    assert!(core.comment_aware && core.whole_word);
    assert_eq!(core.whole_word_by_tag.get("TODO"), Some(&false));
    assert_eq!(core.custom_patterns[0].block_comments, vec![("/*".to_string(), "*/".to_string())]);
    assert!(core.custom_patterns[0].filenames.is_empty());
    assert_eq!(core.language_associations["bicep"].extensions, vec![".bicep"]);
}

#[test]
fn detection_settings_rescan_and_restyle() {
    let base = Settings::default();
    let edits: [fn(&mut Settings); 5] = [
        |s| s.regex.comment_aware = true,
        |s| s.regex.whole_word = true,
        |s| { s.regex.whole_word_by_tag.insert("BUG".into(), true); },
        |s| s.languages.custom_patterns.push(CustomPattern { extensions: vec!["x".into()], line_comments: vec!["#".into()], ..Default::default() }),
        |s| { s.language_associations.insert("x".into(), LanguageAssociation::default()); },
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut s = base.clone();
        edit(&mut s);
        let c = s.changes_from(&base);
        assert!(c.rescan && c.styles && c.view && c.status, "edit {i}");
    }
}
```

The existing `defaults_match_todo_tree` (`s.core() == CoreConfig::default()`) must keep passing unchanged.

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p clippings-core --lib -- config::tests settings::tests` (`cargo test` takes one filter before `--`; more than one goes after it)
Expected: compile errors for the missing fields and functions.

- [ ] **Step 3: Implement**

- `comment_aware_active`: `self.comment_aware && self.regex == DEFAULT_REGEX`.
- `comment_aware_ignored`: `self.comment_aware && !self.comment_aware_active()`.
- `whole_word_for`: the formula in Global Constraints, with `comment_aware_active()` as the middle term.
- `Settings::core` copies the five values. `changes_from`: `c.styles` also compares `old.languages != self.languages` and `old.language_associations != self.language_associations` (the three regex fields are already covered by `old.regex != self.regex`; rescan is covered by the `CoreConfig` comparison).
- Mirror the types in `extension/src/protocol.ts`. `buildConfiguration` in `extension/src/config/configuration.ts` must still typecheck: add `languages: { customPatterns: [] }` and `languageAssociations: {}` there as placeholders; Task 8 fills them.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test -p clippings-core --lib -- config::tests settings::tests && pnpm -C extension typecheck`
Expected: all pass, no type errors.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src/config.rs crates/clippings-core/src/settings.rs extension/src/protocol.ts extension/src/config/configuration.ts
git commit -m "feat(core): settings model for comment-aware, whole-word and custom comment patterns"
```

---

### Task 2: Whole-word tag alternation

**Files:**
- Modify: `crates/clippings-core/src/pattern.rs`
- Test: unit tests in `pattern.rs`

**Interfaces:**
- Consumes: `CoreConfig::whole_word_for(&self, tag: &str) -> bool`.
- Produces:
  - `pub fn tag_alternation(tags: &[String], whole_word: impl Fn(&str) -> bool) -> String`
  - `pub fn expand_tags(source: &str, tags: &[String], whole_word: impl Fn(&str) -> bool) -> String`
  - `pattern::build` passes `|t| cfg.whole_word_for(t)` to the main source and to `tag_re`, so the main matcher, the extraction regex and the capture-group regex all use one alternation.

- [ ] **Step 1: Write the failing tests**

Update the existing `alternation_is_longest_first_and_escaped` to pass `|_| false`, then add:

```rust
#[test]
fn whole_word_boundaries_follow_the_tag_shape() {
    let tags = ["TODO".to_string(), "TODO:".to_string(), "[ ]".to_string()];
    assert_eq!(tag_alternation(&tags, |_| true), r"\bTODO:|\bTODO\b|\[ \]");
    assert_eq!(tag_alternation(&tags, |_| false), r"TODO:|TODO|\[ \]");
    assert_eq!(tag_alternation(&tags, |t| t == "TODO"), r"TODO:|\bTODO\b|\[ \]");
}

#[test]
fn whole_word_stops_matches_inside_longer_words() {
    let cfg = CoreConfig { regex: r"($TAGS)".into(), whole_word: true, ..Default::default() };
    let p = build(&cfg).unwrap();
    assert_eq!(find_all(&p, "DEBUG BUGGY BUG TODOé TODO_x [ ]x"), vec!["BUG", "[ ]"]);
    let off = build(&CoreConfig { regex: r"($TAGS)".into(), ..Default::default() }).unwrap();
    assert_eq!(find_all(&off, "DEBUG BUGGY").len(), 2);
}

#[test]
fn per_tag_override_beats_the_global_switch() {
    let mut cfg = CoreConfig { whole_word: true, ..Default::default() };
    cfg.whole_word_by_tag.insert("TODO".into(), false);
    let t = crate::scanner::scan_text(&build(&cfg).unwrap(), b"// TODOS\n// BUGGY\n", "a.ts");
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].tag.as_str(), t[0].after.as_str()), ("TODO", "S"));
}

#[test]
fn whole_word_works_on_every_engine() {
    let grep = CoreConfig { regex: r"($TAGS)".into(), whole_word: true, ..Default::default() };
    let fancy = CoreConfig { regex: r"(?<!x)($TAGS)".into(), ..grep.clone() };
    for cfg in [grep, fancy] {
        let p = build(&cfg).unwrap();
        assert_eq!(find_all(&p, "DEBUG BUG"), vec!["BUG"], "{:?}", p.engine);
        // The extraction regex and the capture-group regex use the same alternation.
        assert_eq!(p.tag_re.as_ref().unwrap().find("BUGGY BUG").unwrap().start(), 6);
        assert!(p.capture_regex().unwrap().groups_at(b"BUGGY", 0).is_none());
    }
    assert_eq!(build(&CoreConfig { regex: r"(?<!x)($TAGS)".into(), ..Default::default() }).unwrap().engine, Engine::Fancy);
}
```

(`scan_text` still has three parameters in this task; Task 3 adds the fourth.)

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib pattern::tests`
Expected: compile error, `tag_alternation` takes one argument.

- [ ] **Step 3: Implement**

For a whole-word tag, prefix `\b` when its first char is a word character and suffix `\b` when its last char is. "Word character" is `regex_syntax::try_is_word_character(c)`, with an `Err` read as `false`. Sorting (longest first, ties in configured order) and `regex::escape` are unchanged. With every tag not whole-word the output string must equal today's exactly.

- [ ] **Step 4: Run and see them pass**

Run: `cargo test -p clippings-core --lib pattern::tests && cargo test -p clippings-core --test golden`
Expected: all pass; the two goldens are unchanged.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src/pattern.rs
git commit -m "feat(core): whole-word tag matching, global and per tag"
```

---

### Task 3: `SyntaxTable` replaces `syntax_for`

**Files:**
- Modify: `crates/clippings-core/src/comments.rs`
- Modify: `crates/clippings-core/src/pattern.rs` (two new `ScanPattern` fields)
- Modify: `crates/clippings-core/src/extract.rs`, `crates/clippings-core/src/scanner.rs`
- Modify (call sites of `scan_text`, add a `None` argument): `crates/clippings-core/src/pattern.rs` tests, `decorations.rs` tests, `server/mod.rs`, `server/tests.rs`, `crates/clippings-core/tests/perf.rs`, `crates/clippings-core/examples/memprofile.rs` (three calls). The example is built by `cargo test --all` and by `cargo clippy --all-targets`, so missing it breaks both gates. Find every caller with `grep -rn 'scan_text(' crates`.
- Test: unit tests in `comments.rs`, `extract.rs`, `scanner.rs`

**Interfaces:**
- Consumes: `CustomPattern`, `LanguageAssociation`, `CoreConfig::comment_aware_active` (Task 1).
- Produces (in `comments.rs`):
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct CommentSyntax { pub line: Vec<String>, pub block: Vec<(String, String)> }`
  - `#[derive(Debug)] pub struct SyntaxTable` with `pub fn new(cfg: &CoreConfig) -> (SyntaxTable, Vec<String>)` (the table and its warnings) and `pub fn resolve(&self, path: &str, language_id: Option<&str>) -> Option<&CommentSyntax>`
  - `pub fn is_markdown(path: &str, language_id: Option<&str>) -> bool`
  - `pub fn strip_line_comment(text: &str, syntax: Option<&CommentSyntax>) -> String`, `pub fn strip_block_comment(text: &str, syntax: Option<&CommentSyntax>) -> String`
  - `syntax_for` is deleted.
- Produces (in `pattern.rs`): `ScanPattern` gains `pub syntax: Arc<SyntaxTable>` and `pub syntax_warnings: Vec<String>`, filled by `build` from `SyntaxTable::new(cfg)`.
- Produces: `pub fn extract(p: &ScanPattern, window: &str, match_len: usize, syntax: Option<&CommentSyntax>) -> Extracted`; `pub fn scan_text(p: &ScanPattern, text: &[u8], path: &str, language_id: Option<&str>) -> Vec<Todo>`. `scan_file` and `scan_file_with` keep their signatures and resolve with `language_id = None`.

**Resolution rules (`resolve`):**

- `language_id` is `Some(id)` with a non-empty id: the first custom entry, in array order, whose `languageIds` contains `id`; else, only when comment-aware is active, the built-in language-id column. When neither finds anything, fall back to the path rules below (Decision 10): an untitled document that carries a path, such as `untitled:/w/new.ts`, keeps the syntax its extension gives it today.
- `language_id` is `None`, or the id found nothing: take the file name (`Path::file_name`). First hit of: custom `filenames`; custom `filenameGlobs` (one `GlobSet`, matched against the file name, built only when globs exist); custom `extensions`; the association matchers of custom `languageIds` (for each such entry, `language_associations[id]`: its `filenames`, then `filenamePatterns`, then `extensions`); the built-in table. Within one level the earlier array entry wins.
- A custom entry replaces the built-in syntax; nothing is merged.
- All name and extension comparisons are ASCII case-insensitive. A configured extension may carry a leading dot; it matches when the file name ends with `.` plus the extension, so `d.ts` matches `a.d.ts`. An association `filenamePatterns` entry containing `/` is matched against the whole path with `/` separators; one without is matched against the file name. An association pattern that does not compile is skipped with a `tracing::debug!` line, not a warning: the user did not write it.
- A built-in entry with no leaders and no block pairs resolves to `None`, as does an unknown file.

**Built-in table:** today's mapping, unchanged, plus, only when `cfg.comment_aware_active()`:

- Merged syntaxes: `html`, `htm`, `vue`, `svelte` get block `<!-- -->` and `/* */`, line `//`. `php` gets line `//` and `#`, block `/* */` and `<!-- -->`. `mdx` gets block `<!-- -->` and `/* */`.
- Language ids: C-like `c`, `cpp`, `csharp`, `java`, `javascript`, `javascriptreact`, `typescript`, `typescriptreact`, `jsonc`, `go`, `rust`, `swift`, `kotlin`, `scala`, `dart`, `css`, `scss`, `less`, `groovy`, `proto3`, `zig`, `solidity`, `prisma`; Python `python`; hash `shellscript`, `ruby`, `perl`, `r`, `yaml`, `toml`, `ini`, `properties`, `dockerfile`, `makefile`, `cmake`, `nix`, `powershell`, `terraform`, `elixir`, `julia`; HTML-only `xml`, `markdown`; merged `html`, `vue`, `svelte`, `php`, `mdx`; dash `sql`, `ada`, `elm`; `lua`; `haskell`; semicolon `lisp`, `clojure`, `scheme`; percent `latex`, `tex`, `erlang`, `matlab`; quote `viml`.

`is_markdown`: with a language id, `id == "markdown"`; without, the extension is `md`, `markdown` or `mdx`, case-insensitive.

**Warnings**, each skipping only that entry (`i` and `j` are zero-based indexes):

- `languages.customPatterns[i]: no languageIds, extensions, filenames or filenameGlobs`
- `languages.customPatterns[i]: no lineComments or blockComments`
- `languages.customPatterns[i].lineComments[j]: empty leader`
- `languages.customPatterns[i].blockComments[j]: empty marker`
- `languages.customPatterns[i].filenameGlobs[j]: <the globset error text>`

- [ ] **Step 1: Write the failing tests**

In `comments.rs`, replace the three existing tests with ports that resolve through a table, and add the rest. Helpers: `fn table(cfg: &CoreConfig) -> SyntaxTable { SyntaxTable::new(cfg).0 }`, `fn line(t: &SyntaxTable, p: &str) -> Vec<String>` returning the resolved `line` or an empty vector, `fn entry(json: serde_json::Value) -> CustomPattern`.

```rust
#[test]
fn the_default_table_is_the_old_lookup() {
    let t = table(&CoreConfig::default());
    assert_eq!(line(&t, "a/b.c/Dockerfile"), ["#"]);
    assert_eq!(line(&t, "x/Gemfile"), ["#"]);
    assert_eq!(line(&t, "a/b.RS"), ["//"]);
    assert!(t.resolve("x.dir/README", None).is_none());
    assert!(t.resolve("CMakeLists.txt", None).is_none());
    assert!(t.resolve("a.unknown", None).is_none());
    // Nothing this work adds is visible with the defaults.
    let php = t.resolve("a.php", None).unwrap();
    assert_eq!((php.line.len(), php.block.len()), (1, 1));
    assert!(t.resolve("a.vue", None).unwrap().line.is_empty());
    assert!(t.resolve("a.mdx", None).is_none());
    assert!(t.resolve("untitled:Untitled-1", Some("typescript")).is_none());
    // An untitled document with a path resolves by the path, as it does today.
    assert_eq!(t.resolve("untitled:/w/new.ts", Some("typescript")).unwrap().line, ["//"]);
}

#[test]
fn strips_use_the_resolved_syntax() {
    let t = table(&CoreConfig::default());
    assert_eq!(strip_line_comment("   // more text ", t.resolve("a.ts", None)), "more text");
    assert_eq!(strip_line_comment("// kept", t.resolve("a.unknown", None)), "// kept");
    assert_eq!(strip_block_comment("<!-- TODO y -->", t.resolve("a.md", None)), "TODO y");
    assert_eq!(strip_block_comment("{- TODO z -}", t.resolve("a.hs", None)), "TODO z");
}

#[test]
fn custom_entries_resolve_filenames_then_globs_then_extensions_then_language_ids() {
    let mut cfg = CoreConfig {
        custom_patterns: vec![
            entry(json!({"languageIds": ["foo"], "lineComments": ["L"]})),
            entry(json!({"extensions": ["x"], "lineComments": ["E"]})),
            entry(json!({"filenameGlobs": ["build.*"], "lineComments": ["G"]})),
            entry(json!({"filenames": ["build.x"], "lineComments": ["F"]})),
            entry(json!({"extensions": [".x"], "lineComments": ["late"]})),
        ],
        ..Default::default()
    };
    cfg.language_associations.insert("foo".into(), LanguageAssociation {
        extensions: vec![".x".into(), ".foo".into()], filenames: vec!["Foofile".into()],
        filename_patterns: vec!["*.foo.tmpl".into(), "**/gen/*.out".into()],
    });
    let t = table(&cfg);
    assert_eq!(line(&t, "/w/build.x"), ["F"]);
    assert_eq!(line(&t, "/w/build.y"), ["G"]);
    assert_eq!(line(&t, "/w/other.x"), ["E"], "the earlier entry wins within a level");
    assert_eq!(line(&t, "/w/a.foo"), ["L"]);
    assert_eq!(line(&t, "/w/foofile"), ["L"]);
    assert_eq!(line(&t, "/w/a.foo.tmpl"), ["L"]);
    assert_eq!(line(&t, "/w/gen/a.out"), ["L"]);
    assert!(t.resolve("/w/a.out", None).is_none());
}

#[test]
fn a_custom_entry_replaces_the_builtin_syntax() {
    let cfg = CoreConfig {
        custom_patterns: vec![entry(json!({"extensions": ["py"], "lineComments": [";"]}))],
        ..Default::default()
    };
    let py = table(&cfg);
    let py = py.resolve("a.py", None).unwrap();
    assert_eq!(py.line, [";"]);
    assert!(py.block.is_empty());
}

#[test]
fn matching_is_case_insensitive_and_takes_dotted_extensions() {
    let cfg = CoreConfig {
        custom_patterns: vec![
            entry(json!({"extensions": [".BICEP", "d.ts"], "lineComments": ["//"]})),
            entry(json!({"filenames": ["Justfile"], "filenameGlobs": ["*.JUST"], "lineComments": ["#"]})),
        ],
        ..Default::default()
    };
    let t = table(&cfg);
    assert_eq!(line(&t, "Main.Bicep"), ["//"]);
    assert_eq!(line(&t, "types/a.d.ts"), ["//"]);
    assert_eq!(line(&t, "x/justfile"), ["#"]);
    assert_eq!(line(&t, "x/a.just"), ["#"]);
}

#[test]
fn a_language_id_decides_first_and_the_path_is_the_fallback() {
    let cfg = CoreConfig {
        comment_aware: true,
        custom_patterns: vec![entry(json!({"languageIds": ["bicep"], "lineComments": ["//"]}))],
        ..Default::default()
    };
    let t = table(&cfg);
    assert!(t.resolve("untitled:Untitled-1", None).is_none());
    assert_eq!(t.resolve("untitled:Untitled-1", Some("bicep")).unwrap().line, ["//"]);
    assert_eq!(t.resolve("vscode-notebook-cell:/w/nb.ipynb#c1", Some("python")).unwrap().line, ["#"]);
    // An id that resolves to nothing falls back to the path; an id that resolves wins over it.
    assert_eq!(t.resolve("a.ts", Some("no-such-language")).unwrap().line, ["//"]);
    assert_eq!(t.resolve("untitled:/w/new.ts", Some("plaintext")).unwrap().line, ["//"]);
    assert_eq!(t.resolve("untitled:/w/new.ts", Some("python")).unwrap().line, ["#"]);
    assert!(t.resolve("untitled:Untitled-1", Some("no-such-language")).is_none());
    // A language id nobody contributes has no path matchers.
    assert!(t.resolve("/w/a.bicep", None).is_none());
}

#[test]
fn comment_aware_adds_mixed_syntaxes_and_mdx() {
    let t = table(&CoreConfig { comment_aware: true, ..Default::default() });
    for p in ["a.html", "a.htm", "a.vue", "a.svelte"] {
        let s = t.resolve(p, None).unwrap();
        assert_eq!(s.line, ["//"], "{p}");
        assert_eq!(s.block.len(), 2, "{p}");
    }
    let php = t.resolve("a.php", None).unwrap();
    assert_eq!(php.line, ["//", "#"]);
    assert_eq!(php.block.len(), 2);
    assert!(t.resolve("a.mdx", None).is_some());
    assert!(is_markdown("docs/A.MDX", None) && is_markdown("x", Some("markdown")));
    assert!(!is_markdown("a.md", Some("plaintext")) && !is_markdown("a.txt", None));
}

#[test]
fn unusable_entries_are_skipped_with_warnings() {
    let cfg = CoreConfig {
        custom_patterns: vec![
            entry(json!({"lineComments": ["#"]})),
            entry(json!({"extensions": ["a"]})),
            entry(json!({"extensions": ["b"], "lineComments": ["#", ""]})),
            entry(json!({"extensions": ["c"], "blockComments": [["/*", ""]]})),
            entry(json!({"filenameGlobs": ["[", "ok"], "lineComments": ["#"]})),
            entry(json!({"extensions": ["good"], "lineComments": ["%%"]})),
        ],
        ..Default::default()
    };
    let (t, w) = SyntaxTable::new(&cfg);
    assert_eq!(w.len(), 5);
    assert_eq!(w[0], "languages.customPatterns[0]: no languageIds, extensions, filenames or filenameGlobs");
    assert_eq!(w[1], "languages.customPatterns[1]: no lineComments or blockComments");
    assert_eq!(w[2], "languages.customPatterns[2].lineComments[1]: empty leader");
    assert_eq!(w[3], "languages.customPatterns[3].blockComments[0]: empty marker");
    assert!(w[4].starts_with("languages.customPatterns[4].filenameGlobs[0]: "), "{}", w[4]);
    assert_eq!(line(&t, "x.good"), ["%%"]);
    assert!(t.resolve("x.b", None).is_none() && t.resolve("ok", None).is_none());
}
```

Write test configurations as struct literals with `..Default::default()`, as above. `let mut cfg = CoreConfig::default(); cfg.field = …;` is clippy's `field_reassign_with_default`, which the `-D warnings` gate turns into an error, in test code too. Calling a method afterwards (`cfg.language_associations.insert(…)`) is fine.

In `extract.rs`, change the `ex` helper to resolve through `p.syntax` (`p.syntax.resolve(path, None)`); the existing assertions stay. In `scanner.rs` add:

```rust
#[test]
fn a_custom_pattern_cleans_labels_in_regex_mode() {
    let mut cfg = CoreConfig {
        regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
        ..Default::default()
    };
    cfg.custom_patterns = vec![serde_json::from_value(serde_json::json!(
        {"extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]]})).unwrap()];
    let t = scan(cfg.clone(), "// TODO first\n//   second\n", "a.bicep");
    assert_eq!(t[0].extra_lines[0].text, "second");
    cfg.regex = crate::config::DEFAULT_REGEX.into();
    assert_eq!(scan(cfg, "/* TODO x */\n", "a.bicep")[0].after, "x");
    assert_eq!(scan(CoreConfig::default(), "/* TODO x */\n", "a.bicep")[0].after, "x */");
}
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib comments::tests`
Expected: compile errors, `SyntaxTable` not found.

- [ ] **Step 3: Implement `SyntaxTable`, then move the callers**

- Build the table once in `pattern::build`; store it in `ScanPattern.syntax` and the warnings in `ScanPattern.syntax_warnings`.
- Exact file names and single-part extensions are hash lookups on the lowercased name; globs and dotted extensions are consulted only when configured (spec section 5).
- `resolve` does not allocate. Lowercase the file name into a stack buffer (for example `[u8; 256]`; a longer name is looked up as it is spelled) or compare with `eq_ignore_ascii_case`; do not build a `String` per call. Task 5 calls `resolve` for every walked file when comment-aware is on, before it knows whether the file has a tag.
- `scanner.rs`, regex path: resolve lazily, at most once per file. Today the lookup runs only when a match is being turned into a todo, so a file without a todo never pays for it; that must stay true, since with the defaults this is the only path. Give `TodoSink` a `language_id: Option<&str>` and a cache such as `syntax: Option<Option<&'a CommentSyntax>>` (outer `None` = not resolved yet), fill it on the first match that reaches `extract`, and pass `Option<&CommentSyntax>` down to `extract` and `strip_line_comment`. `scan_text_with` and `scan_file_with` do not call `resolve` themselves in this task.
- Add `None` as the fourth argument at every existing `scan_text` call site listed under Files, `examples/memprofile.rs` included.

- [ ] **Step 4: Run and see them pass**

Run: `cargo test --all --locked`
Expected: all pass; `git status --short crates/clippings-core/tests/snapshots` prints nothing.
Then run: `cargo clippy --locked --all-targets -- -D warnings`
Expected: no warnings. This also compiles `examples/memprofile.rs` and lints the test code.

- [ ] **Step 5: Commit**

```bash
git add crates
git commit -m "feat(core): a syntax table with custom comment patterns replaces syntax_for"
```

---

### Task 4: The comment lexer (`detect.rs`)

**Files:**
- Create: `crates/clippings-core/src/detect.rs`
- Modify: `crates/clippings-core/src/lib.rs` (`pub mod detect;`)
- Test: unit tests in `detect.rs`

**Interfaces:**
- Consumes: `CommentSyntax` (Task 3).
- Produces:

```rust
/// Offsets within the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Where the todo's match starts: the leader or block opener (for a decorated
    /// leader, its last repeat before the tag; see "Where a hit starts"), the first
    /// non-blank byte of a block continuation line, or 0 for a Markdown list item.
    pub start: usize,
    pub tag: (usize, usize),
    /// The tag sits in a block comment that was open at the line start, with no
    /// opener of its own on this line.
    pub in_block: bool,
}

/// Given a line and an offset in it, the end of the tag that starts exactly there.
pub type TagAt<'a> = &'a dyn Fn(&[u8], usize) -> Option<usize>;

/// Whether each line starts inside a block comment. `line_starts` are ascending
/// byte offsets of line starts in `text`.
pub fn block_starts(text: &[u8], syntax: &CommentSyntax, line_starts: &[usize]) -> Vec<bool>;

/// Appends to `out` one hit for every comment on `line` whose first token is a
/// tag, in line order. `line` has no terminator. `out` is not cleared: the caller
/// clears and reuses one buffer, so a line with no hit allocates nothing.
pub fn accept_line(line: &[u8], in_block: bool, syntax: &CommentSyntax, markdown: bool, tag_at: TagAt, out: &mut Vec<Hit>);
```

**Rules the tests below pin** (spec 2.3, 3.5, 4.2):

- `accept_line` walks the line left to right in three states: code, block comment, double-quoted string.
  - In code: a block opener or a line leader starts a comment; `"` starts a string. A line leader whose first byte is a word character (a custom `REM`) starts a comment only when the byte before it is not a word character or it sits at the line start, so the `REM` inside `LOREM` is not a leader. "Word character" for this byte test is ASCII alphanumeric, `_`, or any byte of 0x80 and above. Block openers are tested before the quote, so Python's `"""` opens a block. A `"` with no closing `"` later on the line is ordinary text. Backslash escapes are honoured inside a string. Single quotes are never strings. If any line leader of the syntax is `"`, strings are not tracked at all.
  - At a comment start, skip whitespace and decoration characters (`*`, `!`, and repeats of the leader's or opener's last byte), never past the block's closer, then ask `tag_at`.
  - A line comment runs to the line end, so it ends the line whether its first token is a tag (one hit is pushed) or not. That is the one-per-line case of spec 2.3: `// TODO a # FIXME b` gives one hit.
  - A block comment, hit or miss, is followed by more lexing in code after its closer, so `/* TODO a */ x /* FIXME b */` and `/* TODO a */ foo(); // FIXME b` push two hits each (Decision 8). A block with no closer on the line ends the line.
  - A line that begins `in_block`: the first candidate is the line start (skip whitespace and `*`, `!`); `Hit.start` is the first non-blank byte and `Hit.in_block` is true. On a miss, the block state may be wrong (see below), so also look, before the first closer on the line (or to the line end when there is none), for the earliest line leader or block opener, and treat it as a comment start exactly as in code, with `Hit.in_block` false. A wrong block state must not hide `# TODO`, `/* TODO x */` or `/** TODO x`. Either way, lexing continues in code after the closer.
- `markdown` adds one more candidate, tried only when the line pushed no hit: `^[ \t]*(-|\*|\+|\d+[.)])[ \t]+` followed by a tag, with `Hit.start == 0`.
- **Where a hit starts.** `Hit.start` is the last occurrence of the leader (or opener) in the run between the comment start and the tag that has only whitespace between it and the tag; when there is none (the run ends in `*` or `!`), it is the comment start. So `// TODO` starts at 0, `/// TODO` at 1, `# # TODO` at 2, `;;; TODO` at 2, and `//! TODO` and `/** TODO` at 0. This is the offset where the default regex's leftmost match begins whenever that regex matches the line (Decision 9), which keeps `start`, `before` and capture-group highlights equal to regex mode.
- **False blocks.** Single quotes are not strings, so the `/*` inside a single-quoted glob such as `'**/*.ts'` opens a block in `block_starts` that runs to the next `*/` anywhere later in the file. Lines in between are judged with `in_block` true. The rescue rule above keeps every real comment on those lines. The cost, accepted because the bias is towards keeping todos: a code line in a false block that starts with a tag (`TODO = 1`) is taken as a continuation line and counts.
- `block_starts` returns all `false` without lexing when the syntax has no block pairs or `text` contains none of the openers (`memchr::memmem`). Otherwise it lexes once from the start to the last requested line with the same three states plus line comments (an opener after a line leader is not an opener; the word-leader boundary rule applies here too). An opener with no closer after it does not open a block. Nested blocks are not tracked: the first closer ends the block.

- [ ] **Step 1: Write the failing tests**

Test helpers: `fn syn(line: &[&str], block: &[(&str, &str)]) -> CommentSyntax`; constants built from it for C-like (`//`, `/* */`), hash, Python (`#`, `"""`, `'''`), HTML (`<!-- -->`), PHP-merged (`//`, `#`, `/* */`, `<!-- -->`), semicolon, Vim (`"`), and `REM`; `fn tags(line: &[u8], at: usize) -> Option<usize>` that accepts `TODO`, `FIXME`, `BUG` and `[ ]` at exactly `at`; `fn all(s: &CommentSyntax, line: &str, in_block: bool) -> Vec<Hit>` that calls `accept_line` with a fresh vector; `fn hits(s: &CommentSyntax, line: &str, in_block: bool) -> Vec<(usize, usize)>` mapping `all` to `(start, tag.0)`; `fn hit(s: &CommentSyntax, line: &str, in_block: bool) -> Option<(usize, usize)>` returning the first of `hits`; `fn md(line: &str) -> Option<(usize, usize)>` with the HTML syntax and `markdown = true`.

```rust
#[test]
fn a_tag_counts_as_the_first_token_of_a_comment() {
    assert_eq!(hit(&C, "// TODO a", false), Some((0, 3)));
    assert_eq!(hit(&C, "x = 1; // TODO a", false), Some((7, 10)));
    assert_eq!(hit(&C, "/* TODO a */", false), Some((0, 3)));
    assert_eq!(hit(&C, "//TODO", false), Some((0, 2)));
    assert_eq!(hit(&C, "// see TODO", false), None);
    assert_eq!(hit(&C, "TODO = 1", false), None);
    assert_eq!(hit(&C, "# TODO a", false), None);
    assert_eq!(hit(&SEMI, "# TODO a", false), None);
}

#[test]
fn decoration_characters_may_precede_the_tag() {
    // (start, tag start). The start is where the default regex starts when it matches:
    // the last leader repeat before the tag. `//!` and `/**` start at the comment start.
    for (s, line, want) in [
        (&C, "/// TODO", (1, 4)), (&C, "//// TODO", (2, 5)), (&C, "//! TODO", (0, 4)),
        (&C, "/** TODO", (0, 4)), (&HASH, "## TODO", (1, 3)), (&HASH, "# # TODO", (2, 4)),
        (&SEMI, ";;; TODO", (2, 4)), (&C, "x(); /// TODO", (6, 9)),
    ] {
        assert_eq!(hit(s, line, false), Some(want), "{line}");
    }
    assert_eq!(hit(&C, " * TODO a", true), Some((1, 3)));
    assert_eq!(hit(&C, "   TODO a", true), Some((3, 3)));
    assert_eq!(hit(&C, "// - TODO", false), None, "- is not a decoration character");
}

#[test]
fn leaders_inside_double_quoted_strings_are_not_comments() {
    assert_eq!(hit(&C, r#"s = "http://TODO";"#, false), None);
    assert_eq!(hit(&C, r#"s = "a" // TODO b"#, false), Some((8, 11)));
    assert_eq!(hit(&C, r#"s = "a\"b // x" // TODO c"#, false), Some((16, 19)));
    assert_eq!(hit(&C, r#"s = "open // TODO b"#, false), Some((10, 13)), "an unclosed quote is ignored");
    assert_eq!(hit(&C, "let c = 'a'; // TODO d", false), Some((13, 16)), "single quotes are not strings");
    assert_eq!(hit(&C, "fn f<'a>() {} // TODO e", false), Some((14, 17)));
    assert_eq!(hit(&VIM, "\" TODO x", false), Some((0, 2)), "a quote leader turns string tracking off");
    assert_eq!(hit(&PY, r#"x = "a # TODO""#, false), None);
    assert_eq!(hit(&PY, r#""""TODO doc"#, false), Some((0, 3)), "the block opener is tested before the quote");
}

#[test]
fn every_qualifying_comment_on_a_line_counts() {
    assert_eq!(hits(&C, "/* TODO a */ x /* FIXME b */", false), [(0, 3), (15, 18)]);
    assert_eq!(hits(&C, "/* TODO a */ foo(); // FIXME b", false), [(0, 3), (20, 23)]);
    assert_eq!(hits(&C, " * TODO a */ // FIXME b", true), [(1, 3), (13, 16)]);
    // A line comment runs to the end of the line: nothing after its leader is a second comment.
    assert_eq!(hits(&PHP, "// TODO a # FIXME b", false), [(0, 3)]);
    assert_eq!(hits(&C, "// TODO a /* FIXME b */", false), [(0, 3)]);
    assert!(hits(&C, "// note // TODO b", false).is_empty());
    // `out` is appended to, not cleared.
    let mut out = vec![Hit { start: 9, tag: (9, 9), in_block: false }];
    accept_line(b"// TODO a", false, &C, false, &tags, &mut out);
    assert_eq!(out.len(), 2);
}

#[test]
fn a_false_block_does_not_hide_block_comments() {
    // `in_block` is true but wrong, as after `const a = '**/*.ts';`.
    assert_eq!(hit(&C, "/* TODO x */", true), Some((0, 3)));
    assert_eq!(hit(&C, "/** TODO x", true), Some((0, 4)));
    assert_eq!(hit(&C, "foo(); /* TODO x */", true), Some((7, 10)));
    assert_eq!(hit(&C, "// FIXME x", true), Some((0, 3)));
    // The rescued hit has its opener on the line, so it is not a continuation line.
    assert!(!all(&C, "/* TODO x */", true)[0].in_block);
    assert!(all(&C, " * TODO x */", true)[0].in_block);
    // The block state itself stays wrong; pinned so nobody "fixes" it by tracking single quotes.
    assert_eq!(starts(&C, "const a = '**/*.ts';\n// FIXME one\n/* TODO two */\nx\n", &[1, 2, 3]), [true, true, false]);
}

#[test]
fn a_closed_block_does_not_hide_a_later_comment() {
    assert_eq!(hit(&C, "/* a */ // TODO b", false), Some((8, 11)));
    assert_eq!(hit(&C, "/* a */ /* TODO b */", false), Some((8, 11)));
    assert_eq!(hit(&C, " */ // TODO x", true), Some((4, 7)));
    assert_eq!(hit(&C, "end */ TODO = 1", true), None);
    assert_eq!(hit(&C, "*/ TODO = 1", true), None, "decoration skipping stops at the closer");
}

#[test]
fn a_line_leader_is_honoured_inside_a_block() {
    assert_eq!(hit(&PY, "x = 1  # TODO y", true), Some((7, 9)));
    assert_eq!(hit(&PY, "plain words", true), None);
}

#[test]
fn a_word_leader_needs_its_tag_as_first_token() {
    assert_eq!(hit(&REM, "REM TODO x", false), Some((0, 4)));
    assert_eq!(hit(&REM, "REMOVE TODO", false), None);
    assert_eq!(hit(&REM, "PREMIUM TODO", false), None);
    // The leader inside a longer word is not a leader, even with a tag right after it.
    assert_eq!(hit(&REM, "LOREM TODO x", false), None);
    assert_eq!(hit(&REM, "PREM TODO", false), None);
    assert_eq!(hit(&REM, "x = 1 REM TODO y", false), Some((6, 10)));
}

#[test]
fn markdown_list_items_count_and_other_text_does_not() {
    assert_eq!(md("- [ ] write docs"), Some((0, 2)));
    assert_eq!(md("  - [ ] nested"), Some((0, 4)));
    assert_eq!(md("1. TODO a"), Some((0, 3)));
    assert_eq!(md("2) TODO a"), Some((0, 3)));
    assert_eq!(md("* FIXME a"), Some((0, 2)));
    assert_eq!(md("+ BUG a"), Some((0, 2)));
    assert_eq!(md("<!-- TODO x -->"), Some((0, 5)));
    assert_eq!(md("# BUG fixes"), None);
    assert_eq!(md("TODO plain"), None);
    assert_eq!(md("- see TODO"), None);
    assert_eq!(md("-TODO"), None, "a list marker needs a space");
    assert_eq!(hit(&HTML, "- [ ] not markdown", false), None);
}

#[test]
fn block_state_carries_across_lines() {
    // starts("...", &[1, 3]) = block_starts over the starts of lines 1 and 3.
    assert_eq!(starts(&C, "/**\n * TODO a\n */\nint x; // TODO b\n", &[1, 3]), [true, false]);
    assert_eq!(starts(&C, "/**\r\n * TODO a\r\n */\r\nx\r\n", &[1, 3]), [true, false]);
    assert_eq!(starts(&HTML, "<!--\nTODO inner\n-->\nTODO outer\n", &[1, 3]), [true, false]);
    assert_eq!(starts(&PY, "\"\"\"\nTODO doc\n\"\"\"\nTODO = 1\n", &[1, 3]), [true, false]);
    assert_eq!(starts(&PHP, "<!--\nTODO a\n-->\n/*\nTODO b\n*/\n", &[1, 4]), [true, true]);
}

#[test]
fn block_state_is_biased_towards_code() {
    assert_eq!(starts(&C, "/* open\nTODO = 1\n", &[1]), [false], "an unterminated opener is ignored");
    assert_eq!(starts(&C, "s = \"/*\";\nTODO x\n*/\n", &[1]), [false], "an opener in a string");
    assert_eq!(starts(&C, "// /* not a block\nTODO = 1\n*/\n", &[1]), [false], "an opener after a line leader");
    assert_eq!(starts(&C, "/* a /* b */\nTODO x */\n", &[1]), [false], "nesting is not tracked");
    assert_eq!(starts(&HASH, "# TODO\nx\n", &[1]), [false]);
    assert_eq!(starts(&C, "no opener here\nTODO\n", &[1]), [false]);
    assert!(block_starts(b"", &C, &[]).is_empty());
}
```

`fn starts(s: &CommentSyntax, text: &str, lines: &[usize]) -> Vec<bool>` converts 0-based line numbers to byte offsets and calls `block_starts`.

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib detect::tests`
Expected: compile errors, module `detect` has no such functions.

- [ ] **Step 3: Implement `block_starts` and `accept_line`**

Both work on bytes; leaders and markers are compared as byte strings (`memchr::memmem` or `starts_with`). No regex is compiled per line: the Markdown list-item prefix is small enough to match by hand. `accept_line` never allocates by itself; it only pushes to the caller's `out`, and pushes nothing for a line with no qualifying comment.

- [ ] **Step 4: Run and see them pass**

Run: `cargo test -p clippings-core --lib detect::tests`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src/detect.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): a comment lexer for first-token tags and block state"
```

---

### Task 5: The comment path in the scanner

**Files:**
- Modify: `crates/clippings-core/src/pattern.rs` (`CommentDetector`, `ScanPattern.comments`, multi-line off while active)
- Modify: `crates/clippings-core/src/extract.rs` (`extract_at`)
- Modify: `crates/clippings-core/src/scanner.rs`
- Test: unit tests in `pattern.rs`, `extract.rs`, `scanner.rs`, `decorations.rs`

**Interfaces:**
- Consumes: `detect::{accept_line, block_starts, Hit}` (Task 4); `SyntaxTable::resolve`, `is_markdown` (Task 3); `CoreConfig::{comment_aware_active, whole_word_for}` (Task 1); `tag_alternation` (Task 2).
- Produces (in `pattern.rs`):

```rust
#[derive(Clone, Debug)]
pub struct CommentDetector {
    /// The bare tag alternation, no boundaries, in line mode, with the case flag.
    pub candidates: grep_regex::RegexMatcher,
    // private: an anchored regex::bytes::Regex over the whole-word alternation
}
impl CommentDetector {
    /// The end of the tag that starts exactly at `at`, honouring whole-word on both sides.
    pub fn tag_at(&self, line: &[u8], at: usize) -> Option<usize>;
}
// ScanPattern gains:
pub comments: Option<CommentDetector>,   // Some exactly when cfg.comment_aware_active()
```

- Produces (in `extract.rs`): `pub fn extract_at(p: &ScanPattern, window: &str, tag: (usize, usize), syntax: Option<&CommentSyntax>, in_block: bool) -> Extracted`. `extract` finds the tag as today and delegates with `in_block = false`. With `in_block` true, a block closer at the end of the line is stripped from `after` even though no opener precedes the tag in the window.
- `scan_text` and `scan_file` keep their Task 3 signatures. Per file: if `p.comments` is `None` (always so with the defaults), run the regex path without resolving anything up front; it resolves lazily on its first match, as Task 3 set up. If `p.comments` is `Some`, resolve the syntax once (`resolve` does not allocate, Task 3): a known syntax runs the comment path, an unknown one the regex path, with the already-resolved `None` handed to its sink.

**Comment path (spec 3.5):**

1. Search with `detector.candidates` through the same `Searcher`. No hit ends the work.
2. For text held in memory, collect the candidate lines (each line once, however many candidates it has), call `block_starts` once, then `accept_line` per candidate line with `tag_at = |l, at| detector.tag_at(l, at)`, `markdown = is_markdown(path, language_id)` and one reused `Vec<Hit>` that is cleared before each line. For a file over `HEAP_LIMIT`, which is streamed, judge each candidate line as it arrives with `in_block = false`.
3. Every `Hit` of the line becomes a `Todo` with today's shape, in line order: the match runs from `Hit.start` to the tag end; the text window runs from `Hit.start` to the line end (capped), also when another hit follows on the line, exactly as two regex matches on one line behave today; `before`, `text_end`, positions, the 1,000-byte window and sub-tags come from the code the regex path uses. Factor the body of the `find_iter` closure in `todos_from_lines` into one private function that both paths call; the comment path passes the tag range to `extract_at` instead of searching for it again.
4. Lines are passed to `accept_line` without their `\n` or `\r\n`.

`tag_at`: match the anchored whole-word alternation on `&line[at..]`. A regex `\b` at offset 0 of a slice is always true, so check the left side by hand: reject when the tag is whole-word, starts with a word character, and the character before `at` is a word character.

`pattern::build`: when `cfg.comment_aware_active()`, treat `enable_multi_line` as `false` everywhere in `build` (`multi_line`, `dot_matches_new_line`, `flag_prefix`).

- [ ] **Step 1: Write the failing tests**

In `pattern.rs`:

```rust
#[test]
fn the_detector_exists_only_while_comment_aware_is_active() {
    assert!(build(&CoreConfig::default()).unwrap().comments.is_none());
    assert!(build(&CoreConfig { comment_aware: true, ..Default::default() }).unwrap().comments.is_some());
    let custom = CoreConfig { comment_aware: true, regex: r"($TAGS)".into(), ..Default::default() };
    assert!(build(&custom).unwrap().comments.is_none());
    let multi = CoreConfig { comment_aware: true, enable_multi_line: true, ..Default::default() };
    assert!(!build(&multi).unwrap().multi_line, "enableMultiLine has no effect while active");
}

#[test]
fn tag_at_checks_the_leading_boundary() {
    let mut cfg = CoreConfig { comment_aware: true, ..Default::default() };
    let d = build(&cfg).unwrap().comments.unwrap();
    assert_eq!(d.tag_at(b"// TODO x", 3), Some(7));
    assert_eq!(d.tag_at(b"// TODOS", 3), None);
    assert_eq!(d.tag_at(b"REMTODO x", 3), None);
    assert_eq!(d.tag_at(b"//TODO", 2), Some(6));
    assert_eq!(d.tag_at(b"x[ ]y", 1), Some(4), "a tag with no word characters has no boundary");
    assert_eq!(d.tag_at(b"// x TODO", 3), None, "anchored at the offset");
    cfg.whole_word_by_tag.insert("TODO".into(), false);
    let d = build(&cfg).unwrap().comments.unwrap();
    assert_eq!(d.tag_at(b"// TODOS", 3), Some(7));
}
```

In `extract.rs`:

```rust
#[test]
fn extract_at_strips_the_closer_of_a_block_opened_on_an_earlier_line() {
    let p = build(&CoreConfig { comment_aware: true, ..Default::default() }).unwrap();
    let syntax = p.syntax.resolve("a.c", None);
    assert_eq!(extract_at(&p, "* TODO done */", (2, 6), syntax, true).after, "done");
    assert_eq!(extract_at(&p, "* TODO done */", (2, 6), syntax, false).after, "done */");
}
```

In `scanner.rs`, with `fn aware() -> CoreConfig { CoreConfig { comment_aware: true, ..Default::default() } }` and `fn afters(t: &[Todo]) -> Vec<&str>`:

```rust
#[test]
fn comment_path_equals_regex_path_for_plain_leader_lines() {
    let sub = |c: CoreConfig| CoreConfig { sub_tag_regex: r"^\s*\((.*?)\)".into(), ..c };
    for (path, text) in [
        ("a.ts", "// TODO one\n"), ("a.ts", "let y = 1; // FIXME two\n"), ("a.py", "# BUG three\n"),
        ("a.c", "/* HACK four */\n"), ("a.md", "<!-- TODO five -->\n"), ("a.md", "- [ ] six\n"),
        ("a.md", "  - [x] seven\n"), ("a.el", "; XXX eight\n"), ("a.ts", "// TODO(alice) nine\n"),
        ("a.ts", "ééé // TODO utf\n"), ("a.ts", "// TODO a\r\n// TODO b\r\n"),
        ("a.ts", "x\n\n  // TODO last line no newline"),
        // Decorated leaders start where the regex starts (Decision 9).
        ("a.rs", "/// TODO doc\n"), ("a.py", "## TODO hashes\n"), ("a.el", ";;; TODO semis\n"),
        ("a.ts", "  //// FIXME four slashes\n"),
        // Two comments on one line give two todos in both modes (Decision 8).
        ("a.c", "/* TODO a */ x /* FIXME b */\n"), ("a.c", "/* TODO a */ foo(); // FIXME b\n"),
    ] {
        assert_eq!(scan(sub(aware()), text, path), scan(sub(CoreConfig::default()), text, path), "{path}: {text}");
        assert!(!scan(aware(), text, path).is_empty(), "{path}: {text}");
    }
}

#[test]
fn comment_aware_drops_code_and_foreign_leaders() {
    let text = "TODO = 1;\n# TODO hash\ns = \"http://TODO\";\n// see TODO\n// TODO a # FIXME b\n";
    assert_eq!(afters(&scan(aware(), text, "a.c")), ["a # FIXME b"]);
    assert_eq!(scan(CoreConfig::default(), text, "a.c").len(), 5);
}

#[test]
fn two_comments_on_one_line_give_two_todos() {
    let t = scan(aware(), "/* TODO a */ foo(); // FIXME b\n", "a.c");
    assert_eq!((t[0].tag.as_str(), t[1].tag.as_str()), ("TODO", "FIXME"));
    assert_eq!(t[1].start, Position { line: 0, character: 20 });
    assert_eq!(t[1].after, "b");
    assert_eq!(scan(aware(), "// TODO a # FIXME b\n", "a.php").len(), 1);
}

#[test]
fn a_decorated_leader_keeps_the_regex_start_and_before() {
    let t = scan(aware(), "/// TODO doc\n", "a.rs");
    assert_eq!(t[0].start, Position { line: 0, character: 1 });
    assert_eq!((t[0].before.as_str(), t[0].after.as_str()), ("/", "doc"));
    // The default regex does not match `//!` or `/**`; these start at the comment start.
    let t = scan(aware(), "//! TODO inner\n/** FIXME open\n */\n", "a.rs");
    assert_eq!(afters(&t), ["inner", "open"]);
    assert_eq!((t[0].start.character, t[1].start.character), (0, 0));
}

#[test]
fn a_false_block_from_a_single_quoted_glob_keeps_real_comments() {
    // The `/*` in the first glob opens a block that the `*/` on line 2 closes.
    let text = "const a = '**/*.ts';\n// FIXME one\n/* TODO two */\n/** HACK three\n */\nconst b = '**/*.js';\n";
    let t = scan(aware(), text, "eslint.config.js");
    assert_eq!(afters(&t), ["one", "two", "three"]);
    assert_eq!(t.iter().map(|t| t.start.line).collect::<Vec<_>>(), [1, 2, 3]);
    // The price of the bias: a code line that starts with a tag inside the false block counts.
    let t = scan(aware(), "const a = '**/*.ts';\nTODO = 1;\n/* FIXME x */\n", "a.js");
    assert_eq!(t.len(), 2);
}

#[test]
fn comment_aware_finds_block_continuation_lines() {
    let t = scan(aware(), "/**\n * TODO javadoc\n * FIXME closes here */\nint x;\n", "A.java");
    assert_eq!(afters(&t), ["javadoc", "closes here"]);
    assert_eq!(t[0].start, Position { line: 1, character: 1 });
    assert_eq!(t[0].tag_start, Some(Position { line: 1, character: 3 }));
    assert_eq!(t[0].before, "");
    assert_eq!(afters(&scan(aware(), "<!--\nTODO inner\n-->\n", "a.html")), ["inner"]);
    assert!(scan(CoreConfig::default(), "/**\n * TODO javadoc\n */\n", "A.java").is_empty());
}

#[test]
fn markdown_headings_stop_matching_and_list_items_stay() {
    let text = "# BUG fixes\nTODO plain\n- [ ] task\n1. TODO numbered\n<!-- FIXME note -->\n";
    assert_eq!(afters(&scan(aware(), text, "docs/a.md")), ["task", "numbered", "note"]);
}

#[test]
fn mixed_files_use_the_merged_syntax() {
    let text = "<!-- TODO markup -->\n<script>\n// FIXME script\n/* HACK block */\n</script>\n";
    assert_eq!(afters(&scan(aware(), text, "App.vue")), ["markup", "script", "block"]);
}

#[test]
fn unknown_languages_fall_back_to_the_regex() {
    assert_eq!(afters(&scan(aware(), "TODO plain\n", "notes.txt")), ["plain"]);
    assert_eq!(afters(&scan(aware(), "# TODO any leader\n", "x.unknown")), ["any leader"]);
}

#[test]
fn a_custom_regex_turns_comment_aware_off() {
    let cfg = CoreConfig { regex: r"($TAGS)".into(), ..aware() };
    assert_eq!(scan(cfg, "x TODO y\n", "a.ts").len(), 1);
}

#[test]
fn comment_aware_implies_whole_word_unless_overridden() {
    assert!(scan(aware(), "// TODOS\n", "a.ts").is_empty());
    assert!(scan(aware(), "TODOS\n", "notes.txt").is_empty(), "the regex fallback uses the same alternation");
    let mut cfg = aware();
    cfg.whole_word_by_tag.insert("TODO".into(), false);
    assert_eq!(afters(&scan(cfg, "// TODOS\n", "a.ts")), ["S"]);
}

#[test]
fn a_custom_pattern_decides_what_a_comment_is() {
    let mut cfg = aware();
    cfg.custom_patterns = vec![serde_json::from_value(serde_json::json!(
        {"extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]]})).unwrap()];
    assert_eq!(afters(&scan(cfg, "# TODO no\n// TODO yes\n/*\n TODO block\n*/\n", "main.bicep")), ["yes", "block"]);
}

#[test]
fn a_language_id_picks_the_syntax_for_a_pathless_document() {
    let p = build(&aware()).unwrap();
    let t = scan_text(&p, b"# TODO py\n// TODO not python\n", "untitled:Untitled-1", Some("python"));
    assert_eq!(afters(&t), ["py"]);
}

#[test]
fn an_unterminated_block_opener_does_not_swallow_the_file() {
    assert_eq!(afters(&scan(aware(), "/* open\nTODO = 1\n// TODO real\n", "a.ts")), ["real"]);
    assert_eq!(afters(&scan(aware(), "x = \"\"\"\nTODO = 1\n# TODO real\n", "a.py")), ["real"]);
}

#[test]
fn crlf_comment_lines_keep_clean_afters() {
    let t = scan(aware(), "/*\r\n * TODO a */\r\n// FIXME b\r\n", "a.ts");
    assert_eq!(afters(&t), ["a", "b"]);
    assert_eq!(t[1].start, Position { line: 2, character: 0 });
}

#[test]
fn invalid_utf8_and_non_ascii_before_the_tag_keep_positions() {
    let (on, off) = (build(&aware()).unwrap(), build(&CoreConfig::default()).unwrap());
    for text in [&b"caf\xe9 // TODO latin1\n"[..], b"// TODO caf\xe9\n", "ééé /* TODO é */\n".as_bytes()] {
        assert_eq!(scan_text(&on, text, "a.c", None), scan_text(&off, text, "a.c", None));
    }
    // A block continuation line with invalid bytes must not panic.
    assert_eq!(scan_text(&on, b"/*\n \xff\xfe TODO x\n * TODO y \xe9\n*/\n", "a.c", None).len(), 1);
}

#[test]
fn case_insensitive_comment_aware_uses_the_configured_spelling() {
    let cfg = CoreConfig { regex_case_sensitive: false, ..aware() };
    let t = scan(cfg, "// todo lower\n", "a.ts");
    assert_eq!((t[0].tag.as_str(), t[0].after.as_str()), ("TODO", "lower"));
}

#[test]
fn streamed_files_judge_each_line_outside_a_block() {
    // Same file shape as `files_over_the_heap_limit_are_streamed_in_line_mode`,
    // named big.ts, starting "/*\n * TODO in block\n*/\n// TODO first\n" and
    // ending "TODO = 1\n// FIXME last\n".
    // Expect tags ["TODO", "FIXME"] with afters ["first", "last"]: the
    // continuation line is not seen without whole-file block state, and the
    // code line is still rejected.
}
```

In `decorations.rs` tests (spec 4.4):

```rust
#[test]
fn a_comment_path_todo_the_regex_does_not_match_gets_no_capture_groups() {
    // Settings: regex.commentAware true, customHighlight TODO type "capture-groups:1,3".
    // Text "/**\n * TODO javadoc\n */\n// TODO plain\n" scanned as "A.java".
    // The result has ranges for line 3 only; the todo on line 1 contributes none.
    // Then scan "/// TODO doc\n" as "a.rs" with the same settings, once with commentAware
    // true and once false: the capture-group ranges are equal and not empty (Decision 9).
}
```

Write the last two tests out in full, following the neighbouring tests in each file.

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib -- scanner::tests pattern::tests extract::tests`
Expected: compile errors for `comments`, `tag_at` and `extract_at`.

- [ ] **Step 3: Implement `CommentDetector`, `extract_at` and the comment path**

Build `candidates` with the same builder settings as the main matcher (multi-line anchors on, case flag, CRLF) and no line-terminator override. Files with no candidate must do no lexing and no allocation beyond the search itself; the up-front `resolve` call is allocation-free (Task 3). The regex path stays lazy: with `p.comments` absent, a file with no match never calls `resolve`.

- [ ] **Step 4: Run and see them pass**

Run: `cargo test --all --locked`
Expected: all pass; the two existing snapshots are unchanged.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src
git commit -m "feat(core): comment-aware detection path in the scanner"
```

---

### Task 6: Server wiring and protocol version 2

**Files:**
- Modify: `crates/clippings-core/src/lib.rs` (`PROTOCOL_VERSION = 2`)
- Modify: `crates/clippings-core/src/documents.rs`, `crates/clippings-core/src/server/mod.rs`
- Modify: `crates/clippings-core/examples/memprofile.rs` (its `Document { … }` literal gains `language_id: String::new()`; without it `cargo test --all` and `cargo clippy --all-targets` fail). `grep -rn 'Document {' crates` finds every literal.
- Modify: `extension/src/protocol.ts` (`PROTOCOL_VERSION = 2`)
- Modify (version literals, 1 to 2; skip this whole line and the two `PROTOCOL_VERSION` lines above if the constant is already 2, see the note below): `crates/clippings-core/src/protocol.rs` test, `crates/clippings-core/src/server/tests.rs` (2 places), `crates/clippings-core/tests/server.rs` (`Client::start`), `crates/clippings/tests/cli.rs`, `crates/clippings/tests/lsp.rs` (2 places; the mismatch test keeps `0`), `extension/src/test/unit/serverResolution.test.ts` (the fake probe info, the `assert.equal(info.protocolVersion, …)` and the `needs 1` message pattern), `extension/src/test/integration/server.test.ts` (3 fake probe scripts), `scripts/smoke-tillix.py`, `scripts/memprofile.py`
- Test: `crates/clippings-core/src/server/tests.rs`, `crates/clippings-core/tests/server.rs`

**Interfaces:**
- Consumes: `scan_text(p, text, path, language_id)`, `ScanPattern.syntax_warnings`, `CoreConfig::comment_aware_active`.
- Consumes also: `CoreConfig::comment_aware_ignored` (Task 1), `SyntaxTable::new` (Task 3).
- Produces: `Document` gains `pub language_id: String`, set from `TextDocumentItem.language_id` in `didOpen`. `Server::scan_document` passes `Some(&doc.language_id)` only when the document's URI scheme is `untitled` or `vscode-notebook-cell` and the id is not empty; otherwise `None`.
- Produces: `Server` gains `syntax_warnings: Vec<String>` and `comment_aware_ignored: bool` (both private, readable by `server/tests.rs`). `Server::rebuild_scan_state` sets them from the **current** configuration on every call: when `pattern::build` succeeds, `syntax_warnings` is a copy of the new pattern's; when it fails, the old pattern is kept as today but `syntax_warnings` is `SyntaxTable::new(&core).1`, so a fixed or removed custom entry stops being reported even while the regex is broken. `Server::send_status` appends `self.syntax_warnings` after the configuration warning; it does not read `self.pattern.syntax_warnings`.
- Produces: the info line. In `rebuild_scan_state`, compute `let ignored = core.comment_aware_ignored();`. Log, at info level, exactly `regex.commentAware has no effect: regex.regex is not the default` only when `ignored && !self.comment_aware_ignored`, then store `ignored`. The field starts `false`, so the line appears once at startup or at the configure that makes the condition true, and not again on workspace-folder changes or unrelated rescans (`rebuild_scan_state` also runs from `didChangeWorkspaceFolders`).

**If `PROTOCOL_VERSION` is already 2.** The compound-files, scan-progress and todo-actions plans of the same batch also bump it. Check first: `grep -n 'PROTOCOL_VERSION' crates/clippings-core/src/lib.rs extension/src/protocol.ts`. If both say 2 and no release was cut since, do not touch the constant or any version literal, and skip the Step 4 grep; `a_version_1_client_is_rejected` may already exist under that or another name, in which case keep the existing one and do not add a duplicate. Everything else in this task still applies.

- [ ] **Step 1: Write the failing tests**

In `crates/clippings-core/src/server/tests.rs`, add `fn open_as(s: &mut Server, uri: &str, language_id: &str, text: &str, now: Instant)` beside `open`, and:

```rust
#[test]
fn an_untitled_document_resolves_its_syntax_by_language_id() {
    // server(root, json!({"regex": {"commentAware": true}}), NativeFs)
    // open_as "untitled:Untitled-1", "python", "# TODO py\n// TODO not python\n"
    // -> s.docs.get(uri).todos afters == ["py"]
    // open_as "untitled:Untitled-2", "typescript", same text -> ["not python"]
}

#[test]
fn a_notebook_cell_resolves_by_its_cell_language() {
    // commentAware on; open_as "vscode-notebook-cell:/w/nb.ipynb#c1", "python",
    // "# TODO cell\n// TODO no\n" -> afters == ["cell"]
}

#[test]
fn an_untitled_document_with_a_path_keeps_its_path_syntax() {
    // Default settings. open_as "untitled:/w/new.ts", "typescript", "/* TODO x */\n"
    // -> afters == ["x"], as before this plan (the closer is stripped by the .ts rule).
    // Same with language id "plaintext".
    // With regex.commentAware true and language id "python": "# TODO py\n// TODO no\n" -> ["py"]
    // (an id that resolves wins over the path).
}

#[test]
fn disk_and_buffer_agree_for_a_custom_language_id() {
    // Settings: regex.commentAware true,
    //   languages.customPatterns [{"languageIds": ["bicep"], "lineComments": ["//"]}],
    //   languageAssociations {"bicep": {"extensions": [".bicep"], "filenames": [], "filenamePatterns": []}}.
    // Write root/main.bicep = "// TODO infra\nTODO = 1\n# TODO hash\n", run the walk.
    // afters(&s, &path) == Some(["infra"]).
    // open_as file_uri(&path), "plaintext", same text -> the document's todos have afters ["infra"].
}

#[test]
fn a_bad_custom_entry_is_a_status_warning_and_the_others_apply() {
    // languages.customPatterns [{"extensions": ["a"]}, {"extensions": ["zz"], "lineComments": ["%%"]}],
    // regex.commentAware true; root/x.zz = "%% TODO kept\n".
    // last_status.warnings contains "languages.customPatterns[0]: no lineComments or blockComments";
    // afters for x.zz == ["kept"].
    // A configure without the bad entry clears the warning.
}

#[test]
fn syntax_warnings_follow_the_configuration_even_when_the_regex_is_broken() {
    // Start with languages.customPatterns [{"extensions": ["a"]}]: the warning is in last_status.
    // configure with regex.regex "(" (does not compile) and customPatterns []:
    // last_status.error is Some, and warnings no longer contain "languages.customPatterns[0]".
    // configure with regex.regex "(" and customPatterns [{"lineComments": ["#"]}]:
    // warnings contain "languages.customPatterns[0]: no languageIds, extensions, filenames or filenameGlobs".
}

#[test]
fn the_ignored_comment_aware_flag_is_set_once_per_change() {
    // server(root, json!({"regex": {"commentAware": true}}), NativeFs): s.comment_aware_ignored == false.
    // configure with regex {"commentAware": true, "regex": "($TAGS)"}: true (this is when the line is logged).
    // A workspace-folder change (didChangeWorkspaceFolders adding a second temp dir): still true;
    // rebuild_scan_state ran again and, the flag being already set, logged nothing.
    // configure back to the default regex: false.
}
```

In `crates/clippings-core/tests/server.rs`:

```rust
#[test]
fn turning_comment_aware_on_rescans_and_changes_the_tree() {
    // workspace() plus root/c.ts = "TODO = 1\n". Start, settle: the root's children are ["src", "b.ts", "c.ts"].
    // notify clippings/configure with settings() + {"regex": {"commentAware": true}}.
    // expect status scanning == true, then scanning == false, then treeChanged.
    // The root's children are ["src", "b.ts"].
}

#[test]
fn a_wrongly_typed_custom_pattern_names_its_path() {
    // Client::start with {"languages": {"customPatterns": [{}, {"lineComments": "#"}]}}.
    // The first status warning starts with
    // "Invalid configuration, using the defaults: languages.customPatterns[1].lineComments: invalid type".
}

#[test]
fn a_version_1_client_is_rejected() {
    // Client::start_with(&root, json!({ "protocolVersion": 1 }), true); join the thread.
    // The error contains "protocol version mismatch: client Some(1), server 2".
}
```

Write each test body out in full, using the helpers already in the file (`server`, `open`, `afters`, `next_walk`, `Client::start`, `settled_top`, `expect`, `children`, `labels`).

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings-core --lib server::tests && cargo test -p clippings-core --test server`
Expected: the new tests fail (no `language_id` on `Document`; a version-1 client is accepted).

- [ ] **Step 3: Implement**

Unless the constant is already 2 (see the note under Interfaces), bump it on both sides and every literal listed under Files. Keep each fake probe script's intent in `server.test.ts`: the ones that stand for a compatible server now report 2. In `serverResolution.test.ts` the expected message becomes `/protocol version 0, but this extension needs 2/`.

- [ ] **Step 4: Run and see them pass**

Run: `cargo test --all --locked && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
Expected: all pass. If this task did the bump: `grep -rn '"protocolVersion": 1\|protocolVersion":1\|protocolVersion: 1' crates extension/src scripts` prints only the `a_version_1_client_is_rejected` test. Then `cargo clippy --locked --all-targets -- -D warnings` passes, which also proves `examples/memprofile.rs` still compiles.

- [ ] **Step 5: Commit**

```bash
git add crates extension/src scripts/smoke-tillix.py scripts/memprofile.py
git commit -m "feat(server): language ids on documents, syntax warnings in status, protocol version 2"
```

---

### Task 7: CLI flags and golden tests

**Files:**
- Modify: `crates/clippings/src/main.rs`
- Modify: `crates/clippings-core/tests/support/mod.rs`, `crates/clippings-core/tests/golden.rs`
- Create (generated, reviewed): `crates/clippings-core/tests/snapshots/golden__detection_regex_scan.snap`, `golden__detection_comment_aware_scan.snap`, `golden__detection_whole_word_scan.snap`
- Test: `crates/clippings/tests/cli.rs`, `crates/clippings-core/tests/golden.rs`

**Interfaces:**
- Consumes: `CoreConfig.comment_aware`, `.whole_word`, `.custom_patterns`.
- Produces: `clippings scan` and `clippings watch` accept `--comment-aware` and `--whole-word`; `fn load_config(config: Option<PathBuf>, hidden: bool, no_ignore: bool, comment_aware: bool, whole_word: bool) -> Result<CoreConfig>` ORs them into the loaded configuration. `pub fn build_detection_fixture(root: &Path)` in `tests/support/mod.rs`.

Flag help text: `--comment-aware`: "Count a tag only as the first token of a comment (clippings.regex.commentAware)." `--whole-word`: "Match tags as whole words (clippings.regex.wholeWord)."

`build_detection_fixture` writes exactly these files (no `git init`, no ignore files):

| Path | Contents |
|---|---|
| `java/Doc.java` | `/**\n * TODO javadoc line\n * FIXME closes here */\nclass Doc { int TODO = 1; } // HACK trailing\n` |
| `web/App.vue` | `<!-- TODO markup -->\n<script>\n// FIXME script\nconst u = "http://TODO";\n</script>\n` |
| `docs/guide.md` | `# BUG fixes\n\nTODO plain text\n- [ ] task item\n1. TODO numbered\n<!--\nFIXME inside html\n-->\n` |
| `src/strings.ts` | `const a = "// TODO in a string";\nconst b = 'x'; // TODO after a string\n// see TODO later\n` |
| `src/words.ts` | `// TODOS plural\n// BUGGY word\n// BUG real\n` |
| `infra/main.bicep` | `// TODO bicep line\n# TODO not bicep\n/*\n  FIXME bicep block\n*/\n` |
| `Justfile` | `# TODO just recipe\n` |
| `notes.txt` | `TODO plain file\n` |

- [ ] **Step 1: Write the failing tests**

In `golden.rs`, with a `detection_fixture()` helper shaped like `fixture()`, `fn scan(cfg: &CoreConfig) -> ScanReport` that builds that fixture and calls `scan_report`, and `fn custom() -> Vec<CustomPattern>` holding the two entries of the spec's example (bicep; `Justfile` and `*.just`):

```rust
#[test]
fn detection_fixture_regex_scan_matches_golden() {
    let cfg = CoreConfig { custom_patterns: custom(), ..Default::default() };
    insta::assert_json_snapshot!("detection_regex_scan", scan(&cfg));
}

#[test]
fn detection_fixture_comment_aware_scan_matches_golden() {
    let cfg = CoreConfig { comment_aware: true, custom_patterns: custom(), ..Default::default() };
    let report = scan(&cfg);
    let afters: Vec<(String, Vec<String>)> = /* (path, afters) per file */;
    assert_eq!(afters, [
        ("Justfile", vec!["just recipe"]),
        ("docs/guide.md", vec!["task item", "numbered", "inside html"]),
        ("infra/main.bicep", vec!["bicep line", "bicep block"]),
        ("java/Doc.java", vec!["javadoc line", "closes here", "trailing"]),
        ("notes.txt", vec!["plain file"]),
        ("src/strings.ts", vec!["after a string"]),
        ("src/words.ts", vec!["real"]),
        ("web/App.vue", vec!["markup", "script"]),
    ].map(|(p, a)| (p.to_string(), a.into_iter().map(String::from).collect())));
    insta::assert_json_snapshot!("detection_comment_aware_scan", report);
}

#[test]
fn detection_fixture_whole_word_scan_matches_golden() {
    let cfg = CoreConfig { whole_word: true, custom_patterns: custom(), ..Default::default() };
    let report = scan(&cfg);
    // src/words.ts has exactly one todo, "BUG real"; every other file equals the regex-mode report.
    insta::assert_json_snapshot!("detection_whole_word_scan", report);
}
```

In `crates/clippings/tests/cli.rs`:

```rust
#[test]
fn scan_comment_aware_and_whole_word_flags() {
    // Temp dir with a.ts = "TODO = 1\n// TODO real\n// TODOS plural\n".
    // `scan <dir>` prints 3 lines.
    // `scan --whole-word <dir>` prints 2 lines (no "TODO S plural" line).
    // `scan --comment-aware <dir>` prints exactly one line ending "TODO real".
    // `scan --help` mentions both flags.
}
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p clippings --test cli scan_comment_aware_and_whole_word_flags && cargo test -p clippings-core --test golden detection`
Expected: the CLI test fails with "unexpected argument '--comment-aware'"; the golden tests fail to compile (`build_detection_fixture` missing).

- [ ] **Step 3: Implement the flags and the fixture builder**

- [ ] **Step 4: Record and review the new snapshots**

Run: `INSTA_UPDATE=always cargo test -p clippings-core --test golden detection`
Then read the three new `.snap` files. Check in `golden__detection_comment_aware_scan.snap` that the `java/Doc.java` todo on line 1 starts at character 1 with an empty `before`, and that `git status --short crates/clippings-core/tests/snapshots` lists only the three new files.

- [ ] **Step 5: Run everything**

Run: `cargo test --all --locked`
Expected: all pass, including `default_scan_matches_golden` and `sub_tag_and_multi_line_scan_matches_golden` against their untouched snapshots.

- [ ] **Step 6: Commit**

```bash
git add crates/clippings/src/main.rs crates/clippings/tests/cli.rs crates/clippings-core/tests
git commit -m "feat(cli): --comment-aware and --whole-word, with goldens for the detection fixture"
```

---

### Task 8: Extension settings, importer keys and language associations

**Files:**
- Modify: `extension/package.json` (the configuration group that holds `clippings.regex.*`, and a new **Languages** group after it)
- Modify: `extension/src/importer/keys.ts`
- Create: `extension/src/config/languages.ts`
- Modify: `extension/src/config/configuration.ts`, `extension/src/config/read.ts`, `extension/src/config/sync.ts`, `extension/src/extension.ts`
- Modify (other `buildConfiguration` callers, which stop typechecking when `GROUPS` and `ConfigurationSources` grow): `extension/src/test/unit/contextKeys.test.ts`, `extension/src/test/unit/expansion.test.ts`, `extension/src/test/unit/icons.test.ts`. Each passes a literal `groups` object and no thunks. Add `languages: {}` to `groups` and `contributedLanguages: () => []`, `fileAssociations: () => ({})` beside `filesExclude`. `grep -rln 'buildConfiguration' extension/src` lists every caller; fix any other it shows.
- Test: `extension/src/test/unit/manifest.test.ts`, `importer.test.ts`, `configuration.test.ts`, `protocol.test.ts`; create `extension/src/test/unit/languages.test.ts`

**Interfaces:**
- Consumes: `CustomPattern`, `Languages`, `LanguageAssociation`, `Settings` from `extension/src/protocol.ts` (Task 1).
- Produces (in `languages.ts`, no `vscode` import):

```ts
export interface ContributedLanguage { id: string; extensions?: string[]; filenames?: string[]; filenamePatterns?: string[] }
/** The distinct `languageIds` named in a `clippings.languages` group, in first-seen order. */
export function configuredLanguageIds(languages: unknown): string[];
/** Associations for `ids` only: contributed languages merged with `files.associations`. */
export function languageAssociations(
  ids: readonly string[],
  contributed: readonly ContributedLanguage[],
  fileAssociations: unknown,
): Record<string, LanguageAssociation>;
```

- Produces (in `configuration.ts`): `GROUPS` gains `'languages'`; `ConfigurationSources` gains `contributedLanguages: () => ContributedLanguage[]` and `fileAssociations: () => unknown` (thunks, so nothing is read when no `languageIds` are configured); `buildConfiguration` fills `languages` and `languageAssociations`.
- Produces (in `sync.ts`): `export function usesLanguageIds(settings: Settings): boolean`.
- `read.ts`: `contributedLanguages` returns `vscode.extensions.all.flatMap((e) => e.packageJSON?.contributes?.languages ?? [])`; `fileAssociations` returns `vscode.workspace.getConfiguration('files').get('associations')`; `affectsServer` also covers `files.associations`.
- `extension.ts`: subscribe `vscode.extensions.onDidChange(() => { if (usesLanguageIds(sync.current)) sync.push(); })`.

**Rules for `languageAssociations`:**

- The result has a key for every id in `ids`, even with nothing contributed (three empty arrays), and no other keys. An empty `ids` returns `{}` without touching the other arguments.
- Contributed entries with the same id are concatenated in order; duplicates are dropped; values that are not strings are dropped.
- `files.associations` is an object of glob to language id. For an entry whose value is in `ids`: a key of the form `*.ext` with no other glob characters (`*`, `?`, `[`, `{`, `/`) adds `.ext` to `extensions`; a key with no glob characters and no `/` adds to `filenames`; anything else adds to `filenamePatterns`.

**Manifest entries** (all `"scope": "window"`). The three `clippings.regex.*` entries are appended to the Regex group's `properties`. `clippings.languages.customPatterns` is the one property of a new configuration object `{ "title": "Languages", "order": 7, "properties": { … } }` placed directly after Regex; add 1 to the `order` of every group that had 7 or more (Server becomes 8, and so on if another plan added a group):

- `clippings.regex.commentAware`: boolean, default `false`. Description: "Count a tag only when it is the first token of a comment for the file's language, or of a Markdown list item. Applies only while `#clippings.regex.regex#` is the default; files whose language is unknown are matched by the regex as before."
- `clippings.regex.wholeWord`: boolean, default `false`. Description: "Match tags expanded from **($TAGS)** as whole words only, so `BUG` does not match inside `DEBUG`."
- `clippings.regex.wholeWordByTag`: object, default `{}`, `additionalProperties: { "type": "boolean" }`. Description: "Per-tag override of whole-word matching, e.g. `{ \"BUG\": true, \"TODO\": false }`. Keys are tags exactly as spelled in `#clippings.general.tags#`."
- `clippings.languages.customPatterns`: array, default `[]`, items `{ "type": "object", "additionalProperties": false, "properties": … }` with `languageIds`, `extensions`, `filenames`, `filenameGlobs`, `lineComments` as arrays of strings and `blockComments` as an array of `{ "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 }`. Each property carries the "Meaning" text from the table in spec section 2.1. Description: "Comment syntax for languages Clippings does not know, or corrections to ones it does. An entry replaces the built-in syntax for the files it matches." The `languageIds` property description is the spec's "Meaning" text plus: "For files on disk a language id works only through the file associations of extensions installed where Clippings runs, and through `#files.associations#`. In a remote window (SSH, WSL, containers) use `extensions` or `filenames` if a language extension is installed only on the local side."

**Remote windows.** Clippings is `extensionKind: ["workspace"]`, so in a remote window it runs on the remote side, and `vscode.extensions.all` is expected to list only the extensions of that extension host (listing across hosts is a proposed API; this is from memory of the VS Code API, not verified for this plan). A grammar-only language extension installed locally is then invisible, its id gets three empty arrays, and `languageIds` does nothing for files on disk. That is the documented behaviour, not an error: spec 4.1 already says an id nobody contributes has no path matchers. `extensions`, `filenames` and `filenameGlobs` never depend on installed extensions. The manifest text above and the README text in Task 9 say so; no warning is added.

- [ ] **Step 1: Write the failing tests**

`manifest.test.ts`: the count test's number goes up by 4, in its title and in its assertion. On today's tree that is `declares 69 settings, all window scoped except server.path` and `keys.length === 69` (65 plus 4); if another 2026-12-25 plan has already added settings, read the current number from the file and add 4 to that. Then add:

```ts
it('declares the detection settings with their defaults and schema', () => {
  assert.equal(settings['clippings.regex.commentAware']?.default, false);
  assert.equal(settings['clippings.regex.wholeWord']?.default, false);
  assert.deepEqual(settings['clippings.regex.wholeWordByTag']?.default, {});
  assert.deepEqual(settings['clippings.languages.customPatterns']?.default, []);
  const groups = manifest.contributes.configuration;
  const regex = groups.find((g) => 'clippings.regex.regex' in g.properties);
  for (const key of ['regex.commentAware', 'regex.wholeWord', 'regex.wholeWordByTag']) {
    assert.ok(regex && `clippings.${key}` in regex.properties, `${key} sits in the Regex group`);
  }
  const languages = groups.find((g) => g.title === 'Languages');
  assert.ok(languages && 'clippings.languages.customPatterns' in languages.properties, 'customPatterns sits in the Languages group');
  // Languages comes directly after Regex, and no two groups share an order.
  assert.equal(languages?.order, (regex?.order ?? 0) + 1);
  assert.equal(new Set(groups.map((g) => g.order)).size, groups.length);
  const items = (settings['clippings.languages.customPatterns'] as { items: { additionalProperties: boolean; properties: Record<string, unknown> } }).items;
  assert.equal(items.additionalProperties, false);
  assert.deepEqual(Object.keys(items.properties).sort(),
    ['blockComments', 'extensions', 'filenameGlobs', 'filenames', 'languageIds', 'lineComments']);
});
```

`importer.test.ts`: the `NEW_KEYS` count goes up by 4, in the title and in the assertion; `CARRIED_KEYS` stays 61. On today's tree that is `cover exactly the manifest settings: 61 carried and 8 new` with `NEW_KEYS.length === 8` (4 plus 4); otherwise the current number plus 4. Also add `assert.ok('skip' in mapSetting('regex.commentAware', true))` (todo-tree never had the key, so nothing imports into it).

(If the `Manifest` type in `manifest.test.ts` has no `title` or `order` on its configuration entries, add `title: string; order: number`.)

`languages.test.ts`:

```ts
describe('language associations', () => {
  const contributed = [
    { id: 'bicep', extensions: ['.bicep'], filenames: ['bicepconfig'] },
    { id: 'bicep', extensions: ['.bicep', '.bicepparam'], filenamePatterns: ['*.bicep.tmpl'] },
    { id: 'python', extensions: ['.py'] },
    { id: 'odd', extensions: [3, '.odd'] as unknown as string[] },
  ];

  it('collects the configured ids in order, once each', () => {
    assert.deepEqual(configuredLanguageIds({ customPatterns: [
      { languageIds: ['bicep', 'odd'] }, { extensions: ['x'] }, { languageIds: ['bicep', 7] }, 'junk',
    ] }), ['bicep', 'odd']);
    assert.deepEqual(configuredLanguageIds(undefined), []);
    assert.deepEqual(configuredLanguageIds({ customPatterns: 'nope' }), []);
  });

  it('returns associations for the named ids only', () => {
    assert.deepEqual(languageAssociations(['bicep', 'ghost', 'odd'], contributed, undefined), {
      bicep: { extensions: ['.bicep', '.bicepparam'], filenames: ['bicepconfig'], filenamePatterns: ['*.bicep.tmpl'] },
      ghost: { extensions: [], filenames: [], filenamePatterns: [] },
      odd: { extensions: ['.odd'], filenames: [], filenamePatterns: [] },
    });
  });

  it('sorts files.associations keys into extensions, filenames and patterns', () => {
    const a = languageAssociations(['bicep'], [], {
      '*.txt': 'bicep', 'Deployfile': 'bicep', '**/infra/*.cfg': 'bicep', '*.d.*': 'bicep', '*.py': 'python', 'x': 5,
    });
    assert.deepEqual(a.bicep, {
      extensions: ['.txt'], filenames: ['Deployfile'], filenamePatterns: ['**/infra/*.cfg', '*.d.*'],
    });
  });

  it('returns an empty map for no ids', () => {
    assert.deepEqual(languageAssociations([], contributed, { '*.txt': 'bicep' }), {});
  });
});
```

`configuration.test.ts`: add `languages` to the `groups` of the existing calls (the test title `nests the five groups…` becomes `nests the six groups…`), add the two thunks to every `buildConfiguration` call, and add the tests below. Make the same two additions (`languages: {}` and the thunks) to the `buildConfiguration` calls in `contextKeys.test.ts`, `expansion.test.ts` and `icons.test.ts`; nothing else in those files changes.

```ts
it('reads language sources only when a custom pattern names a language id', () => {
  let reads = 0;
  const base = { filesExclude: {}, searchExclude: {}, explorerCompactFolders: false, viewState: empty,
    contributedLanguages: () => { reads += 1; return [{ id: 'bicep', extensions: ['.bicep'] }]; },
    fileAssociations: () => { reads += 1; return { '*.txt': 'bicep' }; } };
  const groups = { general: {}, highlights: {}, filtering: {}, tree: {}, regex: {} };
  const none = buildConfiguration({ ...base, groups: { ...groups, languages: { customPatterns: [{ extensions: ['x'], lineComments: ['#'] }] } } });
  assert.deepEqual(none.languageAssociations, {});
  assert.equal(reads, 0);
  const some = buildConfiguration({ ...base, groups: { ...groups, languages: { customPatterns: [{ languageIds: ['bicep'], lineComments: ['//'] }] } } });
  assert.deepEqual(some.languageAssociations, { bicep: { extensions: ['.bicep', '.txt'], filenames: [], filenamePatterns: [] } });
  assert.deepEqual(some.languages.customPatterns, [{ languageIds: ['bicep'], lineComments: ['//'] }]);
  assert.deepEqual(buildConfiguration({ ...base, groups: { ...groups, languages: undefined } }).languages, {});
  assert.deepEqual(JSON.parse(JSON.stringify(some)), some);
});

it('knows when a push depends on installed extensions', () => {
  // usesLanguageIds(settings) is true for `some` above and false for `none`.
});
```

`protocol.test.ts` (the mirror against the real server): add `languages` and the thunks to the existing `buildConfiguration` call, and a test that proves the server reads what the client sends:

```ts
it('the server accepts the detection settings the client builds', async () => {
  // A second LspProcess on a temp dir with a.ts = "TODO = 1\n// TODO real\n", initialised with
  // buildConfiguration(... regex: { commentAware: true, wholeWordByTag: { BUG: true } },
  //   languages: { customPatterns: [{ languageIds: ['bicep'], lineComments: ['//'] }, { extensions: ['a'] }] } ...).
  // Wait for a status with scanning === false: its warnings are exactly
  // ['languages.customPatterns[1]: no lineComments or blockComments'] and `error` is null.
  // clippings/children down to a.ts lists one todo, 'TODO real'.
});
```

Write it out in full, following the `before` block and helpers already in the file.

- [ ] **Step 2: Run and see them fail**

Run: `pnpm -C extension typecheck`
Expected: errors for the missing module `config/languages` and for the `languages` group and thunks that `ConfigurationSources` does not have yet.

- [ ] **Step 3: Implement**

`NEW_KEYS` gains `'regex.commentAware'`, `'regex.wholeWord'`, `'regex.wholeWordByTag'`, `'languages.customPatterns'`; `CARRIED_KEYS` is untouched. In `buildConfiguration`, `languages` is `group<Languages>(src.groups.languages)` and `languageAssociations` is `languageAssociations(configuredLanguageIds(src.groups.languages), …)`, calling the two thunks only when the id list is not empty. Remove the Task 1 placeholders.

- [ ] **Step 4: Run and see them pass**

Run: `pnpm -C extension typecheck && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
Expected: all pass. `tsconfig` includes `src/**/*.ts`, so a `buildConfiguration` caller that was missed shows up here as a type error naming the file.

- [ ] **Step 5: Commit**

```bash
git add extension/package.json extension/src
git commit -m "feat(extension): detection settings, importer keys and language associations"
```

---

### Task 9: Integration smoke test and README

**Files:**
- Create: `extension/src/test/integration/detection.test.ts`
- Modify: `README.md`, `extension/README.md` (identical edits)

**Interfaces:**
- Consumes: the settings from Task 8; helpers `getApi`, `whenIdle`, `treeBecomes`, `setSetting`, `workspacePath` from `extension/src/test/integration/helpers.ts`; `DEFAULT_TREE` from `fixture.ts`.
- Produces: nothing later tasks use.

- [ ] **Step 1: Write the failing integration test**

```ts
describe('comment-aware detection', () => {
  // before: api = await getApi(); await whenIdle(api); await treeBecomes(api, DEFAULT_TREE);

  it('drops a tag that is not in a comment when commentAware is turned on', async () => {
    const path = workspacePath('src', 'flags.ts');
    try {
      writeFileSync(path, 'TODO = 1\n');
      await treeBecomes(api, [...DEFAULT_TREE, '    flags.ts', '      TODO = 1']);
      await setSetting('regex.commentAware', true, vscode.ConfigurationTarget.Workspace);
      await treeBecomes(api, DEFAULT_TREE);
    } finally {
      await setSetting('regex.commentAware', undefined, vscode.ConfigurationTarget.Workspace);
      rmSync(path, { force: true });
    }
    await treeBecomes(api, DEFAULT_TREE);
  });
});
```

The fixture workspace is a scratch copy, so writing `src/flags.ts` does not touch the repository. `flags.ts` sorts after `app.ts` under `src`, which is the last folder of `DEFAULT_TREE`.

- [ ] **Step 2: Run it**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:integration`
Expected: PASS if Tasks 1 to 8 are complete (this is a smoke test over finished behaviour). To see it fail first, run it once with the `setSetting(…, true, …)` line commented out: it times out waiting for `DEFAULT_TREE`. Restore the line.

- [ ] **Step 3: Document the settings in both READMEs**

In the `## Settings` table of `README.md`, after the `clippings.regex.regex` row, add:

```markdown
| `clippings.regex.commentAware` | `false` | count a tag only as the first token of a real comment for the file's language, or of a Markdown list item |
| `clippings.regex.wholeWord` | `false` | match tags as whole words, so `BUG` does not match inside `DEBUG` |
| `clippings.regex.wholeWordByTag` | `{}` | whole-word matching per tag, e.g. `{ "BUG": true }` |
| `clippings.languages.customPatterns` | `[]` | comment syntax for languages Clippings does not know |
```

Below the table, before "Every setting is described…", add a short subsection `### Comment-aware detection` with: one paragraph saying it applies only with the default regex, that files of unknown language are still matched by the regex, and that it implies whole-word matching unless `wholeWordByTag` says otherwise; and the JSON example from spec section 2.1; and one paragraph on `languageIds`: "A `languageIds` entry applies to files on disk through the file associations of the extensions installed where Clippings runs, and through `files.associations`. In a remote window (SSH, WSL, containers) a language extension installed only on the local side is not seen, so name the files with `extensions`, `filenames` or `filenameGlobs` there." In `## Features`, add one bullet: "Optional comment-aware detection, whole-word tags and custom comment syntax per language."

Apply the same edits to `extension/README.md`.

- [ ] **Step 4: Check the copies match**

Run: `cmp README.md extension/README.md`
Expected: no output, exit code 0.

- [ ] **Step 5: Run the whole extension suite**

Run: `pnpm -C extension test`
Expected: unit, script, integration and path-form tests all pass.

- [ ] **Step 6: Commit**

```bash
git add extension/src/test/integration/detection.test.ts README.md extension/README.md
git commit -m "docs: comment-aware detection, whole-word tags and custom comment patterns"
```

---

### Task 10: Benchmark

**Files:**
- Create: `docs/benchmarks/2026-12-detection.md`

**Interfaces:**
- Consumes: `clippings scan --json --comment-aware`, `--whole-word` (Task 7).
- Produces: the benchmark record the spec asks for in section 5.

This task has no unit test: its check is the measured ratio.

- [ ] **Step 1: Build and set up as `docs/benchmarks/2026-09-core.md` does**

Run: `cargo build --release`. Reuse that document's machine section, its `target/bench/tags.json` and `target/bench/wide.json` configuration files, its scan sets (default and wide) and its timing method. The benchmark repository is read-only: never write into it.

- [ ] **Step 2: Measure**

For each scan set, time a cold scan three ways with the same method and number of runs as the September document: no flag, `--whole-word`, `--comment-aware`. Record the median of each and the todo counts.

- [ ] **Step 3: Check the targets**

- `--comment-aware` median is at most 1.10 times the no-flag median on every scan set.
- No-flag medians are within noise of the September figures (the defaults run nothing new).
- Run: `cargo test --release -p clippings-core --test perf -- --ignored --nocapture`. Expected: both existing targets still pass (`view_rebuild_and_diff_with_10k_todos_under_15ms`, `decorations_for_a_50k_line_buffer_under_20ms`).

If the 1.10 target is missed, stop and report the numbers and a profile of where the time goes; do not commit a result that misses it and do not change the target.

- [ ] **Step 4: Write `docs/benchmarks/2026-12-detection.md`**

Sections: Machine, Commands (copy-pasteable), Results (one table: scan set, mode, median, ratio to regex mode, todo count), and Notes on what the comment-aware count drops and adds compared with regex mode on that repository.

- [ ] **Step 5: Commit**

```bash
git add docs/benchmarks/2026-12-detection.md
git commit -m "docs(benchmarks): comment-aware and whole-word scan times"
```

---

## Spec coverage

| Spec section | Task |
|---|---|
| 2.1 settings, 3.3 manifest and importer | 1, 8 |
| 2.2 whole-word | 1 (formula), 2 (alternation), 5 (`tag_at`) |
| 2.3 comment-aware rules, 3.5 comment path, 4.2 lexer limits | 4, 5 |
| 2.4 custom patterns, 3.6 resolution, 4.1 entry errors, 4.3 mixed files | 3, 6 |
| 3.2 protocol, version 2 | 1, 6 |
| 3.3 `languages.ts`, associations, re-send triggers | 8 |
| 3.4 server modules, status warnings, info log (4.1) | 1 (`comment_aware_ignored`), 3, 5, 6 |
| 3.4 CLI flags | 7 |
| 4.4 capture groups, prefix tags, notebook cells | 2, 5, 6 |
| 5 performance | 10 (and the "no work without a candidate" rules in 3, 4, 5) |
| 6 testing: unit, equivalence, golden, protocol, extension, docs | 1 to 9 |
