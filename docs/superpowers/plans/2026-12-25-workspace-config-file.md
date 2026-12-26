# Workspace Config File Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A project keeps its Clippings settings in one checked-in file at the workspace root (`.clippings.jsonc` and three other names), and both the editor and `clippings scan` / `clippings watch` read it.

**Architecture:** Two loaders that follow the same rules and are held together by shared fixtures in `tests/fixtures/config-files/`. In the editor the extension loads the file (pure parsing in `config/configFile.ts`, watching in `config/configFileWatcher.ts`) and folds its keys into the configuration object it already sends, above settings and below clicked view state; the server and the protocol do not change. The CLI gets a Rust loader (`clippings-core/src/config_file.rs`) and discovery in `load_config`.

**Tech Stack:** Rust 1.85+ (`serde_json` with `preserve_order`, `serde_path_to_error`, `thiserror`, `tracing`, `clap` 4, `tempfile` for tests); TypeScript on the VS Code API floor 1.91.0, esbuild, mocha (unit), `@vscode/test-cli` (integration), `node:test` (scripts); pnpm 10.27.0.

**Spec:** `docs/superpowers/specs/2026-12-25-workspace-config-file-design.md` ("the spec"). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` ("the design"). Read both sections named in a task before starting it.

## Global Constraints

- **No protocol change.** No new messages; this plan does not touch `PROTOCOL_VERSION` (`1` on `cedca59`, `2` on landing, because the detection plan bumps it); `crates/clippings-core/src/protocol.rs` and `extension/src/protocol.ts` are not edited. If a task seems to need a protocol change, stop: the plan is wrong, not the protocol. (Should one ever be needed, the two files mirror each other by hand and change together.)
- **The server does not change.** Nothing under `crates/clippings-core/src/server/` is edited.
- **No new dependencies.** No new crate and no new npm package; comment stripping is hand-written on both sides. `crates/clippings/Cargo.toml` gains `tracing.workspace = true`, which is already a workspace dependency; commit the resulting one-line `Cargo.lock` change. `extension/pnpm-lock.yaml` stays as it is.
- **File names, in preference order:** `.clippings.jsonc`, `.clippings.json`, `clippings.jsonc`, `clippings.json`. Only the root of a workspace folder or scan root is searched.
- **Keys the file may not set:** `server.path`, `server.logLevel`, `server.threads`, `trace.server`, `configFile`.
- **Size limit:** a file larger than 1 MiB (1,048,576 bytes) is invalid.
- **Debounce:** 200 ms.
- **Precedence in the editor, lowest to highest:** defaults, VS Code settings, the config file, clicked view state. In the CLI: defaults, the config file, `--hidden` and `--no-ignore`, and the flags other plans added ("Epic coordination").
- **Clippings never executes workspace code** and never writes to the config file, except `Open Config File` creating a new one on request.
- **Where a setting lives, once this plan has landed.** A new setting goes in `extension/package.json` `contributes.configuration`, in the Todo Tree importer's key lists (`extension/src/importer/keys.ts`), in the Rust key list (`SETTING_KEYS` in `crates/clippings-core/src/config_file.rs`, Task 1), and in the generated schema (run `pnpm -C extension schema` and commit `extension/schemas/config-file.schema.json`, Task 4). The last two are new with this plan. Two tests hold them in step, and each one's failure message says what to do: `setting_keys_match_the_manifest` (`cargo test`) and `the checked-in schema is up to date` (`pnpm -C extension test:scripts`). The one new setting here, `clippings.configFile`, is client-only, so the Rust `Settings` struct gets no field for it.
- **Other plans dated 2026-12-25 add settings and do not know about the two new places.** `2026-12-25-view-toggles.md` adds two settings and `2026-12-25-problems-panel.md` adds one; others may too. Both orders work, with one manual step in the second:
  - *This plan lands second:* Task 1 writes `SETTING_KEYS` from the manifest as it stands then, and Task 4 generates the schema from it. Nothing else to do.
  - *This plan lands first:* the later plan's gates fail on the two tests above as soon as it adds a setting to the manifest. Whoever executes that plan adds the new ids to `SETTING_KEYS` and re-runs `pnpm -C extension schema`, and stages both files with the manifest change. This is a deliberate exception to a rule such as view-toggles' "No change in `crates/`": `SETTING_KEYS` is a list of ids, not the settings model or the protocol, and nothing else under `crates/` changes. This plan may not edit the other plans, so when you finish Task 9, tell the person running the epic that this note applies to every plan not yet landed.
- **READMEs.** `README.md` and `extension/README.md` are the same document. Change both identically and run `cmp README.md extension/README.md` before committing.
- **Rust gates** before every commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `INSTA_UPDATE=no cargo test --all --locked`.
- **Extension gates** before every commit that touches `extension/`: `pnpm -C extension typecheck`, then `pnpm -C extension build && pnpm -C extension test:unit && pnpm -C extension test:scripts`. Unit tests run from the esbuild output, so always build first. Integration tests need the debug server: `pnpm -C extension dev` once, then `pnpm -C extension test:integration`. VS Code windows open during integration runs; do not click or type in them.
- **Counts in `manifest.test.ts` and `importer.test.ts`** are 65 settings, 37 commands and 4 `NEW_KEYS` today. This plan adds one to each. If another plan has landed first, add one to whatever the count is then.
- **Commits:** conventional subjects as given in each task (`feat(core): …`, `feat(extension): …`), followed by the attribution trailer lines your session specifies.
- **Style:** pure extension modules (no `vscode` import) are the only ones unit tests can load; anything that imports `vscode` is covered by integration tests. Node scripts are `.mjs`, use only Node built-ins, export their logic and run `main()` only when executed directly.

## Epic coordination (2026-12-25 batch)

This plan is one of seven written in parallel. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. In that order this plan lands **last**, after view-toggles, detection, problems-panel, scan-progress, compound-files, todo-actions and server-threads (`2026-12-25-server-threads.md`, written after the seven). That is the "this plan lands second" case of the constraint above, for every other plan at once: no other plan has to know about `SETTING_KEYS` or the schema, and the hand-over note in Task 9, Step 3 has nobody left to go to (say so in the final report in its place). If the order changes and this plan lands earlier, the "lands first" case applies to every plan after it, and the person running the epic must add that step to each of them.

What the other seven plans add, and what this plan does with it:

- **Counts on landing:** 80 to 81 settings, 45 to 46 commands, `NEW_KEYS` 19 to 20. Add one to whatever the tests hold.
- **`SETTING_KEYS` (Task 1) has 80 entries on landing, 81 after Task 4.** Besides the 65 of `cedca59` the manifest then declares: `tree.buttons.cycleViewStyle`, `tree.buttons.toggleExpansion` (view-toggles); `regex.commentAware`, `regex.wholeWord`, `regex.wholeWordByTag`, `languages.customPatterns` (detection); `general.problems` (problems-panel); `general.showScanningProgress` (scan-progress); `languages.embeddedDocuments` (compound-files); `actions.insertFormat`, `actions.issueTitleFormat`, `actions.issueContextLines`, `actions.issueDestination`, `actions.issueTemplates` (todo-actions); `server.threads` (server-threads). Take the list from the manifest, not from this sentence; `setting_keys_match_the_manifest` is the check. Of the new keys only `server.threads` joins `DISALLOWED_KEYS`: it is `machine` scoped, because the right number depends on the machine and not on the project. The manifest comparison does not notice if it is missing there; the `disallowed-keys` fixture does, on both sides.
- **`GROUPS` has seven entries on landing**, not five: `languages` (detection) and `actions` (todo-actions) have joined. Task 6 already says "whose first segment is one of `GROUPS`", so `languages.customPatterns`, `languages.embeddedDocuments` and `actions.*` overrides work without a special case. Name the Task 6 test `ignores overrides outside the groups`, and add one override from each new group to `applies config file overrides over the groups`: `'languages.customPatterns': [{ extensions: ['x'], lineComments: ['#'] }]` and `'actions.issueDestination': 'clipboard'`, asserting `settings.languages.customPatterns` and `issueDestination(settings)`.
- **Overrides come before `languageAssociations` (Task 6).** The detection plan makes `buildConfiguration` compute the top-level `languageAssociations` from the `languageIds` named in the `languages` group. Apply the overrides first and compute `languageAssociations` from the overridden group, or a `languages.customPatterns` set in the file gets no associations and its `languageIds` do nothing for files on disk. `usesLanguageIds(sync.current)` then also sees the file's ids. Add the test `computes language associations from an overridden customPatterns`. `languageAssociations` itself is not a setting and cannot be set from the file: it is not in `SETTING_KEYS`, so the unknown-key warning covers it.
- **Client-only settings added by other plans** are all read from the built configuration, so the file reaches them: `buttons(sync.current)` (the two view-toggles buttons), `scanProgressMode(sync.current)`, `issueDestination(sync.current)` and `issueTemplates(sync.current)`. Task 8 checks this with `grep -rn "getConfiguration('clippings')" extension/src`: every hit must be `server.path`, `server.logLevel`, `trace.server`, `configFile`, `config/read.ts` (which builds the configuration and also reads `server.threads`), a setting write, or the Export Scan Diagnostics command reading those same per-machine keys. Anything else is a reader the file would not reach; move it to `sync.current`.
- **The light type check (Task 5)** reads types and enums from the manifest, so `general.problems`, `general.showScanningProgress` and `actions.issueDestination` get their enum check for free. `problemSeverity` sits inside `highlights.customHighlight` and is below the top level the light check covers; the server reports a bad value there through `clippings/status`, as it does from `settings.json`.
- **The CLI (Task 3).** The detection plan has given `load_config` two more parameters and `scan` and `watch` two more flags. The signature on landing is `load_config(config: Option<PathBuf>, no_config: bool, roots: &[PathBuf], hidden: bool, no_ignore: bool, comment_aware: bool, whole_word: bool) -> Result<CoreConfig>`. CLI precedence, lowest to highest: defaults, the config file, then `--hidden`, `--no-ignore`, `--comment-aware`, `--whole-word` and `--threads`. The two detection flags are ORed in: they can turn the behaviour on over a file that leaves it off, and there is no flag to turn off what the file turns on. Add the test `comment_aware_flag_applies_over_the_file`. `--threads` (server-threads) is not a parameter of `load_config`: `main` sets `cfg.threads = threads` right after each of the two calls, and those lines stay. The flag is the only way to set the cap in the CLI, because the file may not hold `server.threads`; it has no value in the file to override. Add the test `the_file_cannot_set_the_thread_cap_but_the_flag_can`: `.clippings.jsonc` = `{"server.threads": 1}` and `CLIPPINGS_LOG=debug`; without the flag stderr contains `server.threads cannot be set in a config file; ignored` and `Full scan on {n} of {n} threads`, with `n` from `available_parallelism()`; with `--threads 1` it contains `Full scan on 1 of {n} threads`. Through `Settings::core()` the CLI also reads `regex.commentAware`, `regex.wholeWord`, `regex.wholeWordByTag`, `languages.customPatterns` and `languages.embeddedDocuments` from the file, so CI and the editor agree on them. The one gap: `languageIds` in `customPatterns` reach files on disk only through the editor's `languageAssociations`, which the CLI does not have; there they apply to nothing. When the file's `customPatterns` name any `languageIds`, the CLI logs one warning: `config file: languages.customPatterns[i].languageIds has no effect in the CLI; use extensions, filenames or filenameGlobs`. `general.problems`, `general.showScanningProgress` and `actions.*` are accepted and unused, like the other editor-only keys.
- **Commands that write settings (Task 8).** No other plan of the batch adds one: the view-toggles commands write workspace storage, and the todo actions write files, not settings. The guard list in spec 3.6 is complete.
- **Schema (Task 4).** `customPatterns`, `embeddedDocuments` and `customHighlight` (with `problemSeverity`) carry nested schemas in the manifest; the generator copies each property's schema whole, so they need no handling of their own. Check the generated file once for those three by eye.

## Rulings beyond the spec

The spec leaves these open or they follow from the code. Task 9 records them in the spec.

1. **Shared warning text.** Both loaders produce exactly these strings (`K` is the key without the `clippings.` prefix, `W` the key as written):
   - `K is set as both "clippings.K" and "K"; using "clippings.K"`
   - `K cannot be set in a config file; ignored`
   - `unknown setting "W"; ignored`
2. **Key pass.** Keys are handled in file order: skip `$schema`; strip one leading `clippings.` to get `K`; disallowed `K` warns; `K` not declared warns as unknown; a prefixed key sets `K`; an unprefixed key sets `K` unless the file also holds `clippings.K`, in which case it warns and is skipped.
3. **Unterminated block comment** is left in the text by the stripper, so the JSON parser reports a syntax error at its true position. It is not treated as a comment that runs to the end of the file.
4. **A UTF-8 byte order mark** at the start of the file is skipped by both loaders.
5. **`null` is a wrong type** for every setting, on both sides.
6. **The schema staleness test** lives in `extension/scripts/config-schema.test.mjs` (run by `pnpm test:scripts`), not in `manifest.test.ts`: the generator is an ES module and the repo tests `.mjs` scripts with `node:test`. `manifest.test.ts` checks the manifest entries and that the schema file exists.
7. **Packaging.** `schemas/` must be let through `extension/.vscodeignore` and allowed by `extension/scripts/vsix.mjs`, or the schema never reaches a package.
8. **`addTag` and `removeTag` check for an override before prompting**, so the user is not asked for a tag that will be refused.
9. **`Open Config File` with a non-empty `clippings.configFile` that does not exist** shows a warning and does not offer to create `.clippings.jsonc`, because auto-detection is off and the new file would not be used.
10. **`--config` old-shape test.** A file passed with `--config` is the old flat shape only when it has at least one key other than `$schema` and none of its keys contains a dot. `{}` is the new format.
11. **CLI workspace keys.** After `Settings::core()`, `load_config` resets `root_folder`, `included_workspaces`, `excluded_workspaces` and `scan_mode` to their defaults, so those keys cannot change what the CLI scans.
12. **Syntax error positions in the editor** do not come from `JSON.parse`. V8 gives no position for its `Unexpected token …` messages, which cover the commonest typos (`{"a": 'x'}`, `[1,,2]`, `{"a": tru}`), and those messages quote the stripped text, not the file. So when `JSON.parse` throws, `configFile.ts` runs its own strict JSON scan over the stripped text (`firstJsonError`, Task 5), which returns the offset where the first token that cannot appear there starts and a short description. The message is `syntax error at line L, column C: <description>`, with both numbers counted from 1 and the column in UTF-16 code units. Stripping keeps offsets, so the position is true for the file as written. Only if the scan finds nothing although the engine threw (a bug in the scan) is the message `syntax error: <engine message>`, with no position. The Rust side always has a position, from `serde_json`; its column counts bytes, so the two can differ on a line with non-ASCII text before the error.
13. **Type-check coverage differs by design.** The editor's light check covers every declared key at the top level (JSON type and enum); the CLI's check is serde over `Settings`, which goes deeper but skips client-only keys. The shared fixtures use only cases both detect.

## Review Focus

Inputs the spec does not mention that a user will meet. Each has a test in the task named.

1. **A file saved with a byte order mark** (Windows editors) loads normally. Fixture `bom` (Task 1, Task 5).
2. **An editor that saves by writing a temporary file and renaming it over the config file** produces a delete and a create: one reload, the new contents applied, no "was removed" state left behind. Two tests in Task 7 pin this. The unit test `a delete then a create inside the delay is one run` in `debounce.test.ts` proves the one reload with an injected timer, which an integration test cannot do because the operating system decides when watcher events arrive. The integration test `a save by rename never drops the overrides` proves that no load during the rename was ever seen with the path or the overrides gone.
3. **A directory named like a config file**, or `clippings.configFile` / `--config` pointing at a directory, is not picked up by discovery and never crashes. Tests in Task 2 (`find`), Task 3 (CLI) and Task 5 (`locate`).
4. **`--config` with `{}` or only `$schema`** is the new format and prints no deprecation warning. Test in Task 3.
5. **Keys named like object internals** (`__proto__`, `constructor`, `toString`) are unknown-key warnings on both sides and change nothing else. Fixture `prototype-keys` (Task 1, Task 5).

---

## File Structure

| File | Responsibility |
|---|---|
| `tests/fixtures/config-files/*.jsonc`, `*.expected.json` (create) | Input and expected result pairs both loaders run |
| `crates/clippings-core/src/config_file.rs` (create) | Names, key lists, `strip_jsonc`, `parse`, `settings_from`, `find`, `load` |
| `crates/clippings-core/src/lib.rs` (modify) | `pub mod config_file;` |
| `crates/clippings/src/main.rs` (modify) | Discovery, `--no-config`, old-shape fallback, log lines |
| `crates/clippings/Cargo.toml`, `Cargo.lock` (modify) | `tracing` for the CLI's log lines |
| `crates/clippings/tests/cli.rs` (modify) | CLI behaviour tests |
| `extension/package.json` (modify) | Setting, command, restricted list, `jsonValidation`, `languages`, `schema` script |
| `extension/scripts/config-schema.mjs`, `config-schema.test.mjs` (create) | Schema generator and its staleness test |
| `extension/schemas/config-file.schema.json` (create, generated) | The schema |
| `extension/.vscodeignore`, `extension/scripts/vsix.mjs`, `vsix.test.mjs` (modify) | Let the schema into packages |
| `extension/src/importer/keys.ts` (modify) | `configFile` in `NEW_KEYS` |
| `extension/src/config/configFile.ts` (create) | Pure: names, strip, parse, syntax error position, light type check, `candidatePaths`, `locate`, `readConfigFile` and its async twin, log lines |
| `extension/src/config/debounce.ts` (create) | Pure: `Debouncer` with an injectable timer |
| `extension/src/config/configFileWatcher.ts` (create) | Current result, watchers, asynchronous reloads, logging, invalid-file warning, `onDidChange` |
| `extension/src/config/configuration.ts`, `read.ts`, `sync.ts`, `clientSettings.ts` (modify) | Overrides in the configuration object; push comparisons; scopes reader |
| `extension/src/config/targets.ts`, `writes.ts` (modify) | The refusal message and the write guard |
| `extension/src/commands/server.ts`, `settings.ts`, `filters.ts` (modify) | `openConfigFile`; check before prompting; scopes from `sync.current` |
| `extension/src/importer/run.ts` (modify) | Forced writes and the override log line |
| `extension/src/extension.ts`, `testApi.ts` (modify) | Wiring and test hooks |
| `extension/src/test/unit/configFile.test.ts`, `debounce.test.ts` (create), `configuration.test.ts`, `writes.test.ts`, `manifest.test.ts`, `importer.test.ts` (modify) | Unit tests |
| `extension/src/test/integration/configFile.test.ts` (create) | Integration tests |
| `extension/src/test/integration/importer.test.ts`, `helpers.ts` (modify) | The existing writer test passes an override source; `writeWorkspaceSettings` moves to the helpers |
| `README.md`, `extension/README.md` (modify) | The same new section in both |

---

### Task 1: Shared fixtures and the Rust parser

Spec 2.2, 5.2, 9.

**Files:**
- Create: `tests/fixtures/config-files/` (17 pairs, listed below)
- Create: `crates/clippings-core/src/config_file.rs`
- Modify: `crates/clippings-core/src/lib.rs` (add `pub mod config_file;` in alphabetical position, after `config`)
- Test: unit tests in `crates/clippings-core/src/config_file.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const NAMES: [&str; 4];                 // the four names, in preference order
  pub const MAX_BYTES: u64 = 1024 * 1024;
  pub const SETTING_KEYS: &[&str];            // every declared setting id without "clippings.", e.g. "general.tags"; includes the five disallowed keys
  pub const DISALLOWED_KEYS: [&str; 5];       // "server.path", "server.logLevel", "server.threads", "trace.server", "configFile"
  pub fn strip_jsonc(text: &str) -> String;
  pub struct Parsed { pub overrides: serde_json::Map<String, serde_json::Value>, pub warnings: Vec<String> }
  pub fn parse(text: &str) -> Result<Parsed, ConfigFileError>;
  pub fn settings_from(overrides: &serde_json::Map<String, serde_json::Value>) -> Result<Settings, ConfigFileError>;
  #[derive(Debug, thiserror::Error)]
  pub enum ConfigFileError {
      #[error("cannot read: {0}")] Read(String),
      #[error("larger than 1 MiB")] TooLarge,
      #[error("syntax error at line {line}, column {column}: {message}")] Syntax { line: usize, column: usize, message: String },
      #[error("the top level must be an object")] NotObject,
      #[error("{key}: {message}")] Type { key: String, message: String },
  }
  impl ConfigFileError { pub fn kind(&self) -> &'static str }  // "read" | "too-large" | "syntax" | "not-object" | "type"
  ```
- Fixture format, consumed by Task 5 as well: for each case `NAME`, `NAME.jsonc` is the input and `NAME.expected.json` is either `{"overrides": {…}, "warnings": […]}` (override keys unprefixed) or `{"error": {"kind": "syntax" | "not-object" | "type", "key": "…"}}`, where `key` is present only for `type`.

- [ ] **Step 1: Write the fixtures**

| Case | Input | Expected |
|---|---|---|
| `comments` | a `//` line before `{`, a `/* */` before a key, a `//` after a value; sets `general.tags` to `["TODO"]` and `regex.regexCaseSensitive` to `false` | both overrides, no warnings |
| `trailing-commas` | `{"general.tags": ["TODO", "FIXME",], "tree.flat": true,}` | both overrides |
| `markers-in-strings` | `regex.regex` = `(//\|/\\*\|#)\\s*($TAGS)` and `filtering.excludeGlobs` = `["**/a,]/**", "http://x/*y*/"]` | values unchanged, character for character |
| `both-spellings` | `clippings.general.tags` = `["A"]`, `filtering.excludeGlobs` = `[]` | keys `general.tags`, `filtering.excludeGlobs` |
| `duplicate-key` | `general.tags` = `["A"]` then `clippings.general.tags` = `["B"]` | `general.tags` = `["B"]`; one warning, ruling 1 first form |
| `disallowed-keys` | `server.path`, `clippings.server.logLevel`, `server.threads` = `1`, `trace.server`, `configFile`, then `tree.flat` = `true` | only `tree.flat`; five warnings in file order, ruling 1 second form |
| `unknown-keys` | `general.tagz`, `clippings.nope`, `todo-tree.general.tags`, then `tree.sort` = `false` | only `tree.sort`; warnings `unknown setting "general.tagz"; ignored`, `unknown setting "clippings.nope"; ignored`, `unknown setting "todo-tree.general.tags"; ignored` |
| `schema-key` | `$schema` = `"./x.json"`, `tree.sort` = `false` | only `tree.sort`, no warnings |
| `wrong-type` | `{"general.tags": "TODO"}` | error `type`, key `general.tags` |
| `wrong-enum` | `{"tree.scanMode": "everything"}` | error `type`, key `tree.scanMode` |
| `null-value` | `{"filtering.excludeGlobs": null}` | error `type`, key `filtering.excludeGlobs` |
| `not-object` | `["general.tags"]` | error `not-object` |
| `empty-file` | zero bytes | error `syntax` |
| `empty-object` | `{}` | no overrides, no warnings |
| `bom` | the bytes `EF BB BF` then `{"tree.flat": true}` | `tree.flat` = `true` |
| `prototype-keys` | `__proto__` = `{"x": 1}`, `constructor` = `1`, `toString` = `2`, `tree.flat` = `true` | only `tree.flat`; three unknown-setting warnings in file order |
| `unterminated-comment` | `{"tree.flat": true} /* never closed` | error `syntax` |

- [ ] **Step 2: Write the failing tests** in a `#[cfg(test)] mod tests` at the foot of `config_file.rs`:

  - `strip_keeps_offsets`: for the text of `comments.jsonc`, `strip_jsonc(t).len() == t.len()`, every `\n` is at the same byte index, the result contains neither `//` nor `/*`, and it parses with `serde_json`. For `"{\n  \"a\": 1 /* é */ oops\n}"`, `parse` fails with `Syntax { line: 2, column: 19, .. }` (each byte of the comment becomes one space, so the byte column of `oops` is unchanged; if `serde_json` counts the column differently, assert that it equals the column it reports for the same text with the comment replaced by hand, not a different number).
  - `strip_leaves_strings_alone`: `strip_jsonc(r#"{"a": "x // y /* z */ ,]"}"#)` returns its input.
  - `strip_removes_trailing_commas_only`: `[1,2,]` becomes `[1,2 ]`; `[1,,2]` is returned unchanged (and so stays a syntax error).
  - `setting_keys_match_the_manifest`: read `concat!(env!("CARGO_MANIFEST_DIR"), "/../../extension/package.json")`, collect every key of every `contributes.configuration[*].properties`, strip `clippings.`, sort; assert equal to `SETTING_KEYS` sorted, with this failure message: `SETTING_KEYS in crates/clippings-core/src/config_file.rs does not match the settings declared in extension/package.json. A setting was added or removed: update SETTING_KEYS by hand, then run pnpm -C extension schema and commit the schema.` (Task 4 adds the assertion that every `DISALLOWED_KEYS` entry is in `SETTING_KEYS`, once `configFile` is declared.)
  - `shared_fixtures`: for every `*.jsonc` in `concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/config-files")` (assert there are at least 17), read it as a string, run `parse` then `settings_from(&parsed.overrides)`. When the expected file has `overrides`: both succeed, `Value::Object(parsed.overrides)` equals the expected `overrides`, and `parsed.warnings` equals the expected `warnings`. When it has `error`: the first failing call's `kind()` equals `error.kind`, and for `type` the error is `Type { key, .. }` with `key` equal to `error.key`. Name the case in every assertion message.
  - `nests_dotted_keys`: `settings_from` of `{"tree.buttons.reveal": false, "general.tags": ["A"], "filtering.scopes": []}` succeeds with `general.tags == ["A"]` (client-only keys are accepted and unused).

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p clippings-core config_file`
Expected: compile errors for the missing items.

- [ ] **Step 4: Implement `config_file.rs`** to the Interfaces block.

  - `strip_jsonc`: one pass over the bytes with three states (plain, in string with `\` escapes, in comment). A `//` comment runs to the line break; a terminated `/* */` comment is replaced byte for byte with spaces, keeping `\n` and `\r`; an unterminated one is left as it is (ruling 3). A `,` whose next non-space, non-comment byte is `}` or `]` becomes a space. A leading byte order mark is replaced with three spaces.
  - `parse`: strip, `serde_json::from_str::<Value>`; map a serde error to `Syntax` with its `line()` and `column()`; a non-object top level is `NotObject`; then the key pass of ruling 2 with the texts of ruling 1.
  - `settings_from`: build the nested object by splitting each key on every `.`, then `serde_path_to_error::deserialize::<_, Settings>`; an error becomes `Type { key: err.path().to_string(), message: err.inner().to_string() }`.
  - `SETTING_KEYS`: write the list out by hand in manifest order, one entry for every key the manifest declares at the time you do this task (65 on `main` at `cedca59`; more if another plan has landed). Give it a doc comment that repeats the rule: a setting added to `extension/package.json` is added here too, and `pnpm -C extension schema` is run again. `configFile` joins the list in Task 4, which is when the manifest gains it, so this task's manifest comparison passes without it.

- [ ] **Step 5: Run the tests and the Rust gates**

Run: `cargo test -p clippings-core config_file` — expected: all pass.
Run the three Rust gates from Global Constraints — expected: clean.

- [ ] **Step 6: Commit**

```bash
git add tests/fixtures/config-files crates/clippings-core/src/config_file.rs crates/clippings-core/src/lib.rs
git commit -m "feat(core): parse the workspace config file format"
```

---

### Task 2: Rust discovery and `load`

Spec 2.1, 2.2 (size limit), 5.2, 7.

**Files:**
- Modify: `crates/clippings-core/src/config_file.rs`

**Interfaces:**
- Consumes: `parse`, `settings_from`, `NAMES`, `MAX_BYTES`, `ConfigFileError` (Task 1).
- Produces:
  ```rust
  /// The first existing regular file among NAMES in the first of `dirs` that holds any.
  pub fn find(dirs: &[PathBuf]) -> Option<PathBuf>;
  pub struct Loaded { pub settings: Settings, pub warnings: Vec<String> }
  pub fn load(path: &Path) -> Result<Loaded, ConfigFileError>;
  ```

- [ ] **Step 1: Write the failing tests** (they use `tempfile::tempdir()`, already a dev-dependency):

  - `find_prefers_names_in_order`: a directory holding all four names returns `.clippings.jsonc`; after removing it, `.clippings.json`; then `clippings.jsonc`; then `clippings.json`; then `None`.
  - `find_prefers_the_first_directory`: `a` holds `clippings.json`, `b` holds `.clippings.jsonc`; `find(&[a, b])` is `a/clippings.json`.
  - `find_skips_directories_with_a_config_name`: `a/.clippings.jsonc` is a directory and `a/clippings.json` is a file; the result is `a/clippings.json`.
  - `find_does_not_search_subdirectories_or_parents`: a file at `a/sub/.clippings.jsonc` only; `find(&[a])` and `find(&[a/sub/deeper])` are `None`.
  - `find_follows_a_symlinked_file` (`#[cfg(unix)]`): `.clippings.jsonc` is a symlink to a file elsewhere; it is found and `load` reads the target.
  - `load_returns_settings_and_warnings`: a file with `{"clippings.general.tags": ["NOTE"], "nope": 1,}` loads with `settings.general.tags == ["NOTE"]`, every other field equal to `Settings::default()`, and `warnings == [r#"unknown setting "nope"; ignored"#]`.
  - `load_rejects_a_file_over_one_mebibyte`: `{"general.tags": ["…"]}` padded with spaces to 1,048,577 bytes is `Err(TooLarge)`; padded to exactly 1,048,576 bytes it loads.
  - `load_reports_unreadable_paths`: a missing path and a directory are both `Err(Read(_))`.
  - `load_names_the_key_of_a_type_error`: `{"highlights.customHighlight": {"TODO": {"opacity": "x"}}}` is `Err(Type { key, .. })` with `key` starting with `highlights.customHighlight`, and the error's `to_string()` starts with that key followed by `: `.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings-core config_file`
Expected: compile errors for `find`, `Loaded`, `load`.

- [ ] **Step 3: Implement `find` and `load`.** `find` tests each name with `Path::is_file` (which follows symlinks). `load` checks `std::fs::metadata(path)?.len() > MAX_BYTES` before reading, reads with `std::fs::read_to_string`, and maps every I/O error, including invalid UTF-8, to `Read(err.to_string())`.

- [ ] **Step 4: Run the tests and the Rust gates** — expected: all pass, clean.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings-core/src/config_file.rs
git commit -m "feat(core): find and load a workspace config file"
```

---

### Task 3: The CLI reads the file

Spec 4, 7 (CLI rows), decisions 10 to 13 and 17.

**Files:**
- Modify: `crates/clippings/src/main.rs`
- Modify: `crates/clippings/Cargo.toml` (add `tracing.workspace = true` under `[dependencies]`), `Cargo.lock`
- Test: `crates/clippings/tests/cli.rs`

**Interfaces:**
- Consumes: `clippings_core::config_file::{find, load, strip_jsonc, Loaded}` and `Settings::core()`.
- Produces: `fn load_config(config: Option<PathBuf>, no_config: bool, roots: &[PathBuf], hidden: bool, no_ignore: bool) -> Result<CoreConfig>`; `Scan` and `Watch` each gain `#[arg(long, conflicts_with = "config")] no_config: bool`.

- [ ] **Step 1: Write the failing tests** in `cli.rs`. First change `bin()` to set `CLIPPINGS_LOG=info` on the command, so a developer's environment cannot hide the log lines. Each test builds a `tempfile::tempdir()`; `a.ts` below means a file holding `// NOTE one\n// TODO two\n`.

  - `scan_auto_detects_a_config_file_in_the_root`: root holds `a.ts` and `.clippings.jsonc` = `{ "general.tags": ["NOTE"], } // shared`. `scan <root>` succeeds, stdout is `a.ts:1:1: NOTE one\n`, stderr contains `config file: ` followed by the path `<root>/.clippings.jsonc` as `Path::display` prints it.
  - `scan_without_a_config_file_logs_none`: stderr contains `config file: none`; stdout is `a.ts:2:1: TODO two\n`.
  - `scan_uses_the_first_root_with_a_config_file`: roots `one` (no file), `two` (`.clippings.jsonc` with tags `["NOTE"]`), `three` (tags `["TODO"]`), each with `a.ts`. `scan one two three --json` reports only `NOTE` todos, three of them.
  - `scan_falls_back_to_the_current_directory`: `.clippings.jsonc` (tags `["NOTE"]`) in the temp directory, `a.ts` in `src/`; run with `.current_dir(t.path())` and the argument `src`. stdout is `a.ts:1:1: NOTE one\n`.
  - `config_flag_beats_auto_detection`: the root's `.clippings.jsonc` has tags `["NOTE"]`; `--config other.jsonc` with `{"general.tags": ["TODO"]}` reports only `TODO two`.
  - `no_config_skips_auto_detection`: same root with `--no-config` reports `TODO two`, and stderr contains `config file: none`.
  - `no_config_conflicts_with_config`: both flags exit with code 2 and stderr contains `cannot be used with`.
  - `hidden_flag_applies_over_the_config_file`: the file sets `"filtering.includeHiddenFiles": false`; `.hidden/a.ts` holds `// FIXME hidden`; with `--hidden` stdout is `.hidden/a.ts:1:1: FIXME hidden\n`.
  - `invalid_config_file_fails_and_names_the_key`: `.clippings.jsonc` = `{"general.tags": "TODO"}`. Exit status is not success, stdout is empty, stderr contains both `.clippings.jsonc` and `general.tags`.
  - `config_file_syntax_error_reports_line_and_column`: `{\n  "general.tags": ["TODO"]\n  "tree.flat": true\n}` fails and stderr contains `line 3, column 3`.
  - `unknown_key_warns_and_succeeds`: `{"general.tagz": [], "general.tags": ["NOTE"]}` succeeds, stderr contains `unknown setting "general.tagz"; ignored`, stdout is `a.ts:1:1: NOTE one\n`.
  - `old_flat_config_shape_still_works_with_a_warning`: `--config c.json` with `{"tags": ["NOTE"]}` reports `NOTE one` and stderr contains `deprecated`. The existing `bad_regex_config_fails_cleanly` must still pass unchanged.
  - `empty_object_with_config_is_the_new_format`: `--config` with `{}`, and again with `{"$schema": "x"}`: success, stderr does not contain `deprecated`.
  - `auto_detected_file_is_never_the_old_shape`: `.clippings.json` = `{"tags": ["NOTE"]}`: stdout is `a.ts:2:1: TODO two\n`, stderr contains `unknown setting "tags"; ignored`.
  - `workspace_keys_do_not_change_what_the_cli_scans`: the file sets `general.rootFolder` to `/nonexistent`, `tree.scanMode` to `open files` and `filtering.excludedWorkspaces` to `["**"]`; stdout is still `a.ts:2:1: TODO two\n`.
  - `built_in_excludes_other_than_none_warn`: the file sets `"filtering.useBuiltInExcludes": "file excludes"`; success, stderr contains `files.exclude`.
  - `a_directory_named_like_a_config_file_is_not_used`: `<root>/.clippings.jsonc/` is a directory; success, stderr contains `config file: none`. And `--config <that directory>` fails with stderr naming the path.
  - `missing_config_flag_path_is_an_error`: `--config nope.json` fails and stderr contains `nope.json`.
  - `watch_picks_up_the_config_file`: spawn `watch <root>` with stdout piped and the root's `.clippings.jsonc` set to tags `["NOTE"]`; the first stdout line parses to `{"event":"ready","files":1,"todos":1}`; then kill the child and wait for it.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings --test cli`
Expected: the new tests fail (`--no-config` is an unknown argument; the auto-detection tests report `TODO two`).

- [ ] **Step 3: Implement.**

  - `load_config` picks the file: `--config` if given; otherwise, unless `no_config`, `find` over the roots in argument order followed by `std::env::current_dir()`. Discovery uses the roots as typed, before `canonical`; change both call sites in `main` to pass `&roots` and the new flag.
  - Log with `tracing`: `info!("config file: {}", path.display())` or `info!("config file: none")`; each loader warning as `warn!("config file {}: {}", path.display(), warning)`.
  - A `--config` file of the old shape (ruling 10) is read as before into `CoreConfig`, from the stripped text, after `warn!("{}: this flat --config shape is deprecated; use setting ids such as \"regex.regex\" as keys", path.display())`. Decide the shape by parsing the stripped text to a `Value` first; a syntax error at that point is reported through `load`, so both shapes give the same message.
  - Any `ConfigFileError` becomes an `anyhow` error with the context `config file <path>`, so the process exits non-zero with the path and the problem on stderr.
  - For the new format take `loaded.settings.core()`, apply ruling 11, and if `use_built_in_excludes` is not `None` warn: `filtering.useBuiltInExcludes is set, but VS Code's files.exclude and search.exclude are not available to the CLI; results may differ from the editor`.
  - Then apply `--hidden` and `--no-ignore` exactly as today.
  - Update the `--config` help text on both subcommands to: `Config file to use instead of auto-detecting .clippings.jsonc and its other names in the roots.` and give `--no-config` the help `Do not look for a config file.`

- [ ] **Step 4: Run the tests and the Rust gates**

Run: `cargo test -p clippings --test cli` — expected: all pass.
Run the three Rust gates — expected: clean. `Cargo.lock` now lists `tracing` under the `clippings` package.

- [ ] **Step 5: Commit**

```bash
git add crates/clippings/src/main.rs crates/clippings/Cargo.toml Cargo.lock crates/clippings/tests/cli.rs
git commit -m "feat(cli): scan and watch read the workspace config file"
```

---

### Task 4: Manifest, schema and packaging

Spec 3.1, 3.5 (declaration only), 3.7, 6.

**Files:**
- Modify: `extension/package.json`
- Create: `extension/scripts/config-schema.mjs`, `extension/scripts/config-schema.test.mjs`, `extension/schemas/config-file.schema.json`
- Modify: `extension/.vscodeignore`, `extension/scripts/vsix.mjs`, `extension/scripts/vsix.test.mjs`
- Modify: `extension/src/importer/keys.ts`
- Modify: `crates/clippings-core/src/config_file.rs` (`SETTING_KEYS` gains `"configFile"`)
- Test: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/unit/importer.test.ts`, `extension/scripts/config-schema.test.mjs`, `extension/scripts/vsix.test.mjs`

**Interfaces:**
- Produces:
  - Setting `clippings.configFile`: `type` `string`, `default` `""`, `scope` `window`, in the General group, with the description `Path to a Clippings config file. Leave empty to look for .clippings.jsonc, .clippings.json, clippings.jsonc or clippings.json in the root of each workspace folder. A leading ~ and ${workspaceFolder} are expanded.`
  - Command `clippings.openConfigFile`, title `Open Config File`, category `Clippings`, no menu entries, no keybinding. Task 8 registers it.
  - `export function configSchema(manifest): object` and `export function render(manifest): string` in `config-schema.mjs`; `render` is `JSON.stringify(configSchema(manifest), null, 2) + '\n'`.
  - `NEW_KEYS` in `importer/keys.ts` gains `'configFile'`.

- [ ] **Step 1: Write the failing tests**

  - `manifest.test.ts`: change the restricted list assertion to `['clippings.server.path', 'clippings.configFile']`; the settings count to 66 (and the test title); the command count to 38 (and the title). Add `it('declares the config file setting, command and editing support')`: `settings['clippings.configFile']` has `default` `''` and `scope` `'window'` and sits in the group titled `General`; the command list holds `{ command: 'clippings.openConfigFile', title: 'Open Config File', category: 'Clippings' }`; no menu and no keybinding mentions `clippings.openConfigFile`; `contributes.jsonValidation` deep-equals four entries, one per name in preference order, each `{ fileMatch: <name>, url: './schemas/config-file.schema.json' }`; `contributes.languages` deep-equals `[{ id: 'jsonc', filenames: ['.clippings.json', 'clippings.json'] }]`; the schema file exists at `resolve(__dirname, '../../../schemas/config-file.schema.json')`. Extend the `Manifest` interface for the two new contribution points.
  - `importer.test.ts`: `NEW_KEYS.length` becomes 5. The existing comparison of `CLIPPINGS_KEYS` with the declared settings then covers `configFile`.
  - `config-schema.test.mjs` (`node:test`, reading `../package.json`): `the checked-in schema is up to date` — `readFileSync('schemas/config-file.schema.json', 'utf8') === render(manifest)`, with the failure message `extension/schemas/config-file.schema.json is stale: a setting was added or changed in package.json. Run pnpm -C extension schema and commit the result. A new setting also goes in SETTING_KEYS in crates/clippings-core/src/config_file.rs.` `lists every allowed setting under both spellings` — for `general.tags` and `tree.buttons.reveal`, `properties` has both `clippings.<key>` and `<key>`, deep-equal to each other. `leaves out the keys a file may not set` — no property named `server.path`, `clippings.server.path`, `server.logLevel`, `server.threads`, `trace.server`, `configFile` or their prefixed forms. `allows $schema and nothing unknown` — `properties.$schema.type === 'string'`, `additionalProperties === false`, `type === 'object'`. `drops manifest-only fields` — no property has `scope` or `order`. `allows comments and trailing commas` — `allowComments === true` and `allowTrailingCommas === true` at the top level of the schema.
  - `vsix.test.mjs`: add `{ name: 'extension/schemas/config-file.schema.json', data: Buffer.from('{}') }` to the `files` list in the `vsix()` helper, and one test that omitting it reports `missing extension/schemas/config-file.schema.json`.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build && pnpm -C extension test:unit; pnpm -C extension test:scripts`
Expected: the manifest, importer, schema and vsix tests fail.

- [ ] **Step 3: Implement.**

  - `package.json`: the setting (after `clippings.general.showActivityBarBadge`), the command (after `clippings.showLog`), `capabilities.untrustedWorkspaces.restrictedConfigurations`, and the description there extended to `The server binary path and config file path settings are ignored in untrusted workspaces.`; `contributes.jsonValidation` and `contributes.languages` as the test states; a script `"schema": "node scripts/config-schema.mjs"`.
  - `config-schema.mjs`: draft-07 schema with `$schema`, `title` `Clippings config file`, `type`, `allowComments: true`, `allowTrailingCommas: true`, `additionalProperties: false`, and `properties` built from every `contributes.configuration[*].properties` entry except the five disallowed keys, each copied without `scope` and `order` under both spellings. `main()` writes `schemas/config-file.schema.json`; it runs only when the file is executed directly, as `scripts/version.mjs` does. The two `allow…` keywords are not part of JSON Schema: they are read by VS Code's JSON language service. Without `allowTrailingCommas` it reports a "Trailing comma" warning in every `jsonc` document, and the format of spec 2.2 allows trailing commas, so a file written the documented way would fill the Problems panel.
  - Run `pnpm -C extension schema` and commit the output.
  - `.vscodeignore`: add `!schemas/**`. `vsix.mjs`: add `/^schemas\/[^/]+\.json$/` to `ALLOWED` and `'schemas/config-file.schema.json'` to `REQUIRED`.
  - `importer/keys.ts`: `'configFile'` in `NEW_KEYS`, and the comment above it still reads true.
  - `config_file.rs`: add `"configFile"` to `SETTING_KEYS` so `setting_keys_match_the_manifest` passes again, and add to that test the assertion that every `DISALLOWED_KEYS` entry is in `SETTING_KEYS`.

- [ ] **Step 4: Run the tests and gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit && pnpm -C extension test:scripts` — expected: all pass.
Run: `cargo test -p clippings-core config_file` — expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add extension/package.json extension/scripts/config-schema.mjs extension/scripts/config-schema.test.mjs extension/schemas extension/.vscodeignore extension/scripts/vsix.mjs extension/scripts/vsix.test.mjs extension/src/importer/keys.ts extension/src/test/unit/manifest.test.ts extension/src/test/unit/importer.test.ts crates/clippings-core/src/config_file.rs
git commit -m "feat(extension): declare the config file setting, command and schema"
```

---

### Task 5: The extension's pure loader

Spec 2, 3.1, 3.2, 3.4, 5.3, 7.

**Files:**
- Create: `extension/src/config/configFile.ts` (no `vscode` import)
- Test: `extension/src/test/unit/configFile.test.ts`

**Interfaces:**
- Consumes: `expandServerPath(value, home, workspaceFolder)` from `extension/src/server/candidates.ts`; the fixtures of Task 1.
- Produces:
  ```ts
  export const CONFIG_FILE_NAMES = ['.clippings.jsonc', '.clippings.json', 'clippings.jsonc', 'clippings.json'] as const;
  export const MAX_CONFIG_FILE_BYTES = 1024 * 1024;
  export const DISALLOWED_KEYS: readonly string[];
  export interface SettingSpec { type?: string | string[]; enum?: unknown[] }
  /** Keyed by setting id without the `clippings.` prefix. */
  export type SettingSpecs = Readonly<Record<string, SettingSpec>>;
  export function settingSpecs(manifest: { contributes: { configuration: { properties: Record<string, SettingSpec> }[] } }): SettingSpecs;
  export function stripJsonc(text: string): string;
  export interface ConfigFileProblem { kind: 'read' | 'too-large' | 'syntax' | 'not-object' | 'type'; message: string; key?: string }
  export type Parsed = { overrides: Record<string, unknown>; warnings: string[] } | { error: ConfigFileProblem };
  export function parseConfigFile(text: string, specs: SettingSpecs): Parsed;
  export interface Located { path: string | undefined; ignored: string[]; missing?: string }
  /** The start of the first token strict JSON does not allow at that place, or undefined when `text` is valid JSON. */
  export function firstJsonError(text: string): { offset: number; message: string } | undefined;
  /** Every path `locate` may probe, in probing order: the four names in each folder, or the forms of a non-empty `setting`. */
  export function candidatePaths(folders: readonly string[], setting: string, home: string): string[];
  export function locate(folders: readonly string[], setting: string, env: { home: string; isFile(path: string): boolean }): Located;
  export type ConfigFileResult =
    | { path: string; overrides: Record<string, unknown>; warnings: string[] }
    | { path: string; error: string }
    | { path: undefined };
  export function readConfigFile(path: string, specs: SettingSpecs): ConfigFileResult;   // node:fs, synchronous; activation only
  export function readConfigFileAsync(path: string, specs: SettingSpecs): Promise<ConfigFileResult>;   // node:fs/promises; every reload
  export interface LogLine { level: 'info' | 'warn'; text: string }
  export function loadLines(input: { located: Located; result: ConfigFileResult; previousPath: string | undefined; setting: string; folderCount: number }): LogLine[];
  ```
  `message` for each problem kind matches the Rust `Display` text of Task 1 (`larger than 1 MiB`, `the top level must be an object`, `<key>: <what was expected>`, `syntax error at line L, column C: <what the scan found>` per ruling 12). `ConfigFileResult.error` is that message.

  `locate` probes only paths that `candidatePaths` returns for the same arguments, and it does no I/O of its own beyond calling `env.isFile`. That is what lets Task 7 reload without blocking: it stats the candidate paths asynchronously, then calls `locate` with an `isFile` that answers from the results.

- [ ] **Step 1: Write the failing tests** in `configFile.test.ts`. Load specs once with `settingSpecs(JSON.parse(readFileSync(resolve(__dirname, '../../../package.json'), 'utf8')))`.

  - `describe('config file parsing')`:
    - `runs the shared fixtures`: for every `*.jsonc` in `resolve(__dirname, '../../../../tests/fixtures/config-files')` (assert at least 17), read it as UTF-8 and call `parseConfigFile`. With expected `overrides`: `deepEqual` on `overrides` and on `warnings`. With expected `error`: `result.error.kind === error.kind` and, for `type`, `result.error.key === error.key`. Put the case name in each message.
    - `keeps offsets when stripping`: same length, same line break positions, and strings untouched, using the same three inputs as the Rust tests `strip_keeps_offsets`, `strip_leaves_strings_alone` and `strip_removes_trailing_commas_only`.
    - `reports the line and column of a syntax error`: for `'{\n  "general.tags": ["TODO"]\n  "tree.flat": true\n}'` the problem message matches `/^syntax error at line 3, column 3: /`. For `''` the kind is `syntax` and the message starts `syntax error at line 1, column 1: `.
    - `reports a position for the errors the engine gives none for` (ruling 12): `{"a": 'x'}` gives `/^syntax error at line 1, column 7: /`; `[1,,2]` gives `/^syntax error at line 1, column 4: /`; `'{\n  "tree.flat": tru\n}'` gives `/^syntax error at line 2, column 16: /`; `'{\n  /* é */ "general.tags": ["A" "B"],\n}'` gives `/^syntax error at line 2, column 32: /` (the second string starts at column 32; the comment became spaces and did not move it). No message contains `is not valid JSON`.
    - `firstJsonError accepts what JSON.parse accepts`: it returns `undefined` for `{}`, `[]`, `"x"`, `-0.5e+3`, `null`, `{"a": [true, false, {"b": "\\u00e9\\n"}]}` and the stripped text of every shared fixture whose expected file has `overrides`. It returns an offset for `01`, `1.`, `"\\x"`, `"abc` (offset 0, the opening quote), `{"a":1}x` (offset 7) and `{"a"}` (offset 4).
    - `checks JSON types and enums from the manifest`: `{"tree.buttons.reveal": "yes"}`, `{"highlights.highlightDelay": 1.5}`, `{"general.tagGroups": []}`, `{"general.statusBar": "all"}` and `{"general.tags": {}}` each give a `type` problem with that key; `{"highlights.highlightDelay": 250, "general.tagGroups": {}, "general.statusBar": "total"}` gives three overrides.
    - `returns overrides that do not share the prototype chain's names`: the overrides of the `prototype-keys` fixture have exactly one own key and `Object.keys` of it is `['tree.flat']`.
  - `describe('config file location')`, with `isFile` backed by a `Set<string>` and paths built with `node:path` `join`:
    - `uses the name order within a folder and reports the rest`: folder `/w` with all four names gives `path` `/w/.clippings.jsonc` and `ignored` the other three in name order.
    - `uses the first folder that has a file`: `/a` has none, `/b` has `clippings.json`, `/c` has `.clippings.jsonc`: `path` is `/b/clippings.json`, `ignored` is `['/c/.clippings.jsonc']`.
    - `finds nothing without folders`: `locate([], '', env)` is `{ path: undefined, ignored: [] }`.
    - `ignores a directory with a config file name`: `isFile` false for `/w/.clippings.jsonc`, true for `/w/clippings.json`: `path` is `/w/clippings.json`.
    - `tries a relative setting against each folder in order`: setting `config/clip.jsonc`, present only in `/b`: `path` is `/b/config/clip.jsonc`, `ignored` is empty even when `/a/.clippings.jsonc` exists.
    - `expands ~ and ${workspaceFolder}`: `~/c.jsonc` with home `/home/u`; `${workspaceFolder}/c.jsonc` resolves against the first folder.
    - `accepts an absolute path outside the workspace, with no folders open`.
    - `turns auto-detection off when the setting names a missing file`: setting `nope.jsonc`, `/w/.clippings.jsonc` exists: `{ path: undefined, ignored: [], missing: 'nope.jsonc' }`.
    - `lists the paths it may probe`: `candidatePaths(['/a', '/b'], '', '/home/u')` is the four names joined to `/a`, then the four joined to `/b`; with setting `config/clip.jsonc` it is `['/a/config/clip.jsonc', '/b/config/clip.jsonc']`; with `~/c.jsonc` it is `['/home/u/c.jsonc']`; with an absolute path it is that path alone, also with no folders; with no folders and an empty or relative setting it is `[]`.
    - `probes nothing outside the candidate paths`: for each case in this `describe`, run `locate` with an `isFile` that records its arguments; every recorded path is in `candidatePaths` for the same arguments.
  - `describe('config file reading')`, with real files in `mkdtempSync(join(tmpdir(), 'clippings-cfg-'))`, removed in `after`:
    - `reads a valid file`: result has `path`, `overrides` and `warnings`.
    - `rejects a file over 1 MiB`: 1,048,577 bytes gives `error` `larger than 1 MiB`; exactly 1,048,576 bytes loads.
    - `reports a missing file and a directory as read errors`: `error` matches `/^cannot read: /`.
    - Run all three through a small table over `readConfigFile` and `readConfigFileAsync` (awaiting the second), so both are held to the same results.
  - `describe('config file log lines')`, each asserting the exact text from spec 3.4:
    - loaded: `[{ level: 'info', text: 'Config file: loaded /w/.clippings.jsonc (2 settings)' }]`; with one override the text ends `(1 setting)`.
    - none found with two folders: `Config file: none found (looked for .clippings.jsonc, .clippings.json, clippings.jsonc, clippings.json in 2 workspace folders); using settings only`.
    - missing setting: `warn`, `Config file: clippings.configFile is "nope.jsonc", which does not exist; using settings only`.
    - ignored candidate: `Config file: /c/.clippings.jsonc ignored; /b/clippings.json is in use`, one line per ignored path, after the loaded line.
    - each warning and an error: `warn`, `Config file: /w/.clippings.jsonc: unknown setting "x"; ignored`.
    - removed: with `previousPath` `/w/.clippings.jsonc` and nothing located, the single line is `Config file: /w/.clippings.jsonc was removed; using settings only`.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build && pnpm -C extension exec mocha --ui bdd "out/test/unit/configFile.test.js"`
Expected: the build fails on the missing module.

- [ ] **Step 3: Implement `configFile.ts`.**

  - `stripJsonc` is the algorithm of Task 1 Step 4 over UTF-16 code units; a leading `\uFEFF` becomes one space.
  - `firstJsonError`: a recursive-descent pass over strict JSON (RFC 8259) with one position counter: a value is an object, an array, a double-quoted string (escapes `\" \\ \/ \b \f \n \r \t \uXXXX` only, no raw character below U+0020), a number by the JSON grammar, or `true`, `false`, `null`; whitespace is space, tab, `\n`, `\r`; after the top-level value only whitespace may follow. It returns the offset where the offending token starts (for an unterminated string, its opening quote; at the end of the text, the text's length) and a message: `unexpected end of file`, `unterminated string`, or `unexpected ` followed by the offending character in double quotes. It builds no values and never throws. About 70 lines; no dependency.
  - `parseConfigFile`: strip, `JSON.parse`; if that throws, the problem is built from `firstJsonError(stripped)` as ruling 12 says, turning the offset into a line and a column by counting `\n` before it. Then the key pass of ruling 2 with the texts of ruling 1, then the light check per kept key: `string`, `boolean`, `integer` (`Number.isInteger`), `number`, `array` (`Array.isArray`), `object` (non-null, not an array); a `type` array passes when any member does; an `enum` must include the value; `null` always fails. The first failing key in file order is the problem.
  - Look keys up with `Object.hasOwn(specs, key)`, and build `overrides` and the result of `settingSpecs` with `Object.create(null)`-backed or `Map`-backed storage copied to a plain object at the end, so `constructor` and `__proto__` are never read from a prototype.
  - `candidatePaths` and `locate` follow spec 3.1 and 3.2; they reuse `expandServerPath` and `node:path` `isAbsolute` and `join`. Write `locate` on top of `candidatePaths`, so the two cannot disagree.
  - `readConfigFile` uses `statSync` and `readFileSync`; `readConfigFileAsync` uses `stat` and `readFile` from `node:fs/promises`. Both check the size before reading, both turn any thrown or rejected error into `cannot read: <message>`, and both hand the text to one private function that calls `parseConfigFile` and builds the result. `readConfigFileAsync` never rejects.

- [ ] **Step 4: Run the tests and gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit` — expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add extension/src/config/configFile.ts extension/src/test/unit/configFile.test.ts
git commit -m "feat(extension): locate and parse the workspace config file"
```

---

### Task 6: Overrides in the configuration object

Spec 2.3, 5.3 (`configuration.ts`, `read.ts`), 3.3 (what a reload compares).

**Files:**
- Modify: `extension/src/config/configuration.ts`, `extension/src/config/read.ts`, `extension/src/config/sync.ts`, `extension/src/config/clientSettings.ts`
- Modify: `extension/src/extension.ts` (pass an empty overrides object for now, so the build stays green)
- Test: `extension/src/test/unit/configuration.test.ts`

**Interfaces:**
- Produces:
  ```ts
  // configuration.ts
  export interface ConfigurationSources { /* existing fields */ overrides?: Readonly<Record<string, unknown>> }   // absent means none
  // read.ts
  export function readSources(viewState: PersistedViewState, overrides?: Readonly<Record<string, unknown>>): ConfigurationSources;   // default {}
  export function readConfiguration(viewState: PersistedViewState, overrides?: Readonly<Record<string, unknown>>): Settings;        // default {}
  // sync.ts
  export function schemesChanged(push: Push): boolean;          // general.schemes differs, compared as JSON
  export function expandedSettingChanged(push: Push): boolean;  // tree.expanded differs
  // clientSettings.ts
  export function scopesSetting(settings: Settings): unknown;   // settings.filtering.scopes, as sent
  ```
  `overrides` is optional on purpose. `buildConfiguration({...})` is also called in `extension/src/test/unit/contextKeys.test.ts`, `expansion.test.ts`, `icons.test.ts` and `protocol.test.ts`, and `readConfiguration(store.snapshot())` in `extension/src/test/integration/server.test.ts`. `tsconfig.json` type-checks every file under `src/`, so a required field or parameter would fail `pnpm -C extension typecheck` in five files this task does not touch. With the optional form those calls stay as they are and mean "no config file". Do not edit them.

- [ ] **Step 1: Write the failing tests** in `configuration.test.ts`. Leave the existing `buildConfiguration` calls as they are; they have no `overrides` and must keep passing.

  - `applies config file overrides over the groups`: groups `general: { tags: ['TODO'], statusBar: 'total' }`, `tree: { flat: false, buttons: { reveal: true, filter: true } }`, overrides `{ 'general.tags': ['FIXME'], 'tree.flat': true, 'tree.buttons.reveal': false, 'filtering.scopes': [{ name: 's' }], 'general.statusBarClickBehaviour': 'cycle' }`. Assert `general.tags` is `['FIXME']`, `general.statusBar` is still `'total'`, `tree.flat` is `true`, `buttons(settings)` has `reveal: false` and `filter: true`, `scopesSetting(settings)` is `[{ name: 's' }]`, and `statusBarClickBehaviour(settings)` is `'cycle'`.
  - `replaces object settings whole`: group `highlights: { customHighlight: { BUG: { icon: 'bug' } } }`, override `'highlights.customHighlight': { TODO: { icon: 'check' } }`; the result has only `TODO`.
  - `does not modify the objects VS Code returned`: build with deeply frozen groups (`Object.freeze` on the group and on `tree.buttons`) and the `tree.buttons.reveal` override; no throw, and the frozen input still has `reveal: true`.
  - `keeps view state above the file`: override `'tree.flat': true` with persisted view state `flat: false`; `effectiveView(settings.tree, settings.viewState).flat` is `false`.
  - `ignores overrides outside the five groups`: overrides `{ 'server.path': '/x', configFile: 'y' }` leave the result deep-equal to the result with no overrides.
  - `treats absent overrides as none`: the same sources built without an `overrides` field and with `overrides: {}` give deep-equal results.
  - `compares pushes`: `schemesChanged` is true for `['file']` to `['file', 'ssh']` and false for two equal arrays; `expandedSettingChanged` is true only when `tree.expanded` differs.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build && pnpm -C extension exec mocha --ui bdd "out/test/unit/configuration.test.js"`
Expected: the new tests fail (the overrides are not applied, and the build stops on the missing exports `schemesChanged`, `expandedSettingChanged` and `scopesSetting`). `pnpm -C extension typecheck` reports `overrides` as an unknown property of `ConfigurationSources` in `configuration.test.ts` only.

- [ ] **Step 3: Implement.** In `buildConfiguration`, after the five groups are copied, set each override whose first segment is one of `GROUPS` at its dotted path, copying each intermediate object before writing into it. A missing `overrides` is treated as `{}`. `readSources` and `readConfiguration` take `overrides = {}` as a default parameter and pass it through. In `extension.ts` call `readConfiguration(store.snapshot(), {})` until Task 7, so the place Task 7 changes is already marked.

- [ ] **Step 4: Run the tests and gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit` — expected: all pass.
Run: `git status --short` — expected: no test file other than `configuration.test.ts` is modified.

- [ ] **Step 5: Commit**

```bash
git add extension/src/config extension/src/extension.ts extension/src/test/unit/configuration.test.ts
git commit -m "feat(extension): fold config file overrides into the configuration object"
```

---

### Task 7: Watching and reloading in the editor

Spec 3.2, 3.3, 3.4, 5.3 (`configFileWatcher.ts`, `extension.ts`), 5.4, 6, 7 (editor rows), 8.

**Files:**
- Create: `extension/src/config/debounce.ts` (no `vscode` import)
- Create: `extension/src/config/configFileWatcher.ts`
- Modify: `extension/src/extension.ts`, `extension/src/testApi.ts`
- Test: `extension/src/test/unit/debounce.test.ts` (create), `extension/src/test/integration/configFile.test.ts` (create)

**Interfaces:**
- Consumes: `candidatePaths`, `locate`, `readConfigFile`, `readConfigFileAsync`, `loadLines`, `settingSpecs`, `CONFIG_FILE_NAMES` (Task 5); `readConfiguration(viewState, overrides)`, `schemesChanged`, `expandedSettingChanged` (Task 6); `Prompts`; `OnceNotice` from `status/presentation.ts`; `resetExpansion` and `replacesTree`.
- Produces:
  ```ts
  // debounce.ts (pure)
  export interface Timers { set(run: () => void, ms: number): unknown; clear(handle: unknown): void }
  export class Debouncer {
    constructor(delayMs: number, timers?: Timers);   // default: setTimeout and clearTimeout
    /** Runs `run` once, `delayMs` after the latest call; an earlier pending run is dropped. */
    schedule(run: () => void): void;
    cancel(): void;
  }
  // configFileWatcher.ts
  export class ConfigFileWatcher implements vscode.Disposable {
    constructor(deps: { log: vscode.LogOutputChannel; prompts: Prompts; specs: SettingSpecs });
    /** The file in use, even while its latest contents are invalid. */
    get path(): string | undefined;
    /** Overrides from the last good read; empty when no file is in use. */
    get overrides(): Readonly<Record<string, unknown>>;
    /** The non-empty `clippings.configFile` value that names no existing file, if any. */
    get missing(): string | undefined;
    /** Fires after a reload that changed nothing invalid: a good read, or the file going away. */
    readonly onDidChange: vscode.Event<void>;
    /** Fires after every load attempt that was applied, valid or not. A reload overtaken by a later one fires nothing. */
    readonly onDidLoad: vscode.Event<void>;
    /** Locates and reads again now, without the debounce and without blocking. Resolves when this reload has been applied or dropped; never rejects. */
    reload(): Promise<void>;
    dispose(): void;
  }
  ```
  and in `testApi.ts`, `TestHooks.configFile: { path(): string | undefined; overrides(): Readonly<Record<string, unknown>>; readonly onDidLoad: vscode.Event<void> }`.

- [ ] **Step 1: Write the failing tests.** First the unit tests in `debounce.test.ts`, with a fake `Timers` that keeps the pending callbacks in a list and has a `tick(ms)` that runs the due ones:

  - `runs once after the delay`: `schedule(a)` with 200 ms; nothing has run after `tick(199)`; `a` has run once after one more millisecond.
  - `a delete then a create inside the delay is one run` (Review Focus 2): `schedule(a)`, `tick(150)`, `schedule(b)`, `tick(199)`: nothing has run and the first timer was cleared; one more millisecond: `b` ran once and `a` never.
  - `runs again for a later burst`: two schedules more than 200 ms apart give two runs.
  - `cancel drops the pending run`, and a `schedule` after `cancel` still works.

  Then the integration tests in `configFile.test.ts`, following `settings.test.ts` for structure (`getApi`, `whenIdle`, `treeBecomes`, `waitFor`, `workspacePath`, `DEFAULT_TREE`). Use `const file = workspacePath('.clippings.jsonc')` and Node's `fs` to write it. `ONLY = (todo: string) => ['(Scan mode: workspace and open files)', 'workspace', '  src', '    app.ts', '      ' + todo]`. An `afterEach` removes the file if present, closes all editors and waits for `DEFAULT_TREE`.

  - `creating the file changes the tree`: write `{ "general.tags": ["FIXME"], } // shared`; `treeBecomes(api, ONLY('FIXME handle the error path'))`; `api.test.configFile.path()` equals `file`; `overrides()` deep-equals `{ 'general.tags': ['FIXME'] }`.
  - `editing the file rescans`: then write tags `["HACK"]`; the tree becomes `ONLY('HACK temporary shim until the router lands')`.
  - `deleting the file restores the settings`: remove it; the tree becomes `DEFAULT_TREE` and `path()` is `undefined`.
  - `an invalid edit keeps the previous tree and warns once`: with tags `["FIXME"]` loaded, write `{"general.tags": "FIXME"}` and wait on `onDidLoad` until `api.test.prompts.shown` holds a `warning` whose message matches `/^Clippings: \.clippings\.jsonc is invalid: general\.tags: .*\. Keeping the previous configuration\.$/` with actions `['Open Config File', 'Show Log']`; `overrides()` is still `{ 'general.tags': ['FIXME'] }` and `outline(api)` still equals `ONLY('FIXME …')`. Write the same invalid text again and wait for one more `onDidLoad`: the number of matching warnings is still one. Write a valid file with tags `["HACK"]`: the tree follows and no new message is shown.
  - `an invalid file at first sight applies nothing, and warns again when it comes back`: with no file, write `{` ; wait on `onDidLoad` until `path()` is `file`; `overrides()` is `{}`, the tree is `DEFAULT_TREE`, and `api.test.prompts.shown` holds exactly one `warning` whose message matches `/^Clippings: \.clippings\.jsonc is invalid: syntax error at line 1, column 2: /` (count from the length of `shown` at the start of the test). Delete the file and wait on `onDidLoad` until `path()` is `undefined`. Write `{` again and wait until `path()` is `file` once more: there are now two matching warnings, and `overrides()` is still `{}`.
  - `a save by rename never drops the overrides` (Review Focus 2): with tags `["FIXME"]` loaded, subscribe to `api.test.configFile.onDidLoad` with a listener that pushes `{ path: api.test.configFile.path(), tags: api.test.configFile.overrides()['general.tags'] }` to an array. Write tags `["HACK"]` to `workspacePath('.clippings.jsonc.tmp')` and `renameSync` it over `file`; the tree becomes `ONLY('HACK …')` and `path()` is still `file`. Dispose the listener, then assert that the array has at least one entry, that every entry has `path === file`, and that every entry's `tags` is `['FIXME']` or `['HACK']`, never `undefined`. Remove the `.tmp` file in `finally` in case the rename did not happen. The exact number of loads is not asserted here: it depends on how the operating system delivers the events, and the unit test above pins the debounce.
  - `the file overrides settings and view state overrides the file`: set the workspace setting `tree.flat` to `false` with `setSetting`, write `{"tree.flat": true}`; the tree becomes `FLAT_VIEW`. Run `clippings.showTreeView`; the tree becomes `DEFAULT_TREE` while the file still says `true`. Restore the view state the way `views.test.ts` does after its own view-style tests, and reset the setting in `finally`.
  - `clippings.configFile names a file and turns auto-detection off`: write tags `["HACK"]` to `workspacePath('conf', 'clip.jsonc')` and tags `["FIXME"]` to `file`; set `configFile` to `conf/clip.jsonc` (Global target); the tree becomes `ONLY('HACK …')`. Set it to `nope.jsonc`; the tree becomes `DEFAULT_TREE` although `file` exists. Reset the setting in `finally` and remove `conf`.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build`
Expected: the build fails on the missing module `../../config/debounce`, which the unit test imports.

Run: `pnpm -C extension typecheck`
Expected: an error that `configFile` does not exist on `TestHooks`, at each `api.test.configFile` in the integration test. esbuild only transpiles (see the header of `extension/build.mjs`), so the build never reports this; only the type checker does. There is nothing to run for the integration tests yet: once the build passes they would fail at run time with `Cannot read properties of undefined (reading 'path')`.

- [ ] **Step 3: Implement `Debouncer` and `ConfigFileWatcher`.**

  - `Debouncer`: keep one timer handle; `schedule` clears it and sets a new one; `cancel` clears it.
  - **Folders.** Everywhere below, "the folders" means the `fsPath` of each workspace folder whose `uri.scheme` is `'file'`, in workspace order. For any other scheme `fsPath` is a made-up local path, which must not be probed, read or watched. The count in the "none found" log line (`folderCount`) is the number of these folders, and `Open Config File` (Task 8) creates its file in the first of them.
  - **One private `apply(located, result)`** holds everything that happens after the file has been located and read: it sets `path`, `missing` and the overrides, writes every `loadLines` entry to the log, shows or clears the invalid-file warning, and fires the events, as the last item of this list says. The constructor and `reload` both end in it; they differ only in how they do the I/O.
  - **The constructor loads synchronously, and it is the only place that does.** The first configuration goes out in `initialize`, so it cannot wait. Read `clippings.configFile` with `getConfiguration('clippings').get<string>('configFile', '')` (VS Code already drops a workspace value in an untrusted workspace, because the setting is restricted), call `locate` with the folders, `os.homedir()` and an `isFile` built on `statSync(path, { throwIfNoEntry: false })?.isFile()` inside a `try` that answers `false`, then `readConfigFile`, then `apply` (it fires no event that anyone can be listening to yet).
  - **`reload()` is asynchronous**, so a slow or remote file system (SSH, WSL, an absolute `configFile` on a network home) never blocks the extension host from a watcher callback. Keep a counter: `const mine = ++this.generation`. Read the setting and the folders, take `candidatePaths(folders, setting, homedir())`, and stat them all with `Promise.all` over `stat` from `node:fs/promises`, each with a `.catch` that answers "not a file". Call `locate` with an `isFile` that answers from those results (at most four stats per folder, as spec 8 allows). If a file was located, `await readConfigFileAsync(path, specs)`. After each `await`, `if (mine !== this.generation) return;`, so a read that a later reload has overtaken is dropped: it changes nothing, logs nothing and fires nothing. Then `apply`. The whole body is in a `try` whose `catch` logs the error at `warn`; `reload` never rejects. `dispose` increments `generation` and cancels the debouncer, so nothing is applied after disposal.
  - Watchers: with the setting empty, one `createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(folder), '{.clippings.jsonc,.clippings.json,clippings.jsonc,clippings.json}'))` per folder. With the setting non-empty, one `new vscode.RelativePattern(vscode.Uri.file(dirname(p)), basename(p))` for each `p` in `candidatePaths`, so a file created later is seen. These patterns have no `**` and no path separator, so VS Code watches them non-recursively.
  - A create, change or delete event calls `debouncer.schedule(() => void this.reload())` on a `new Debouncer(200)`, which replaces any pending reload. A change to `clippings.configFile`, to the workspace folders, or a trust grant cancels the debouncer, rebuilds the watchers and calls `reload()` at once.
  - In `apply`: on a good read, replace the overrides, fire `onDidChange`. When no file is located: clear the overrides, fire `onDidChange`. On an invalid read: set `path` to the located file. If that is the file already in use, keep the overrides and do not fire `onDidChange`. If it is a different file (or none was in use), clear the overrides, and fire `onDidChange` when that emptied a non-empty set: overrides read from one file must not outlive a switch to another. Either way show `Clippings: <file name> is invalid: <problem>. Keeping the previous configuration.` with the actions `Open Config File` and `Show Log` through `prompts.message('warning', …)`, once per distinct problem: remember the last problem shown (an `OnceNotice`-style check) and forget it after a good read, when no file is located, and when the located path differs from the one in use before this load. So a file that is deleted and comes back with the same error, or a `clippings.configFile` that is changed away and back, warns again; saving the same broken text twice does not. Do not await the message: attach the action handling with `.then`, running `clippings.openConfigFile` (registered in Task 8; no test in this task chooses it) or `clippings.showLog`. Fire `onDidLoad` after every attempt.

- [ ] **Step 4: Wire it in `extension.ts`.** Build the watcher after `prompts` and before `ConfigurationSync`, with `settingSpecs(context.extension.packageJSON)`. `ConfigurationSync`'s reader becomes `readConfiguration(store.snapshot(), configFile.overrides)`. Add to `context.subscriptions`: the watcher, and `configFile.onDidChange(() => { const push = sync.push(); if (schemesChanged(push)) void server.restart(); if (expandedSettingChanged(push)) resetExpansion({ expansion, provider }, replacesTree(push)); })`. Add the `configFile` hooks to the returned test API.

- [ ] **Step 5: Run the tests and gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit` — expected: all pass.
Run: `pnpm -C extension dev && pnpm -C extension exec vscode-test --run out/test/integration/configFile.test.js` — expected: all pass. If an expected outline differs only in how the single remaining folder is drawn, correct `ONLY` to what `outline` prints for a FIXME-only scan and keep every other assertion.
Run: `pnpm -C extension test:integration` — expected: every suite passes, so the new file leaves no state behind.

- [ ] **Step 6: Commit**

```bash
git add extension/src/config/debounce.ts extension/src/config/configFileWatcher.ts extension/src/extension.ts extension/src/testApi.ts extension/src/test/unit/debounce.test.ts extension/src/test/integration/configFile.test.ts
git commit -m "feat(extension): load, watch and apply the workspace config file"
```

---

### Task 8: Open Config File and the write guard

Spec 3.5, 3.6, 5.3 (`writes.ts`, `filters.ts`, `commands/server.ts`).

**Files:**
- Modify: `extension/src/config/targets.ts`, `extension/src/config/writes.ts`
- Modify: `extension/src/commands/server.ts`, `extension/src/commands/settings.ts`, `extension/src/commands/filters.ts`
- Modify: `extension/src/importer/run.ts`, `extension/src/extension.ts`
- Modify: `extension/src/test/integration/importer.test.ts` (its own `new SettingWriter(api.test.prompts)` at line 81 gains the second argument; `writeWorkspaceSettings` moves out), `extension/src/test/integration/helpers.ts` (gains `writeWorkspaceSettings`)
- Test: `extension/src/test/unit/writes.test.ts`, `extension/src/test/integration/configFile.test.ts`

**Interfaces:**
- Consumes: `ConfigFileWatcher` (`path`, `overrides`, `missing`, `reload(): Promise<void>`), `scopesSetting` (Task 6).
- Produces:
  ```ts
  // targets.ts (pure)
  /** The refusal message when the file in use sets `key`, else undefined. */
  export function overrideNotice(key: string, overrides: Readonly<Record<string, unknown>>, filePath: string | undefined): string | undefined;
  // writes.ts
  export interface OverrideSource { readonly path: string | undefined; readonly overrides: Readonly<Record<string, unknown>> }
  export class SettingWriter {
    constructor(prompts: Prompts, source: OverrideSource);   // required: a writer with no source would skip the guard silently
    /** Shows the refusal and returns true when the file overrides `key`. */
    refused(key: string): boolean;
    /** The base name of the config file if it overrides `key`. */
    overriddenIn(key: string): string | undefined;
    write(key: string, value: unknown, target: Target, options?: { force?: boolean }): Promise<boolean>;
    /* folderTarget, valueTarget, get: unchanged */
  }
  // commands/server.ts
  export function registerServerCommands(connection: ServerConnection, log: vscode.LogOutputChannel, configFile: ConfigFileWatcher, prompts: Prompts): vscode.Disposable[];
  // test/integration/helpers.ts
  /** Replaces the workspace settings file (undefined removes it) and waits for a configuration change that affects `section`. */
  export function writeWorkspaceSettings(settings: Record<string, unknown> | undefined, section: string): Promise<void>;
  ```
  `SettingWriter` has two callers: `extension.ts`, and the `todo-tree import: write failures` suite in `extension/src/test/integration/importer.test.ts`, which builds its own writer. Both change in this task.

- [ ] **Step 1: Write the failing tests**

  - `importer.test.ts` (integration): change line 81 to `new SettingWriter(api.test.prompts, { path: undefined, overrides: {} })`; the test's assertions stay as they are. Move `writeWorkspaceSettings` from this file to `helpers.ts` unchanged (it needs `mkdirSync`, `rmSync`, `writeFileSync`, `nextEvent` and `workspacePath` there), export it, and import it back here. No behaviour of this suite changes.
  - `writes.test.ts`, `describe('config file write guard')`:
    - `refuses a key the file sets`: `overrideNotice('general.tags', { 'general.tags': [] }, '/w/.clippings.jsonc')` is exactly `Clippings: clippings.general.tags is set in .clippings.jsonc, which overrides your settings. Edit the file to change it.`
    - `allows other keys and the no-file case`: `undefined` for `tree.flat` with the same overrides, and for any key with `{}` and `undefined`.
    - `does not treat inherited names as overrides`: `overrideNotice('constructor', {}, '/w/c.json')` is `undefined`.
  - `configFile.test.ts`, `describe('config file commands')`, each with the file removed afterwards:
    - `addTag is refused for an overridden key`: load `{"general.tags": ["TODO"]}`, run `clippings.addTag` with nothing scripted. The last shown entry is the `warning` above with actions `['Open Config File']`; no `input` entry was added; `inspect('general.tags')?.globalValue` is `undefined`. `removeTag` likewise shows the warning and no `pick`.
    - `the refusal's action opens the file`: script `'Open Config File'`, run `clippings.toggleItemCounts` with `{"tree.showCountsInTree": false}` loaded; wait until `vscode.window.activeTextEditor?.document.uri.fsPath === file`; `inspect('tree.showCountsInTree')?.workspaceValue` is `undefined`.
    - `a scan mode command is refused when the file sets tree.scanMode`: load `{"tree.scanMode": "workspace"}`, run `clippings.scanOpenFilesOnly`; `inspect('tree.scanMode')?.workspaceValue` is `undefined` and the tree is still `DEFAULT_TREE`.
    - `keys the file does not set are still written`: with `{"general.tags": ["TODO"]}` loaded, `clippings.toggleItemCounts` sets the workspace value `true`; reset it in `finally`.
    - `openConfigFile opens the file in use`: with the file loaded, run `clippings.openConfigFile`; the active editor is `file`.
    - `openConfigFile creates nothing when the offer is dismissed`: with no file in use (assert `api.test.configFile.path()` is `undefined` first), script `undefined` and run the command. The last shown entry is the `info` message `No Clippings config file is in use. Create .clippings.jsonc in workspace?` with actions `['Create']` (the fixture folder is named `workspace`); `existsSync(file)` is `false`, `path()` is still `undefined`, and `api.test.prompts.pending()` is empty, which proves the prompt was shown and consumed the scripted answer.
    - `openConfigFile offers to create one`: a separate test, again starting with no file in use. Script `'Create'` and run the command. The same `info` message is shown; when the command resolves the file exists, parses with `parseConfigFile` to no overrides and no warnings, the active editor is `file`, and `api.test.configFile.path()` is `file` (the command awaits the reload, so no waiting is needed). Do not run the command a second time in this test: with a file in use it opens the file and shows no prompt, so a second scripted answer would be left pending and the root `afterEach` in `index.ts` would fail the test.
    - `openConfigFile does not offer to create when clippings.configFile names a missing file`: set `configFile` to `nope.jsonc`, run the command; the last shown entry is a `warning` `Clippings: clippings.configFile is "nope.jsonc", which does not exist.` with no actions, and `file` does not exist. Reset the setting in `finally`.
    - `scopes set in the file are offered`: load `{"filtering.scopes": [{"name": "docs", "includeGlobs": ["**/docs/**"], "excludeGlobs": []}]}`, script `'docs'`, run `clippings.switchScope`; the pick's items are `['docs']` and `api.test.viewState().includeGlobs` is `['**/docs/**']`. Run `clippings.resetAllFilters` in `finally`.
    - `the importer writes through the file`: with `{"general.tags": ["FIXME"]}` loaded and the tree at `ONLY('FIXME handle the error path')`, `await writeWorkspaceSettings({ 'todo-tree.general.tags': ['A'] }, 'todo-tree')`. The settings API cannot be used for this: Todo Tree is not installed in the test host, its keys are unregistered and `update` rejects, so the file is written directly, and the importer copies each value to the scope it found it in, which is the workspace. Run `clippings.importTodoTreeSettings`; `inspect('general.tags')?.workspaceValue` deep-equals `['A']` and `globalValue` is `undefined`; no shown entry since the start of the test matches `/is set in \.clippings\.jsonc/` (the guard was bypassed, not shown and ignored); after `whenIdle`, `outline(api)` still equals `ONLY('FIXME handle the error path')`, because the file's tags still win. In `finally`: `await writeWorkspaceSettings(undefined, 'clippings')`, remove the config file, `whenIdle`, and wait for `DEFAULT_TREE`.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build && pnpm -C extension test:unit`
Expected: the build fails on `overrideNotice`, which `writes.test.ts` imports and `targets.ts` does not export yet.
Run: `pnpm -C extension typecheck`
Expected: also an error at `importer.test.ts:81`, `Expected 1 arguments, but got 2`. It goes away in Step 3.

- [ ] **Step 3: Implement.**

  - `overrideNotice` uses `Object.hasOwn` and `node:path` `basename`.
  - `SettingWriter.write` returns `false` after `refused(key)` unless `options.force`. `refused` shows the warning with the single action `Open Config File`, without awaiting it; choosing the action runs `clippings.openConfigFile`.
  - `commands/settings.ts`: `addTag` and `removeTag` return early on `writer.refused('general.tags')` before prompting (ruling 8). The scan mode and toggle commands need no change: they go through `write`.
  - `commands/filters.ts`: read scopes with `scopesOf(scopesSetting(sync.current))`.
  - `importer/run.ts`: pass `{ force: true }` to `writer.write`, and before writing log one line when any planned key is overridden: `Import: <file name> overrides these imported settings: clippings.a, clippings.b`.
  - `commands/server.ts`: register `clippings.openConfigFile`. With a file in use, open it with `vscode.window.showTextDocument(vscode.Uri.file(path))`. Otherwise, if `configFile.missing` is set, show the warning of ruling 9. Otherwise, with a folder open, ask through `prompts.message('info', 'No Clippings config file is in use. Create .clippings.jsonc in <first folder name>?', 'Create')`; on `Create` write the two lines below with the `wx` flag into the first `file`-scheme folder (Task 7, "Folders"), `await configFile.reload()` and open the file. With no such folder, show `Clippings: open a folder to use a config file.`

    ```jsonc
    // Clippings settings for this project. Keys are setting ids, as in settings.json.
    {}
    ```
  - `extension.ts`: `new SettingWriter(prompts, configFile)`; pass `configFile` and `prompts` to `registerServerCommands`.

- [ ] **Step 4: Run the tests and gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit` — expected: all pass.
Run: `pnpm -C extension test:integration` — expected: every suite passes, including the root `afterEach` that fails a test leaving a scripted answer unconsumed.

- [ ] **Step 5: Commit**

```bash
git add extension/src/config/targets.ts extension/src/config/writes.ts extension/src/commands extension/src/importer/run.ts extension/src/extension.ts extension/src/test/unit/writes.test.ts extension/src/test/integration/configFile.test.ts extension/src/test/integration/importer.test.ts extension/src/test/integration/helpers.ts
git commit -m "feat(extension): Open Config File, and commands refuse to write overridden settings"
```

---

### Task 9: Documentation and the full run

Spec 9 (documentation), and the rulings above.

**Files:**
- Modify: `README.md`, `extension/README.md` (identical change)
- Modify: `docs/superpowers/specs/2026-12-25-workspace-config-file-design.md`

**Interfaces:**
- Consumes: the behaviour of Tasks 1 to 8. Produces nothing later tasks use.

- [ ] **Step 1: Add the README section to both files.** Insert `## Config file` between `## Settings` and `## Platforms`, and add one row to the Settings table after `clippings.general.statusBar`: `` | `clippings.configFile` | empty | a config file to use instead of the auto-detected one | ``. The section states, in this order and in plain sentences:
  - what the file is for, and the four names in preference order, searched only in the root of each workspace folder;
  - the example from spec 2.2, and that keys are setting ids with the `clippings.` prefix optional, comments and trailing commas allowed;
  - that a key replaces the whole value of that setting, with the `highlights.customHighlight` consequence from spec decision 3;
  - precedence: the file overrides your settings; what you click in the view overrides the file;
  - the five keys a file cannot set;
  - one file per window, first workspace folder wins; `clippings.configFile` and what a missing path does;
  - **Clippings: Open Config File**, and that commands which change a setting the file sets tell you to edit the file instead;
  - an invalid file keeps the previous configuration in the editor; **Clippings: Show Log** names the file in use and every ignored key;
  - a `### Command line` subsection: `clippings scan` and `clippings watch` look in each root in order, then the current directory; `--config <path>`, `--no-config`; an invalid file fails the run; the keys the CLI reads and the four that do not apply (spec 4); the `files.exclude` note; the old flat `--config` shape still works and is deprecated.

- [ ] **Step 2: Check the copies match**

Run: `cmp README.md extension/README.md`
Expected: no output, exit status 0.

- [ ] **Step 3: Record the rulings.** Append `## 11. Implementation rulings` to the spec with the thirteen rulings from this plan's "Rulings beyond the spec" section, one line each. Then pass on the note from Global Constraints: in your final report, say that any plan dated 2026-12-25 that has not landed yet and adds a setting must also add it to `SETTING_KEYS` and re-run `pnpm -C extension schema`. (In the roadmap's order every other plan has landed, so report that instead, with the count of keys `SETTING_KEYS` ended up with.)

- [ ] **Step 4: Run everything**

Run: `cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked`
Expected: clean, all tests pass.
Run: `pnpm -C extension test`
Expected: `dev`, `typecheck`, `build`, `test:unit`, `test:scripts`, `test:integration` and `test:pathforms` all pass.
Run: `git status --short`
Expected: only the two READMEs and the spec are modified; `extension/schemas/config-file.schema.json` is unchanged (a diff there means a later task changed the manifest without running `pnpm -C extension schema`).

- [ ] **Step 5: Commit**

```bash
git add README.md extension/README.md docs/superpowers/specs/2026-12-25-workspace-config-file-design.md
git commit -m "docs: the workspace config file and the CLI's config flags"
```
