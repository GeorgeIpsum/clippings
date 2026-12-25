# Scan Progress and Scan Diagnostics Export Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show how many files a full scan has read and which file it is on (status bar, notification, view message, chosen by `clippings.general.showScanningProgress`), and add **Clippings: Export Scan Diagnostics**, which opens a JSON snapshot of the scan state for bug reports.

**Architecture:** The walk's worker threads bump atomic counters in a shared `ScanProgress`. The scheduler reads them on a 100 ms timer that exists only during a full scan and sends `clippings/scanProgress`. The scheduler also keeps a record of the current and last scan and a bounded error log, and answers `clippings/scanDiagnostics` from that state. The extension formats two short strings for three surfaces, and the export command adds host facts to the server's answer and opens it as a `clippings-export` virtual document, with or without a running server.

**Tech Stack:** Rust 1.85 (`std::sync::atomic`, `chrono`, `serde`, `lsp-server`, `ignore`), TypeScript, `vscode-languageclient`, VS Code API `window.withProgress`, mocha, `@vscode/test-cli`. No new dependency on either side.

**Spec:** `docs/superpowers/specs/2026-12-25-scan-progress-design.md` (the "spec" below). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` (the "main spec"), whose non-goal "no new features beyond todo-tree" is lifted for this work.

## Global Constraints

- **Protocol mirror.** `crates/clippings-core/src/protocol.rs` and `extension/src/protocol.ts` are mirrored by hand. A task that changes one changes the other in the same commit. `PROTOCOL_VERSION` is `2` in `crates/clippings-core/src/lib.rs` and `extension/src/protocol.ts` (Task 1). If another plan in this group already bumped it to 2, do not bump again: the release takes one bump.
- **Exact strings.** Setting key `clippings.general.showScanningProgress`, values `none`, `status bar`, `notification`, `tree`, `all`, default `status bar`. Methods `clippings/scanProgress` and `clippings/scanDiagnostics`. Command `clippings.exportScanDiagnostics`, title `Export Scan Diagnostics`, icon `$(output)`. Document name `clippings-scan-diagnostics-YYYYMMDD-HHMMSS.json`. Status bar `Clippings: Scanning... N files`, tooltip `Scanning PATH` then `Click to interrupt scan`. Notification title `Clippings: Scanning`, message `N files · PATH`. View message `Scanning... N files · PATH`. `N` is `toLocaleString('en-US')` followed by `file` or `files`.
- **Timing values.** Progress interval 100 ms. Notification threshold 500 ms of scan time. Diagnostics timeout 2000 ms. Error log 50 entries. Issues per scan 50.
- **No timer when idle.** `progress_due` exists only while a full scan runs and the mode is not `none`. The extension adds no timer outside the export command's timeout.
- **Manifest counts are relative.** This plan adds one setting and one command. On today's `main` that is 65 to 66 settings and 37 to 38 commands. If a sibling plan landed first, add one to whatever the tests say at that time.
- **README copies.** `README.md` and `extension/README.md` are the same document. A task that changes one makes the identical change to the other and runs `cmp README.md extension/README.md`.
- **Rust gates** before every commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `INSTA_UPDATE=no cargo test --all --locked`.
- **Extension gates** before every commit that touches `extension/`: `pnpm -C extension typecheck`, then `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit` (unit tests run from the esbuild output and `protocol.test.ts` spawns the debug server). Tasks 8 and 9 also run `pnpm -C extension test:integration`. VS Code windows open during integration runs. Do not click in them.
- **Base commit.** Before Task 1, record the commit the work starts from: `git rev-parse HEAD > "$(git rev-parse --git-dir)/scan-progress-base"`. The file is not tracked. Task 10 builds its baseline from that commit, never from `main`, because `main` may already hold this work by then.
- **Unit tests import no `vscode`.** `pnpm -C extension test:unit` runs the esbuild bundles under plain mocha, `build.mjs` marks `vscode` as external, and there is no stub. A module that a unit test imports must not import `vscode`, `vscode-languageclient` or any module that does, except with `import type`. Pure code lives in its own module (`status/presentation.ts` next to `status/controller.ts` is the model).
- **Cargo test filters.** `cargo test` takes one positional filter. Two or more go after `--`: `cargo test -p clippings-core --lib -- a::tests b::tests`.
- **Commits** use the repository's conventional subjects (`feat(server): ...`, `feat(extension): ...`, `test(...)`, `docs: ...`).
- **Reference repositories** under `/private/tmp/claude-501/s/146555521573/scratchpad/repos/` are read-only and untrusted. Never run or copy code from them.

## Epic coordination (2026-12-25 batch)

This plan is one of seven written in parallel. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. What it fixes for this plan:

- **Order.** Fourth, after view-toggles, detection and problems-panel. It depends on none of them and can be developed in parallel with compound-files; the order only settles who edits the shared files first.
- **Protocol version.** The detection plan has already set `PROTOCOL_VERSION` to 2, so Task 1 skips the constant and the version literals and keeps only the setting work.
- **Counts on landing:** 72 to 73 settings, 39 to 40 commands, `NEW_KEYS` 11 to 12.
- **Names: "scan diagnostics", never bare "diagnostics".** The problems-panel plan publishes LSP diagnostics and owns `problems.rs`, `problems::diagnostics`, `protocol::Diagnostic`, `PublishDiagnosticsParams` and `method::PUBLISH_DIAGNOSTICS`. To keep the two apart, everything this plan adds for the snapshot carries the `scan` prefix: the request `clippings/scanDiagnostics`, the Rust module `scan_diagnostics.rs` with `ScanDiagnostics`, `method::SCAN_DIAGNOSTICS`, `protocol::ScanDiagnosticsResult`, and in the extension `Method.scanDiagnostics`, `m.ScanDiagnostics`, `ServerConnection.scanDiagnostics(timeoutMs)`, `src/scanDiagnostics/snapshot.ts`, `src/commands/scanDiagnostics.ts`, `registerScanDiagnostics` and the test files `scanDiagnostics.test.ts`. The command id `clippings.exportScanDiagnostics` and the document name were already unambiguous. The first draft of this plan used the bare names; they were renamed when the plans were reconciled.
- **`Changes` flags.** This plan adds `Changes::progress`; problems-panel has added `Changes::problems`. Keep both in `Changes::any`.
- **`handle_request`.** This plan gives it `now: Instant` (deviation 5). The todo-actions plan, which lands later, changes its return type to `Option<Response>`; the combined signature is `handle_request(&mut self, r: Request, now: Instant) -> Option<Response>`. Nothing to do here.
- **The walk.** If the compound-files plan has landed first (`grep -n "languages: &Languages" crates/clippings-core/src/walker.rs` prints something), `walk_and_scan` already takes `languages: &Languages` after `pattern`. Give `walk_and_scan_observed` the same parameter in the same place, `(cfg, roots, pattern, languages, fs, cancel, progress)`, and count a compound file or a notebook as one scanned file. In the roadmap's order compound-files lands after this plan and makes that change itself.
- **The snapshot's `settings`** is the server's whole configuration object, so it shows every setting the other plans add (`regex.commentAware`, `languages.*`, `general.problems`, `actions.*`) without any change here. Tests that compare the object against a fixed key list must take the keys from `Settings`, not from a literal written today.
- **Config file.** `general.showScanningProgress` is read by the client through `scanProgressMode(sync.current)`, so a value set in the workspace config file (which lands last) is honoured without a change here. Do not read it with `vscode.workspace.getConfiguration` anywhere.

## Deviations from the spec

Each was forced by the code as it is. Tell the owner if any is unwanted.

1. **`extension/src/importer/keys.ts` does change.** The spec says it does not, but `importer.test.ts` asserts that `CLIPPINGS_KEYS` equals the manifest's settings, so the new key joins `NEW_KEYS` (Task 1). Nothing is imported for it.
2. **`ScanProgressParams` is not checked against the real server in `protocol.test.ts`.** A real server only sends progress for a scan longer than 100 ms, which a unit fixture cannot guarantee. Its exact key list is asserted on a real message in `crates/clippings-core/tests/server.rs` with a gated file system (Task 5), and the TypeScript type is pinned by a `satisfies Record<keyof ScanProgressParams, 1>` list.
3. **`ScanProgress` has a fifth counter, `todos`,** so `scan.current.todos` can be live. It costs one relaxed add per file that has todos.
4. **A sample with no new current file keeps the previous one.** The scheduler does not treat "no worker started a file since the last sample" as a change, so an idle tick sends nothing.
5. **`handle_request` gains a `now: Instant` parameter,** needed for `uptimeMs` and the live `durationMs` under the fake clock.
6. **Home replacement works on every string in the snapshot,** not only on path fields, because walk error messages and `state.error` embed paths (Task 2 gives the rule).
7. **No scan record is kept when there are no walked roots.** That is how "No workspace folder: the scan records are null" holds while `full_rescan` still runs as today.
8. **The performance gate uses `clippings scan` and `scripts/memprofile.py first-tree`,** because `clippings bench` does not exist yet (main spec milestone 6). The CLI measures the per-file counter cost. The server run measures the sampling and the messages, once with progress `none` and once with `all`, through a new `--progress` flag on `first-tree`. The synthetic set is two `scripts/memprofile.py generate ... files100k` directories under one parent, scanned as one root (Task 10).
9. **The connection gains an `onStopped` event** for "the connection's stop path also clears progress".
10. **An unknown `showScanningProgress` string is read as `status bar` by the server,** not rejected. Every other enum in the configuration is strict, and a strict one here would make the whole configuration unreadable: at `initialize` the server then starts on the defaults for every setting (`take_unreadable_settings` in `main_loop.rs`), so one typo in a display setting would drop the user's tags, regex and excludes. The server only tests this value against `none`, and the client already falls back to `status bar`. A value of the wrong type (a number, a list) is still an unreadable configuration, as for any setting. Say so if you want it strict like `general.statusBar`.
11. **A cancelled notification stays closed for the rest of that scan.** The spec says only that Cancel runs `clippings.stopScan`. Without this, the next progress message, at most 100 ms later, would open the toast again until the walk notices the stop.
12. **Live counts skip a file a second root reaches again.** `file_scanned` runs only for the first visit of a path, so `clippings/scanProgress.filesScanned` and `scan.current` match the walk's `seen` count even with nested walked roots. `filesSkipped` and `errorCount` still count once per visit; the spec's field notes now say so.
13. **The snapshot code is split in two modules:** `extension/src/scanDiagnostics/snapshot.ts` (pure) and `extension/src/commands/scanDiagnostics.ts` (the command), with `settleWithin` in `extension/src/server/settle.ts`. The spec names one file. The unit tests cannot load a module that imports `vscode`.

## Review Focus

Inputs the spec implies but its test list does not cover. Each has a test in the task that owns the code.

1. **A home directory that is a prefix of another name, appears inside an error message, or differs in drive-letter case** (`/Users/g` against `/Users/gina`, `c:\Users\g` against `C:\Users\g`). The user name must not leak and unrelated paths must not be mangled. Tests `home_relative_*` (Task 2) and `replaces the home directory in every string` (Task 9).
2. **Nested or overlapping walked roots**, where a file is scanned once per root that reaches it. The live `filesScanned`, the finished record and the tree must agree. Tests `nested_roots_count_each_file_once` (Task 3), which pins the live counters, and `the_finished_record_counts_come_from_the_outcome` (Task 4), which pins the record. `filesSkipped` and `errorCount` are per visit and are not covered by this claim.
3. **Progress that arrives when it should not**: after the final status, from an older scan generation, after the user cancelled the notification, or left on screen because the server died mid-scan and never sent a final status. Tests `drops progress that arrives while no scan is running`, `drops progress from an older scan generation`, `keeps a cancelled notification closed until the scan ends` and `clears every surface when the server stops mid-scan` (Task 8). The last one asserts while the server is stopped, so no status from a new server can do the clearing.
4. **A server that is running but does not answer** (stuck scheduler), and one that answers after the timeout. The command must still open a document and the late answer must not surface as an unhandled rejection. Test `settleWithin gives up after the timeout and swallows a late failure` (Task 9).
5. **A hand-edited settings file with an unknown progress mode.** Server and client must both behave as `status bar`, and the rest of the configuration must stay in force: no warning, no fall back to the defaults (deviation 10). Tests `scan_progress_mode_wire_names_and_default` and `an_unknown_progress_mode_keeps_the_rest_of_the_configuration` (Task 1), and `falls back to status bar for an unknown mode` (Task 7).

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `crates/clippings-core/src/lib.rs` | modify | `PROTOCOL_VERSION = 2`, `pub mod scan_diagnostics; pub mod progress;` |
| `crates/clippings-core/src/settings.rs` | modify | `ScanProgressMode`, `General::show_scanning_progress`, `Changes::progress` |
| `crates/clippings-core/src/scanDiagnostics.rs` | create | Scan records, error log, home replacement, the `ScanDiagnostics` result. Pure. |
| `crates/clippings-core/src/progress.rs` | create | `ScanProgress` shared counters, `display_path` |
| `crates/clippings-core/src/walker.rs` | modify | `walk_and_scan_observed` |
| `crates/clippings-core/src/protocol.rs` | modify | Two methods, `ScanProgressParams`, `ScanDiagnosticsResult` |
| `crates/clippings-core/src/server/mod.rs`, `main_loop.rs` | modify | Triggers, records, progress timer, diagnostics request |
| `crates/clippings-core/src/index.rs`, `documents.rs` | modify | Count accessors for the snapshot |
| `extension/package.json` | modify | The setting, the command, one enum description |
| `extension/src/protocol.ts`, `src/server/messages.ts` | modify | The mirror and typed messages |
| `extension/src/status/progress.ts` | create | Surfaces and text. Pure. |
| `extension/src/status/progressNotification.ts` | create | The open `withProgress` toast |
| `extension/src/status/presentation.ts`, `controller.ts` | modify | Status bar with progress, the three surfaces |
| `extension/src/server/connection.ts`, `crashHistory.ts` | modify | Relay, `scanDiagnostics`, process facts |
| `extension/src/server/settle.ts` | create | `settleWithin`. Pure, no `vscode` import. |
| `extension/src/scanDiagnostics/snapshot.ts` | create | Snapshot types and builder, `snapshotName`, `homeRelative`, `clientFacts`. Pure, no `vscode` import. |
| `extension/src/commands/scanDiagnostics.ts` | create | `registerScanDiagnostics`: the command only |
| `extension/src/export/documents.ts`, `src/extension.ts`, `src/testApi.ts` | modify | Shared provider, wiring, test hooks |
| `scripts/memprofile.py` | modify | Protocol version literal (Task 1), `first-tree --progress` (Task 10) |

---

### Task 1: Protocol version 2 and the `showScanningProgress` setting

**Files:**
- Modify: `crates/clippings-core/src/lib.rs`, `crates/clippings-core/src/settings.rs`
- Modify (version literal `1` to `2`): `crates/clippings-core/src/protocol.rs` (test), `crates/clippings-core/src/server/tests.rs` (two), `crates/clippings-core/tests/server.rs` (`Client::start`), `crates/clippings/tests/lsp.rs` (two), `crates/clippings/tests/cli.rs`, `scripts/smoke-tillix.py`, `scripts/memprofile.py`
- Modify: `extension/src/protocol.ts`, `extension/package.json`, `extension/src/importer/keys.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `importer.test.ts`, `serverResolution.test.ts`, `extension/src/test/integration/server.test.ts` (three fake probe scripts print `"protocolVersion":2`)

**Interfaces:**
- Produces (Rust): `settings::ScanProgressMode { None, StatusBar, Notification, Tree, All }` with serde names `none`, `status bar`, `notification`, `tree`, `all`, `#[default] StatusBar`, derives as `StatusBarMode` except `Deserialize`, which is written by hand: it reads a `String`, maps each of the five names to its mode and every other string to `StatusBar` (deviation 10). A value that is not a string is still an error. `General::show_scanning_progress: ScanProgressMode`. `Changes::progress: bool`, included in `Changes::any()`.
- Produces (TypeScript): `export const PROTOCOL_VERSION = 2;`, `export type ScanProgressMode = 'none' | 'status bar' | 'notification' | 'tree' | 'all';`, `General.showScanningProgress: ScanProgressMode`.

- [ ] **Step 1: Write the failing Rust tests** in `settings.rs` `mod tests`

```rust
#[test]
fn scan_progress_mode_wire_names_and_default() {
    use ScanProgressMode::*;
    assert_eq!(Settings::default().general.show_scanning_progress, StatusBar);
    for (name, mode) in [("none", None), ("status bar", StatusBar), ("notification", Notification), ("tree", Tree), ("all", All)] {
        let s: Settings = serde_json::from_value(serde_json::json!({ "general": { "showScanningProgress": name } })).unwrap();
        assert_eq!(s.general.show_scanning_progress, mode);
        assert_eq!(serde_json::to_value(&s).unwrap()["general"]["showScanningProgress"], name);
    }
    // An unknown name must not make the whole configuration unreadable (deviation 10).
    for unknown in ["bogus", "", "Status Bar"] {
        let s: Settings = serde_json::from_value(serde_json::json!({ "general": { "showScanningProgress": unknown, "tags": ["XXX"] } })).unwrap();
        assert_eq!(s.general.show_scanning_progress, StatusBar);
        assert_eq!(s.general.tags, ["XXX"]);
    }
    // The wrong type is unreadable, as for any setting.
    assert!(serde_json::from_value::<Settings>(serde_json::json!({ "general": { "showScanningProgress": 42 } })).is_err());
}

#[test]
fn a_progress_mode_change_sets_progress_alone() {
    let base = Settings::default();
    let mut s = base.clone();
    s.general.show_scanning_progress = ScanProgressMode::None;
    let c = s.changes_from(&base);
    assert_eq!(c, Changes { progress: true, ..Default::default() });
    assert!(c.any());
}
```

  And in `crates/clippings-core/tests/server.rs`, next to `a_setting_of_the_wrong_type_starts_on_the_defaults_with_a_warning`, the startup behaviour the unit test cannot show:

```rust
#[test]
fn an_unknown_progress_mode_keeps_the_rest_of_the_configuration() {
    let (_t, root) = workspace();
    // The fixture is src/a.ts "// TODO alpha" and b.ts "// FIXME beta". On the defaults both show.
    let mut s = settings();
    s["general"] = json!({ "showScanningProgress": "bogus", "tags": ["FIXME"] });
    let mut c = Client::start(&root, s, true);
    let status = c.expect("clippings/status", |s| s["scanning"] == false);
    assert_eq!(status["warnings"], json!([]), "not an unreadable configuration");
    c.expect("clippings/treeChanged", |_| true);
    let top = c.children(None);
    let root_id = top["nodes"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(labels(&c.children(Some(&root_id))), vec!["b.ts"], "the tags setting is in force, not the defaults");
    c.shutdown();
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p clippings-core --lib settings::tests`
Expected: does not compile, `ScanProgressMode` not found.

- [ ] **Step 3: Implement the Rust side.** Add the enum with its hand-written `Deserialize` (see Interfaces), the field (default `StatusBar`) and `Changes::progress`, set in `changes_from` only from this field and left out of `rescan`, `view` and `status`. Set `PROTOCOL_VERSION` to `2`. Change every `"protocolVersion": 1` literal listed under Files to `2`, and `cli.rs`'s assertion to `2`.

- [ ] **Step 4: Run the Rust gates**

Run: `cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && INSTA_UPDATE=no cargo test --all --locked`
Expected: all pass, two more unit tests than before in `clippings-core` (180) and one more in `tests/server.rs`.

- [ ] **Step 5: Write the failing extension tests**

In `manifest.test.ts`: rename the settings test to `declares 66 settings, ...` with `assert.equal(keys.length, 66)`, widen the `Setting` interface with `enum?: string[]` and `markdownEnumDescriptions?: string[]`, and add:

```ts
it('declares the scan progress setting after statusBarClickBehaviour', () => {
  const s = settings['clippings.general.showScanningProgress'];
  assert.equal(s?.default, 'status bar');
  assert.deepEqual(s?.enum, ['none', 'status bar', 'notification', 'tree', 'all']);
  assert.equal(s?.markdownEnumDescriptions?.length, 5);
  const general = Object.keys(manifest.contributes.configuration.find((g) => g.title === 'General')?.properties ?? {});
  assert.equal(general.indexOf('clippings.general.showScanningProgress'), general.indexOf('clippings.general.statusBarClickBehaviour') + 1);
  assert.equal(settings['clippings.general.statusBar']?.markdownEnumDescriptions?.[0], 'Show nothing in the status bar when idle');
});
```

In `importer.test.ts`: the title becomes `61 carried and 5 new` and `assert.equal(NEW_KEYS.length, 5)`. In `serverResolution.test.ts`: `assert.equal(info.protocolVersion, 2)` and the mismatch regex `/protocol version 0, but this extension needs 2/`.

- [ ] **Step 6: Run them and see them fail**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
Expected: the manifest, importer and probe tests fail (65 settings, 4 new keys, protocol 2 from the rebuilt server against a client that still wants 1).

- [ ] **Step 7: Implement the extension side.**
  - `protocol.ts`: `PROTOCOL_VERSION = 2`, the `ScanProgressMode` type, the `General` field.
  - `package.json`: the setting after `clippings.general.statusBarClickBehaviour`, `type: string`, `scope: window`, `markdownDescription` "Where to show progress while the workspace is being scanned." and the five `markdownEnumDescriptions` from spec 2.1, word for word. Change `clippings.general.statusBar`'s first enum description to "Show nothing in the status bar when idle".
  - `importer/keys.ts`: add `'general.showScanningProgress'` to `NEW_KEYS`.
  - `server.test.ts`: the three fake probe scripts print `"protocolVersion":2`.

- [ ] **Step 8: Run the extension gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: PASS. The typecheck names any `General` literal that needs the new field.

- [ ] **Step 9: Commit**

```bash
git add crates scripts extension
git commit -m "feat: protocol version 2 and the showScanningProgress setting"
```

---

### Task 2: Diagnostics data types (`scan_diagnostics.rs`)

**Files:**
- Create: `crates/clippings-core/src/scanDiagnostics.rs` (tests in its `mod tests`)
- Modify: `crates/clippings-core/src/lib.rs` (`pub mod scan_diagnostics;`)

**Interfaces:**
- Produces:

```rust
pub const ERROR_LOG_CAP: usize = 50;

#[serde(rename_all = "lowercase")]
pub enum ErrorSource { Walk, Read, Scan, Configuration, Watcher }

#[serde(rename_all = "camelCase")]
pub struct ErrorEntry { pub at: String, pub source: ErrorSource, pub path: Option<String>, pub message: String }

pub struct ErrorLog { /* VecDeque<ErrorEntry> */ }
impl ErrorLog {
    pub fn push(&mut self, entry: ErrorEntry);          // evicts the oldest past ERROR_LOG_CAP
    pub fn entries(&self) -> Vec<ErrorEntry>;           // oldest first
}

pub enum ScanTrigger { Startup, Refresh, Configuration, WorkspaceFolders, IgnoreFile, Git, Periodic, WatcherFailure, Recovery }
// serde names: startup, refresh, configuration, "workspace folders", "ignore file", git, periodic, "watcher failure", recovery

#[serde(rename_all = "lowercase")]
pub enum ScanOutcome { Completed, Cancelled, Failed, Superseded }

#[serde(rename_all = "camelCase")]
pub struct ScanRecord {
    pub generation: u64, pub trigger: ScanTrigger, pub started_at: String, pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")] pub outcome: Option<ScanOutcome>,
    pub files_scanned: u64, pub files_with_todos: u64, pub todos: u64, pub files_skipped: u64, pub error_count: u64,
}

/// `2026-12-25T10:15:30Z`: UTC, whole seconds.
pub fn timestamp(t: chrono::DateTime<chrono::Utc>) -> String;
/// Replaces each occurrence of `home` in `text` with `~`.
pub fn home_relative(text: &str, home: Option<&str>) -> String;
/// Applies `home_relative` to every string in `value`, object keys excluded.
pub fn redact_home(value: &mut serde_json::Value, home: Option<&str>);
```

  All wire types derive `Clone, Debug, PartialEq, Serialize, Deserialize`. The enums also derive `Copy, Eq`. `ErrorLog` derives `Default`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn home_relative_replaces_unix_and_windows_homes() {
    let h = Some("/Users/g");
    assert_eq!(home_relative("/Users/g/src/app", h), "~/src/app");
    assert_eq!(home_relative("/Users/g", h), "~");
    assert_eq!(home_relative("/Users/g/", Some("/Users/g/")), "~/");
    assert_eq!(home_relative(r"C:\Users\g\src", Some(r"C:\Users\g")), r"~\src");
    assert_eq!(home_relative(r"c:\Users\g\src", Some(r"C:\Users\g")), r"~\src", "drive letter case");
}

#[test]
fn home_relative_leaves_lookalikes_alone() {
    let h = Some("/Users/g");
    for same in ["/Users/gina/x", "/Users/g.bak/x", "/Users/g-old", "/mnt/Users/g/x", "file:///Users/g/x", "src/**/*.ts"] {
        assert_eq!(home_relative(same, h), same);
    }
    for home in [None, Some(""), Some("/")] {
        assert_eq!(home_relative("/Users/g/x", home), "/Users/g/x");
    }
}

#[test]
fn home_relative_reaches_into_messages() {
    assert_eq!(
        home_relative("/Users/g/a: Permission denied (see /Users/g/b)", Some("/Users/g")),
        "~/a: Permission denied (see ~/b)"
    );
}

#[test]
fn redact_home_walks_every_string_but_no_key() {
    let mut v = serde_json::json!({ "/Users/g/key": ["/Users/g/a", { "p": "/Users/g/b", "n": 1 }] });
    redact_home(&mut v, Some("/Users/g"));
    assert_eq!(v, serde_json::json!({ "/Users/g/key": ["~/a", { "p": "~/b", "n": 1 }] }));
}

#[test]
fn the_error_log_keeps_the_newest_50_oldest_first() {
    let mut log = ErrorLog::default();
    for i in 0..60 {
        log.push(ErrorEntry { at: String::new(), source: ErrorSource::Read, path: None, message: i.to_string() });
    }
    let e = log.entries();
    assert_eq!((e.len(), e[0].message.as_str(), e[49].message.as_str()), (50, "10", "59"));
}

#[test]
fn records_serialise_with_the_spec_names() {
    let r = ScanRecord { generation: 4, trigger: ScanTrigger::WorkspaceFolders, started_at: "t".into(), duration_ms: 43,
        outcome: None, files_scanned: 3, files_with_todos: 2, todos: 5, files_skipped: 1, error_count: 0 };
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["trigger"], "workspace folders");
    assert_eq!(v["startedAt"], "t");
    assert_eq!(v["filesWithTodos"], 2);
    assert!(v.get("outcome").is_none(), "absent on a running scan");
    let names = |t: ScanTrigger| serde_json::to_value(t).unwrap();
    assert_eq!(names(ScanTrigger::IgnoreFile), "ignore file");
    assert_eq!(names(ScanTrigger::WatcherFailure), "watcher failure");
    assert_eq!(serde_json::to_value(ScanOutcome::Superseded).unwrap(), "superseded");
    assert_eq!(serde_json::to_value(ErrorSource::Configuration).unwrap(), "configuration");
    use chrono::TimeZone;
    assert_eq!(timestamp(chrono::Utc.with_ymd_and_hms(2026, 12, 25, 10, 15, 30).unwrap()), "2026-12-25T10:15:30Z");
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p clippings-core --lib scan_diagnostics::tests`
Expected: does not compile, module `scan_diagnostics` not found.

- [ ] **Step 3: Implement the module.** The one rule the signatures do not fix is `home_relative`'s:
  - Trim trailing `/` and `\` from `home`. A home shorter than two characters after that replaces nothing.
  - An occurrence counts only when the character before it is absent or is not a path-name character or separator (alphanumeric, `_`, `-`, `.`, `/`, `\`), and the character after it is absent or is not a path-name character (alphanumeric, `_`, `-`, `.`).
  - When `home` starts with a drive letter and a colon, that letter matches in either case. Everything else matches exactly.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p clippings-core --lib scan_diagnostics::tests`
Expected: 6 passed.

- [ ] **Step 5: Run the Rust gates and commit**

```bash
git add crates/clippings-core/src/scanDiagnostics.rs crates/clippings-core/src/lib.rs
git commit -m "feat(server): scan record, error log and home replacement types"
```

---

### Task 3: `ScanProgress` and the observed walk

**Files:**
- Create: `crates/clippings-core/src/progress.rs` (tests in its `mod tests`)
- Modify: `crates/clippings-core/src/walker.rs`, `crates/clippings-core/src/lib.rs` (`pub mod progress;`)

**Interfaces:**
- Consumes: `scan_diagnostics::ErrorSource`.
- Produces:

```rust
pub const MAX_SCAN_ISSUES: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanIssue { pub source: ErrorSource, pub path: Option<PathBuf>, pub message: String }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgressCounts { pub scanned: u64, pub with_todos: u64, pub todos: u64, pub skipped: u64, pub error_count: u64 }

pub struct ScanProgress { /* five AtomicU64, want_current: AtomicBool, current: Mutex<Option<PathBuf>>, issues: Mutex<Vec<ScanIssue>> */ }
impl ScanProgress {
    pub fn new() -> Self;                               // want_current starts true
    pub fn start_file(&self, path: &Path);              // worker: see the rule below; one relaxed load when no sample is wanted
    pub fn file_scanned(&self, todos: usize);           // scanned += 1; with_todos and todos when todos > 0. First visit of a path only.
    pub fn file_skipped(&self);
    pub fn issue(&self, source: ErrorSource, path: Option<&Path>, message: String); // error_count += 1; kept while under the cap
    pub fn counts(&self) -> ProgressCounts;
    pub fn take_current(&self) -> Option<PathBuf>;      // scheduler: takes the stored path and sets want_current
    pub fn take_issues(&self) -> Vec<ScanIssue>;
}
impl Default for ScanProgress { /* new() */ }

/// `path` relative to its deepest root in `roots`, `/` separators, lossy UTF-8. The whole path when no root holds it.
pub fn display_path(path: &Path, roots: &[PathBuf]) -> String;

// walker.rs
pub fn walk_and_scan_observed(cfg: &CoreConfig, roots: &[PathBuf], pattern: &ScanPattern, fs: Arc<dyn Fs>,
    cancel: &AtomicBool, progress: &ScanProgress) -> Result<WalkOutcome, CoreError>;
```

  `walk_and_scan` keeps its signature and calls `walk_and_scan_observed` with `&ScanProgress::new()`. `WalkOutcome` is unchanged. All counter operations use `Ordering::Relaxed`.

  **`start_file` must not write on the common path.** Its body is:

```rust
if self.want_current.load(Ordering::Relaxed)
    && self.want_current.compare_exchange(true, false, Ordering::Relaxed, Ordering::Relaxed).is_ok()
{
    *self.current.lock().unwrap() = Some(path.to_path_buf());
}
```

  Do not use `swap(false)` on its own: that writes to a cache line every worker shares, once per file, which is the contention spec 3.2 and D7 rule out. The load is the only per-file operation when no sample is wanted.

- [ ] **Step 1: Write the failing `progress.rs` tests**

```rust
#[test]
fn counters_add_up() {
    let p = ScanProgress::new();
    p.file_scanned(0); p.file_scanned(3); p.file_skipped();
    assert_eq!(p.counts(), ProgressCounts { scanned: 2, with_todos: 1, todos: 3, skipped: 1, error_count: 0 });
}

#[test]
fn one_path_is_stored_per_request() {
    let p = ScanProgress::new();
    p.start_file(Path::new("/w/a")); p.start_file(Path::new("/w/b"));
    assert_eq!(p.take_current(), Some(PathBuf::from("/w/a")));
    p.start_file(Path::new("/w/c")); p.start_file(Path::new("/w/d"));
    assert_eq!(p.take_current(), Some(PathBuf::from("/w/c")));
    assert_eq!(p.take_current(), None, "no worker started a file since");
}

#[test]
fn issues_stop_at_50_but_the_count_goes_on() {
    let p = ScanProgress::new();
    for i in 0..60 { p.issue(ErrorSource::Read, None, i.to_string()); }
    assert_eq!(p.counts().error_count, 60);
    let kept = p.take_issues();
    assert_eq!((kept.len(), kept[0].message.as_str(), kept[49].message.as_str()), (50, "0", "49"));
}

#[test]
fn display_path_is_relative_to_the_deepest_root() {
    let roots = [PathBuf::from("/w"), PathBuf::from("/w/inner")];
    assert_eq!(display_path(Path::new("/w/inner/src/a.ts"), &roots), "src/a.ts");
    assert_eq!(display_path(Path::new("/w/b.ts"), &roots), "b.ts");
    assert_eq!(display_path(Path::new("/elsewhere/x"), &roots), "/elsewhere/x");
}

#[cfg(unix)]
#[test]
fn display_path_is_lossy_for_non_utf8_names() {
    use std::os::unix::ffi::OsStrExt;
    let p = Path::new(std::ffi::OsStr::from_bytes(b"/w/caf\xe9.ts"));
    assert_eq!(display_path(p, &[PathBuf::from("/w")]), "caf\u{fffd}.ts");
}
```

- [ ] **Step 2: Write the failing `walker.rs` tests**

```rust
#[test]
fn observed_counts_match_the_outcome() {
    // root: a.ts "// TODO a", b.ts "// FIXME b\n// TODO c", c.ts "no tags", bin.dat b"\x00// TODO"
    let progress = ScanProgress::new();
    let out = walk_and_scan_observed(&cfg, &[root], &p, Arc::new(NativeFs), &AtomicBool::new(false), &progress).unwrap();
    let c = progress.counts();
    assert_eq!((out.seen.len(), out.files.len()), (3, 2));
    assert_eq!(c, ProgressCounts { scanned: 3, with_todos: 2, todos: 3, skipped: 1, error_count: 0 });
}

#[test]
fn an_unreadable_file_is_an_issue() {
    // DeniedFs wraps NativeFs; `len` of a path ending in "locked.ts" returns
    // io::Error::new(io::ErrorKind::PermissionDenied, "denied").
    // root: a.ts "// TODO a", locked.ts "// TODO b"
    let out = walk_and_scan_observed(&cfg, &[root.clone()], &p, Arc::new(DeniedFs), &AtomicBool::new(false), &progress).unwrap();
    assert_eq!(out.seen, vec![root.join("a.ts")]);
    assert_eq!(progress.take_issues(), vec![ScanIssue { source: ErrorSource::Read, path: Some(root.join("locked.ts")), message: "denied".into() }]);
    assert_eq!((progress.counts().skipped, progress.counts().error_count), (1, 1));
}

#[test]
fn nested_roots_count_each_file_once() {
    // The fixture of `nested_roots_yield_each_file_once`: root/a.ts "// TODO outer",
    // root/inner/b.ts "// TODO inner", root/inner/c.ts "no tags". Roots [root, root/inner],
    // so the walker reaches b.ts and c.ts twice.
    let progress = ScanProgress::new();
    let out = walk_and_scan_observed(&cfg, &[root.clone(), inner.clone()], &p, Arc::new(NativeFs), &AtomicBool::new(false), &progress).unwrap();
    let c = progress.counts();
    assert_eq!(c.scanned, out.seen.len() as u64);
    assert_eq!((c.scanned, c.with_todos, c.todos), (3, 2, 2));
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_is_a_walk_issue() {
    // root/locked/ chmod 000. Return early if std::fs::read_dir(&locked).is_ok() (running as root).
    // Restore mode 755 before the temp dir drops.
    let issues = progress.take_issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].source, ErrorSource::Walk);
    assert_eq!(issues[0].path.as_deref(), Some(locked.as_path()));
    assert!(!issues[0].message.contains(&*locked.to_string_lossy()), "the path is not repeated in the message");
}
```

- [ ] **Step 3: Run them and see them fail**

Run: `cargo test -p clippings-core --lib -- progress::tests walker::tests`
Expected: does not compile, `ScanProgress` not found.

- [ ] **Step 4: Implement `progress.rs` and `walk_and_scan_observed`.** In the worker closure: call `start_file` before scanning each file; `Ok(Some(todos))` calls `file_scanned(todos.len())` only when `seen.lock().unwrap().insert(path.clone())` returns `true`, so a file that a second, nested root reaches again is counted once (the insert is already there; keep its result); `Ok(None)` calls `file_skipped()`; a read `Err(e)` calls `file_skipped()` and `issue(Read, Some(path), e.to_string())`; a walk-entry `Err(e)` calls `issue(Walk, path, message)`. For a walk error, take the path from the `ignore::Error::WithPath` variant (looking through `WithLineNumber` and `WithDepth`), and use the inner `io::Error`'s text as the message when `e.io_error()` is `Some`, else `e.to_string()`. Keep both existing `tracing::debug!` lines.

- [ ] **Step 5: Run the tests**

Run: `cargo test -p clippings-core --lib -- progress::tests walker::tests && cargo test -p clippings-core --test golden`
Expected: PASS, and the golden snapshots are unchanged.

- [ ] **Step 6: Run the Rust gates and commit**

```bash
git add crates/clippings-core/src/progress.rs crates/clippings-core/src/walker.rs crates/clippings-core/src/lib.rs
git commit -m "feat(server): count files and collect read errors during a walk"
```

---

### Task 4: Scan triggers, records and the error log in the scheduler

**Files:**
- Modify: `crates/clippings-core/src/server/mod.rs`
- Test: `crates/clippings-core/src/server/tests.rs`

**Interfaces:**
- Consumes: Task 2's types, Task 3's `ScanProgress` and `walk_and_scan_observed`.
- Produces (all private to `server`, read by Tasks 5 and 6):

```rust
pub enum Work { Walk { generation: u64, roots: Vec<PathBuf>, outcome: Result<WalkOutcome, String>, elapsed: Duration }, /* Git, Files unchanged */ }

struct RunningScan { generation: u64, trigger: ScanTrigger, started: Instant, started_at: String }

// new Server fields
progress: Arc<ScanProgress>,
current_scan: Option<RunningScan>,
last_scan: Option<ScanRecord>,
completed_scans: u64,
errors: ErrorLog,
last_walk_ms: Option<u64>,
/// What `send_status` last recorded as configuration errors.
noted: Vec<String>,

fn full_rescan(&mut self, trigger: ScanTrigger, now: Instant);
fn rescan_all(&mut self, trigger: ScanTrigger, now: Instant);
/// The running scan as a record: live counters, `duration_ms` up to `now`, no outcome.
fn current_record(&self, now: Instant) -> Option<ScanRecord>;
```

- Trigger per call site: `start` Startup, `clippings/rescan` Refresh, `configure` Configuration, `didChangeWorkspaceFolders` WorkspaceFolders, `process_events` IgnoreFile, `Work::Git` Git, the periodic timer Periodic, `Work::Files(None)` WatcherFailure, `recover` Recovery.

- [ ] **Step 1: Update the test helpers.** `walk(generation, roots, outcome)` gains a fourth parameter `elapsed: Duration`. Existing callers pass `Duration::ZERO`. Every direct `s.full_rescan()` in `server/tests.rs` becomes `s.full_rescan(ScanTrigger::Refresh, now)`. There are seven call sites today (lines 250, 285, 291, 362, 391, 401 and 727; find them with `grep -n 'full_rescan()' crates/clippings-core/src/server/tests.rs`), and `stop_scan_cancels_the_running_walk` is only one of them. Where a test has no `now` in scope, add `let now = Instant::now();`.

- [ ] **Step 2: Write the failing tests**

```rust
#[test]
fn each_trigger_is_recorded() {
    let trigger = |s: &Server| s.current_scan.as_ref().unwrap().trigger;
    // One fresh server per case, each driven through the real entry point:
    //   s.start(now)                                                      -> Startup
    //   handle_notification(RESCAN)                                        -> Refresh
    //   handle_notification(CONFIGURE, { "regex": { "regex": "($TAGS)" } }) -> Configuration
    //   handle_notification(DID_CHANGE_WORKSPACE_FOLDERS, added: [other])  -> WorkspaceFolders
    //   events(&mut s, &[(&root.join(".gitignore"), p::FILE_CHANGED)])     -> IgnoreFile
    //   s.git_heads.insert(root, "a"); handle_work(Work::Git { folder: root, head: Some("b") }) -> Git
    //   settings periodicRefreshInterval 1; s.start(now); s.tick(now + 60 s) -> Periodic
    //   handle_work(Work::Files(None))                                     -> WatcherFailure
    //   s.recover(now)                                                     -> Recovery
}

#[test]
fn the_finished_record_counts_come_from_the_outcome() {
    s.full_rescan(ScanTrigger::Refresh, now);
    let generation = s.scan_generation;
    let _ = next_walk(&s);                         // the real walk has ended; its counters are final
    for _ in 0..5 { s.progress.file_scanned(0); } // force the counters and the outcome apart: the record follows the outcome
    let files = vec![todo_file(root.join("src/a.ts"), "alpha"), todo_file(root.join("b.ts"), "beta")];
    s.handle_work(walk(generation, s.walked.clone(), fixed_outcome(files), Duration::from_millis(43)), now + Duration::from_millis(250));
    let last = s.last_scan.clone().unwrap();
    assert_eq!((last.generation, last.trigger, last.outcome), (generation, ScanTrigger::Refresh, Some(ScanOutcome::Completed)));
    assert_eq!((last.duration_ms, last.files_scanned, last.files_with_todos, last.todos), (250, 2, 2, 2));
    assert_eq!((last.files_skipped, last.error_count), (0, 0));
    assert_eq!(last.started_at.len(), 20);
    assert!(s.current_scan.is_none());
    assert_eq!((s.completed_scans, s.last_walk_ms), (1, Some(43)));
}

#[test]
fn cancelled_and_failed_scans_are_recorded() {
    // WalkOutcome { cancelled: true, .. } -> outcome Cancelled, completed_scans stays 0.
    // Err("scan panicked".into())         -> outcome Failed, counts from the counters, and
    //   s.errors.entries().last() == ErrorEntry { source: Scan, path: None, message: "scan panicked", .. }
}

#[test]
fn a_superseding_scan_records_superseded() {
    s.full_rescan(ScanTrigger::Refresh, now);
    let old = s.scan_generation;
    s.full_rescan(ScanTrigger::Configuration, now + Duration::from_millis(30));
    let last = s.last_scan.clone().unwrap();
    assert_eq!((last.generation, last.outcome, last.duration_ms), (old, Some(ScanOutcome::Superseded), 30));
    assert_eq!(s.current_scan.as_ref().unwrap().generation, old + 1);
    s.handle_work(walk(old, s.walked.clone(), fixed_outcome(vec![]), Duration::ZERO), now);
    assert_eq!(s.last_scan.as_ref().unwrap().generation, old, "a stale walk is still dropped");
}

#[test]
fn walk_issues_reach_the_error_log() {
    s.full_rescan(ScanTrigger::Refresh, now);
    let _ = next_walk(&s);
    s.progress.issue(ErrorSource::Read, Some(&root.join("locked.ts")), "denied".into());
    s.handle_work(walk(s.scan_generation, s.walked.clone(), fixed_outcome(vec![]), Duration::ZERO), now);
    let e = s.errors.entries().pop().unwrap();
    assert_eq!((e.source, e.path, e.message.as_str()), (ErrorSource::Read, Some(root.join("locked.ts").to_string_lossy().into_owned()), "denied"));
    assert_eq!(s.last_scan.as_ref().unwrap().error_count, 1);
}

#[test]
fn configuration_and_watcher_errors_are_logged_once() {
    // CONFIGURE { "regex": { "regex": "(unclosed" } } twice, then a status-only change
    // ({ "general": { "statusBar": "total" } } with the same bad regex):
    //   exactly one entry with source Configuration, path None, message containing "(unclosed".
    // handle_work(Work::Files(None)) adds one entry with source Watcher.
}

#[test]
fn without_walked_roots_no_scan_record_is_kept() {
    // Server::new with "workspaceFolders": [] ; s.start(now); apply next_walk.
    assert!(s.current_scan.is_none() && s.last_scan.is_none());
    assert_eq!(s.completed_scans, 0);
}
```

- [ ] **Step 3: Run them and see them fail**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: does not compile, `current_scan` not found.

- [ ] **Step 4: Implement.**
  - `full_rescan`: if a record is current, move it to `last_scan` as `Superseded` with the old counters and its issues appended to `errors`. Replace `self.progress` with a fresh `Arc`. Store a `RunningScan` unless `self.walked` is empty. The worker thread times the walk with its own `Instant`, calls `walk_and_scan_observed` with a clone of the `Arc`, and returns `elapsed` in `Work::Walk`.
  - `handle_work(Work::Walk)` for the current generation: outcome `Completed`, `Cancelled` (`o.cancelled`) or `Failed` (`Err`, also logged with source `Scan`). On `Ok`, `files_scanned = o.seen.len()`, `files_with_todos = o.files.len()`, `todos` is the sum over `o.files`; on `Err` all three come from the counters. `files_skipped` and `error_count` always come from the counters. `duration_ms` is `now - started`. Append the walk's issues to `errors` with `at = timestamp(Utc::now())` and the path lossily converted. Increment `completed_scans` only for `Completed`.
  - `send_status`: record `self.error` and each warning that is not in `self.noted` as a `Configuration` entry, then set `noted` to the current list. `walk_error` is not recorded here.
  - Both `Work::Files(None)` arms and a failed `NotifyWatcher::new` push a `Watcher` entry.

- [ ] **Step 5: Run the tests**

Run: `cargo test -p clippings-core --lib server::tests && cargo test -p clippings-core --test server`
Expected: PASS, 7 new tests.

- [ ] **Step 6: Run the Rust gates and commit**

```bash
git add crates/clippings-core/src/server
git commit -m "feat(server): record each scan's trigger, outcome, counts and errors"
```

---

### Task 5: The progress timer and `clippings/scanProgress`

**Files:**
- Modify: `crates/clippings-core/src/protocol.rs`, `crates/clippings-core/src/server/mod.rs`
- Modify (mirror): `extension/src/protocol.ts`, `extension/src/server/messages.ts`
- Test: `crates/clippings-core/src/server/tests.rs`, `crates/clippings-core/tests/server.rs`, `crates/clippings-core/src/protocol.rs` (`mod tests`)

**Interfaces:**
- Consumes: Task 4's `progress`, `current_scan`, `Changes::progress`, `progress::display_path`.
- Produces (Rust):

```rust
// protocol.rs
pub mod method { pub const SCAN_PROGRESS: &str = "clippings/scanProgress"; }
#[serde(rename_all = "camelCase")]
pub struct ScanProgressParams { pub generation: u64, pub files_scanned: u64, pub files_with_todos: u64, pub current_file: Option<String>, pub elapsed_ms: u64 }

// server/mod.rs
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
progress_due: Option<Instant>,
/// The count and file last sent for the current scan.
sent_progress: Option<(u64, Option<String>)>,
```

- Produces (TypeScript): `Method.scanProgress = 'clippings/scanProgress'`, `interface ScanProgressParams { generation: number; filesScanned: number; filesWithTodos: number; currentFile: string | null; elapsedMs: number }`, and in `messages.ts` `export const ScanProgress = new NotificationType<ScanProgressParams>(Method.scanProgress);`.

- [ ] **Step 1: Write the failing protocol test**

```rust
#[test]
fn scan_progress_is_camel_case() {
    let v = serde_json::to_value(ScanProgressParams { generation: 4, files_scanned: 12, files_with_todos: 3, current_file: None, elapsed_ms: 100 }).unwrap();
    assert_eq!(v, serde_json::json!({ "generation": 4, "filesScanned": 12, "filesWithTodos": 3, "currentFile": null, "elapsedMs": 100 }));
}
```

- [ ] **Step 2: Write the failing scheduler tests.** Two helpers in `server/tests.rs`: `progress_messages(rx: &Receiver<Message>) -> Vec<Value>` returns the params of every `SCAN_PROGRESS` notification drained from `rx`, and `scanning(root, settings) -> (Server, Receiver<Message>, Instant, Work)` builds a server, calls `full_rescan(ScanTrigger::Refresh, now)` and waits with `next_walk` so the two fixture files are counted and nothing else touches the counters. `ms(n)` is `Duration::from_millis(n)`.

```rust
#[test]
fn no_progress_before_100_ms() {
    assert_eq!(s.next_deadline(), Some(now + PROGRESS_INTERVAL));
    s.tick(now + ms(99));
    assert!(progress_messages(&rx).is_empty());
}

#[test]
fn one_message_per_due_tick_and_none_when_unchanged() {
    s.tick(now + ms(100));
    let m = progress_messages(&rx);
    assert_eq!(m.len(), 1);
    assert_eq!((&m[0]["generation"], &m[0]["filesScanned"], &m[0]["filesWithTodos"], &m[0]["elapsedMs"]),
               (&json!(s.scan_generation), &json!(2), &json!(2), &json!(100)));
    let file = m[0]["currentFile"].as_str().unwrap().to_string();
    assert!(file == "b.ts" || file == "src/a.ts", "{file}");
    assert_eq!(s.next_deadline(), Some(now + ms(200)));
    s.tick(now + ms(200));
    assert!(progress_messages(&rx).is_empty(), "nothing changed");
    s.progress.file_scanned(0);
    s.tick(now + ms(300));
    let m = progress_messages(&rx);
    assert_eq!((&m[0]["filesScanned"], &m[0]["elapsedMs"], m[0]["currentFile"].as_str()), (&json!(3), &json!(300), Some(file.as_str())));
}

#[test]
fn none_mode_sends_nothing_and_arms_no_timer() {
    // settings: { "general": { "showScanningProgress": "none" } }
    assert_eq!(s.next_deadline(), None);
    s.tick(now + ms(1000));
    assert!(progress_messages(&rx).is_empty());
}

#[test]
fn no_progress_after_the_final_status() {
    s.tick(now + ms(100));
    s.handle_work(walk_result, now + ms(150));
    assert_eq!(s.next_deadline(), Some(now + ms(150) + VIEW_DELAY), "only the view timer is left");
    s.tick(now + ms(1000));
    let methods = sent_methods(&rx);
    let last_progress = methods.iter().rposition(|m| m == method::SCAN_PROGRESS).unwrap();
    let final_status = methods.iter().rposition(|m| m == method::STATUS).unwrap();
    assert!(last_progress < final_status);
    assert_eq!(methods.iter().filter(|m| *m == method::SCAN_PROGRESS).count(), 1);
}

#[test]
fn the_mode_can_change_during_a_scan_without_a_rescan() {
    // start in "none"; CONFIGURE to "all" at now + 10 ms
    assert_eq!(s.next_deadline(), Some(now + ms(110)));
    assert_eq!(s.scan_generation, generation, "never starts a rescan");
    s.tick(now + ms(110));
    assert_eq!(progress_messages(&rx).len(), 1);
    // CONFIGURE back to "none"
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn an_idle_server_has_no_progress_timer() {
    // a server that never scanned, and one whose scan was applied and whose view timer ran:
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn a_new_scan_restarts_the_counts() {
    s.tick(now + ms(100));
    s.full_rescan(ScanTrigger::Refresh, now + ms(400));
    let _ = next_walk(&s);
    s.tick(now + ms(500));
    let m = progress_messages(&rx).pop().unwrap();
    assert_eq!((&m["generation"], &m["filesScanned"], &m["elapsedMs"]), (&json!(s.scan_generation), &json!(2), &json!(100)));
}
```

- [ ] **Step 3: Write the failing integration test** in `crates/clippings-core/tests/server.rs`. Add `Client::start_fs(root, options, dynamic, fs: Arc<dyn Fs>)`, which `start_with` now calls with `NativeFs`, and a `GateFs { closed: AtomicBool }` that delegates to `NativeFs` but whose `read` of a path with extension `ts` sleeps in 5 ms steps while `closed` is true. Only `.ts` reads are gated so the scheduler's own reads of ignore files never block.

```rust
#[test]
fn a_slow_scan_reports_progress_before_its_final_status_and_none_after() {
    let (_t, root) = workspace();
    let gate = Arc::new(GateFs { closed: AtomicBool::new(true) });
    let mut c = Client::start_fs(&root, json!({ "protocolVersion": 2, "settings": settings() }), true, gate.clone());
    let p = c.expect("clippings/scanProgress", |_| true);
    let mut keys: Vec<_> = p.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["currentFile", "elapsedMs", "filesScanned", "filesWithTodos", "generation"]);
    assert_eq!(p["filesScanned"], 0);
    assert!(["b.ts", "src/a.ts"].contains(&p["currentFile"].as_str().unwrap()));
    gate.closed.store(false, Ordering::Relaxed);
    c.expect("clippings/status", |s| s["scanning"] == false);
    // `expect` forgot everything up to the final status. Three intervals later a
    // round trip collects whatever the server sent since into the backlog.
    std::thread::sleep(Duration::from_millis(300));
    c.children(None);
    assert!(c.backlog.iter().all(|m| !matches(m, "clippings/scanProgress", &|_| true)));
    c.shutdown();
}
```

- [ ] **Step 4: Run them and see them fail**

Run: `cargo test -p clippings-core --lib -- server::tests protocol::tests && cargo test -p clippings-core --test server`
Expected: does not compile, `SCAN_PROGRESS` not found.

- [ ] **Step 5: Implement the server side.**
  - `full_rescan`: `sent_progress = None`, and `progress_due = later(now, PROGRESS_INTERVAL)` when the mode is not `None`, else `None`.
  - `next_deadline` includes `progress_due`.
  - `tick`: when `progress_due` is due and `scanning`, read `counts()`, call `take_current()` and map it through `display_path(path, &self.walked)`. A `None` sample keeps the file in `sent_progress`. Send when `sent_progress` is `None` and there is something to show (`scanned > 0` or a file), or when the pair differs from `sent_progress`. `elapsed_ms` is `now - current_scan.started`. Rearm for `now + PROGRESS_INTERVAL`. When not scanning, clear the timer.
  - `handle_work(Work::Walk)` for the current generation clears `progress_due` before `send_status`.
  - `configure`: on `changes.progress` while `scanning`, arm the timer and reset `sent_progress` for any mode but `None`, and clear the timer for `None`.

- [ ] **Step 6: Mirror in the extension.** Add the method, the interface and the typed notification named under Interfaces.

- [ ] **Step 7: Run the gates**

Run: the Rust gates, then `pnpm -C extension typecheck`
Expected: PASS, 9 new Rust tests (1 protocol, 7 scheduler, 1 integration).

- [ ] **Step 8: Commit**

```bash
git add crates/clippings-core extension/src/protocol.ts extension/src/server/messages.ts
git commit -m "feat(server): send clippings/scanProgress every 100 ms during a full scan"
```

---

### Task 6: The `clippings/scanDiagnostics` request

**Files:**
- Modify: `crates/clippings-core/src/scanDiagnostics.rs`, `protocol.rs`, `server/mod.rs`, `server/main_loop.rs`, `index.rs`, `documents.rs`
- Modify (mirror): `extension/src/protocol.ts`, `extension/src/server/messages.ts`
- Test: `crates/clippings-core/src/server/tests.rs`, `crates/clippings/tests/lsp.rs`, `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Consumes: Task 4's state, Task 2's `redact_home`.
- Produces (Rust), all `#[serde(rename_all = "camelCase")]` in `scan_diagnostics.rs`:

```rust
pub struct ScanDiagnostics {
    pub version: String, pub protocol_version: u32, pub instance: String, pub pid: u32,
    pub os: String, pub arch: String, pub threads: usize, pub uptime_ms: u64,
    pub roots: RootsInfo, pub watcher: WatcherInfo, pub settings: Settings,
    pub state: StateInfo, pub index: IndexCounts, pub scan: Scans, pub timings: Timings, pub errors: Vec<ErrorEntry>,
}
pub struct RootsInfo { pub workspace_folders: Vec<String>, pub tree_roots: Vec<String>, pub scan_roots: Vec<String>, pub walked_roots: Vec<String>, pub from_root_folder: bool }
#[serde(rename_all = "lowercase")] pub enum WatcherKind { Client, Notify, None }
pub struct WatcherInfo { pub kind: WatcherKind, pub registered: bool }
pub struct StateInfo { pub scanning: bool, pub interrupted: bool, pub needs_scan: bool, pub error: Option<String>, pub warnings: Vec<String> }
pub struct IndexCounts { pub disk_files: usize, pub disk_todos: usize, pub open_documents: usize, pub admitted_documents: usize, pub visible_todos: usize }
pub struct Scans { pub current: Option<ScanRecord>, pub last: Option<ScanRecord>, pub completed_scans: u64 }
pub struct Timings { pub last_view_build_ms: Option<u64>, pub last_walk_ms: Option<u64> }

// protocol.rs
pub mod method { pub const SCAN_DIAGNOSTICS: &str = "clippings/scanDiagnostics"; }
pub type ScanDiagnosticsResult = crate::scan_diagnostics::ScanDiagnostics;

// index.rs / documents.rs
impl Index { pub fn disk_counts(&self) -> (usize, usize); }           // (files with todos, todos)
impl Documents { pub fn counts(&self) -> (usize, usize); }            // (open, admitted)

// server/mod.rs
pub fn handle_request(&mut self, r: Request, now: Instant) -> Response;   // every caller passes `now`
started: Option<Instant>,          // set by `start(now)`
last_view_build_ms: Option<u64>,   // set by `rebuild_view`, measured with its own Instant
```

- Produces (TypeScript): `Method.scanDiagnostics = 'clippings/scanDiagnostics'`; interfaces `ScanDiagnosticsResult`, `ScanDiagnosticsRoots`, `ScanDiagnosticsWatcher`, `ScanDiagnosticsState`, `ScanDiagnosticsIndex`, `ScanDiagnosticsScans`, `ScanDiagnosticsTimings`, `ScanDiagnosticsError`, `ScanRecord` with the camelCase fields above (`outcome?: ScanOutcome`, `Option` as `T | null`); types `ScanTrigger`, `ScanOutcome`, `ErrorSource`, `WatcherKind` as string unions; `messages.ts` `export const ScanDiagnostics = new RequestType<Record<string, never>, ScanDiagnosticsResult, void>(Method.scanDiagnostics);`.

- [ ] **Step 1: Write the failing scheduler tests.** Helper `scan_diagnostics(s: &mut Server, now: Instant) -> Value` sends the request and unwraps the result. Add `server_env(root, settings, fs, env: Env)`; `server` calls it with `|_| None`.

```rust
#[test]
fn scan_diagnostics_for_a_scanned_fixture() {
    s.start(now);
    s.handle_work(next_walk(&s), now + ms(40));
    s.tick(now + ms(40) + VIEW_DELAY);
    let d = scan_diagnostics(&mut s, now + Duration::from_secs(81));
    let mut keys: Vec<_> = d.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["arch", "errors", "index", "instance", "os", "pid", "protocolVersion", "roots", "scan",
                      "settings", "state", "threads", "timings", "uptimeMs", "version", "watcher"]);
    assert_eq!(d["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!((&d["protocolVersion"], &d["pid"], &d["uptimeMs"]), (&json!(2), &json!(std::process::id()), &json!(81000)));
    assert_eq!((&d["os"], &d["arch"]), (&json!(std::env::consts::OS), &json!(std::env::consts::ARCH)));
    assert!(d["threads"].as_u64().unwrap() >= 1);
    let r = root.to_string_lossy();
    assert_eq!(d["roots"], json!({ "workspaceFolders": [r], "treeRoots": [r], "scanRoots": [r], "walkedRoots": [r], "fromRootFolder": false }));
    assert_eq!(d["watcher"], json!({ "kind": "notify", "registered": true }));
    assert_eq!(d["state"], json!({ "scanning": false, "interrupted": false, "needsScan": false, "error": null, "warnings": [] }));
    assert_eq!(d["index"], json!({ "diskFiles": 2, "diskTodos": 2, "openDocuments": 0, "admittedDocuments": 0, "visibleTodos": 2 }));
    assert_eq!(d["scan"]["current"], Value::Null);
    assert_eq!((&d["scan"]["last"]["trigger"], &d["scan"]["last"]["outcome"], &d["scan"]["last"]["filesScanned"]), (&json!("startup"), &json!("completed"), &json!(2)));
    assert_eq!(d["scan"]["completedScans"], 1);
    assert!(d["timings"]["lastWalkMs"].is_u64() && d["timings"]["lastViewBuildMs"].is_u64());
    assert_eq!(d["errors"], json!([]));
    assert_eq!(d["settings"]["general"]["showScanningProgress"], "status bar");
}

#[test]
fn scan_diagnostics_with_client_watchers() {
    // initialize params with dynamicRegistration true, as `switching_the_scan_mode_re_registers_watchers` builds them
    assert_eq!(d["watcher"], json!({ "kind": "client", "registered": true }));
}

#[test]
fn scan_diagnostics_without_a_startup_scan() {
    // { "tree": { "scanAtStartup": false } }
    assert_eq!(d["state"]["needsScan"], true);
    assert_eq!((&d["scan"]["current"], &d["scan"]["last"], &d["scan"]["completedScans"]), (&Value::Null, &Value::Null, &json!(0)));
    assert_eq!(d["index"]["diskFiles"], 0);
}

#[test]
fn scan_diagnostics_with_an_invalid_regex() {
    // { "regex": { "regex": "(unclosed" } }
    assert!(d["state"]["error"].as_str().unwrap().contains("(unclosed"));
    assert_eq!(d["errors"][0]["source"], "configuration");
    assert_eq!(d["settings"]["regex"]["regex"], "(unclosed");
}

#[test]
fn scan_diagnostics_during_a_scan_have_a_live_current_record() {
    s.full_rescan(ScanTrigger::Refresh, now);
    let d = scan_diagnostics(&mut s, now + ms(70));
    assert_eq!((&d["state"]["scanning"], &d["scan"]["current"]["durationMs"], &d["scan"]["current"]["trigger"]), (&json!(true), &json!(70), &json!("refresh")));
    assert!(d["scan"]["current"].get("outcome").is_none());
}

#[test]
fn scan_diagnostics_show_the_home_directory_as_a_tilde() {
    // env HOME = root.parent(); settings { "general": { "exportPath": "<home>/out.txt" } }
    let name = root.file_name().unwrap().to_string_lossy();
    // The root keeps the platform's separator (`~\name` on Windows, where CI also runs).
    assert_eq!(d["roots"]["walkedRoots"], json!([format!("~{}{name}", std::path::MAIN_SEPARATOR)]));
    // Build the setting as `format!("{}/out.txt", home.display())`: the text after the home is ours, so `/` holds everywhere.
    assert_eq!(d["settings"]["general"]["exportPath"], "~/out.txt");
}
```

- [ ] **Step 2: Extend the stdio test.** In `crates/clippings/tests/lsp.rs`, `lsp_over_stdio_initializes_scans_and_shuts_down` sends request id 4, `clippings/scanDiagnostics` with `{}`, after the children request and before `shutdown`, reads until the response with that id, and asserts:

```rust
assert_eq!(d["protocolVersion"], 2);
assert_eq!(d["scan"]["last"]["outcome"], "completed");
assert_eq!(d["roots"]["walkedRoots"].as_array().unwrap().len(), 1);
```

- [ ] **Step 3: Write the failing mirror test** in `protocol.test.ts`, after the children test so the scan has finished:

```ts
const scanDiagnosticsFields = {
  version: 1, protocolVersion: 1, instance: 1, pid: 1, os: 1, arch: 1, threads: 1, uptimeMs: 1, roots: 1, watcher: 1,
  settings: 1, state: 1, index: 1, scan: 1, timings: 1, errors: 1,
} satisfies Record<keyof ScanDiagnosticsResult, 1>;
const scanRecordFields = {
  generation: 1, trigger: 1, startedAt: 1, durationMs: 1, outcome: 1, filesScanned: 1, filesWithTodos: 1, todos: 1,
  filesSkipped: 1, errorCount: 1,
} satisfies Record<keyof ScanRecord, 1>;
const scanProgressFields = {
  generation: 1, filesScanned: 1, filesWithTodos: 1, currentFile: 1, elapsedMs: 1,
} satisfies Record<keyof ScanProgressParams, 1>;

it('scan diagnostics carry exactly the ScanDiagnosticsResult fields', async () => {
  const d = (await server.request(Method.scanDiagnostics, {})) as ScanDiagnosticsResult;
  assert.deepEqual(keys(d), keys(scanDiagnosticsFields));
  assert.ok(d.scan.last, 'a finished scan');
  assert.deepEqual(keys(d.scan.last), keys(scanRecordFields));
  assert.deepEqual(keys(d.roots), ['fromRootFolder', 'scanRoots', 'treeRoots', 'walkedRoots', 'workspaceFolders']);
  assert.deepEqual(keys(d.index), ['admittedDocuments', 'diskFiles', 'diskTodos', 'openDocuments', 'visibleTodos']);
  assert.equal(d.protocolVersion, PROTOCOL_VERSION);
  assert.equal(keys(scanProgressFields).length, 5); // the list itself is checked by the compiler
});
```

- [ ] **Step 4: Run them and see them fail**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: does not compile, `handle_request` takes one argument.

- [ ] **Step 5: Implement.**
  - `handle_request(r, now)`: a `method::SCAN_DIAGNOSTICS` arm builds `ScanDiagnostics`, serialises it, runs `redact_home` with `env("HOME").or_else(|| env("USERPROFILE"))` and answers. It reads no file and blocks on nothing. Update `main_loop.rs` (`Instant::now()`) and the existing test callers.
  - Field sources: `version` from `env!("CARGO_PKG_VERSION")`; `threads` from `available_parallelism` (4 on error, as the walker); `uptime_ms` from `now - started`, 0 before `start`; roots lossily converted; `state` as `send_status` computes `error` and `warnings`; `visible_todos` is the sum of `self.view.counts(&self.settings, |_| None, None)`; `scan.current` from `current_record(now)`.
  - Watcher: `Client` with `self.registered` when `dynamic_watchers`; else `Notify` with `true` when `self.notify` is `Some`; else `None` with `false`.
  - `rebuild_view` times `View::build` plus `delta` and stores whole milliseconds.

- [ ] **Step 6: Mirror in the extension** with the interfaces and the typed request named under Interfaces.

- [ ] **Step 7: Run the gates**

Run: the Rust gates, then `pnpm -C extension typecheck && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit`
Expected: PASS, 6 new Rust tests and 1 new mocha test.

- [ ] **Step 8: Commit**

```bash
git add crates extension/src
git commit -m "feat(server): answer clippings/scanDiagnostics with the scan state"
```

---

### Task 7: Progress text and the status bar view (pure)

**Files:**
- Create: `extension/src/status/progress.ts`
- Modify: `extension/src/status/presentation.ts`, `extension/src/config/clientSettings.ts`
- Test: `extension/src/test/unit/progress.test.ts` (new), `extension/src/test/unit/statusBar.test.ts`

**Interfaces:**
- Consumes: `ScanProgressMode`, `ScanProgressParams`, `StatusParams` from `protocol.ts`.
- Produces:

```ts
// status/progress.ts
export const NOTIFICATION_DELAY_MS = 500;
export interface ProgressSurfaces { statusBar: boolean; notification: boolean; tree: boolean }
export function progressSurfaces(mode: ScanProgressMode): ProgressSurfaces;
export interface ProgressText { count: string; path: string | null }
export function progressText(p: ScanProgressParams): ProgressText;      // count: '12,345 files' or '1 file'
export function progressMessage(p: ScanProgressParams): string;          // 'N files · PATH', or 'N files' without a path

// status/presentation.ts
export function statusBarView(status: StatusParams, progress?: ScanProgressParams, mode: ScanProgressMode = 'status bar'): StatusBarView;

// config/clientSettings.ts
export function scanProgressMode(settings: Settings): ScanProgressMode;  // 'status bar' for anything unknown
```

- [ ] **Step 1: Write the failing tests**

`progress.test.ts`:

```ts
const p = (filesScanned: number, currentFile: string | null): ScanProgressParams =>
  ({ generation: 1, filesScanned, filesWithTodos: 0, currentFile, elapsedMs: 600 });

it('maps each mode to its surfaces', () => {
  assert.deepEqual(progressSurfaces('none'), { statusBar: false, notification: false, tree: false });
  assert.deepEqual(progressSurfaces('status bar'), { statusBar: true, notification: false, tree: false });
  assert.deepEqual(progressSurfaces('notification'), { statusBar: false, notification: true, tree: false });
  assert.deepEqual(progressSurfaces('tree'), { statusBar: false, notification: false, tree: true });
  assert.deepEqual(progressSurfaces('all'), { statusBar: true, notification: true, tree: true });
});

it('formats the count with en-US grouping and a singular', () => {
  assert.deepEqual(progressText(p(12345, 'src/a.ts')), { count: '12,345 files', path: 'src/a.ts' });
  assert.deepEqual(progressText(p(1, null)), { count: '1 file', path: null });
  assert.equal(progressText(p(0, null)).count, '0 files');
});

it('joins the count and the path, or leaves the path out', () => {
  assert.equal(progressMessage(p(12345, 'src/a.ts')), '12,345 files · src/a.ts');
  assert.equal(progressMessage(p(1, null)), '1 file');
});

it('falls back to status bar for an unknown mode', () => {
  const settings = (value: unknown) => ({ general: { showScanningProgress: value } }) as unknown as Settings;
  assert.equal(scanProgressMode(settings('tree')), 'tree');
  for (const bad of ['bogus', undefined, 42, null]) assert.equal(scanProgressMode(settings(bad)), 'status bar');
});
```

`statusBar.test.ts`, with `scanning = { ...idle, scanning: true }` and `progress = p(12345, 'src/a.ts')`:

```ts
it('shows the count and the current file while scanning', () => {
  assert.deepEqual(statusBarView(scanning, progress, 'status bar'), {
    text: 'Clippings: Scanning... 12,345 files',
    tooltip: 'Scanning src/a.ts\nClick to interrupt scan',
    command: 'clippings.stopScan',
    visible: true,
  });
  assert.equal(statusBarView(scanning, p(7, null), 'all').tooltip, 'Click to interrupt scan');
});

it('keeps today’s text until the first progress message', () => {
  assert.equal(statusBarView(scanning, undefined, 'all').text, 'Clippings: Scanning...');
});

it('is not taken over in none, notification and tree', () => {
  for (const mode of ['none', 'notification', 'tree'] as const) {
    assert.deepEqual(statusBarView(scanning, progress, mode), { ...idle.statusBar, command: 'clippings.onStatusBarClicked' });
  }
});

it('shows an interrupted scan in every mode and ignores progress when idle', () => {
  assert.equal(statusBarView({ ...idle, interrupted: true }, undefined, 'none').text, 'Clippings: Scanning interrupted.');
  assert.deepEqual(statusBarView(idle, progress, 'all'), statusBarView(idle));
});
```

- [ ] **Step 2: Run them and see them fail**

Run: `pnpm -C extension build`
Expected: the build fails, `../../status/progress` not found.

- [ ] **Step 3: Implement the three functions and the new `statusBarView` parameters.** The four existing status bar tests must pass unchanged.

- [ ] **Step 4: Run the extension gates**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: PASS, 8 new tests.

- [ ] **Step 5: Commit**

```bash
git add extension/src/status extension/src/config/clientSettings.ts extension/src/test/unit
git commit -m "feat(extension): scan progress text and surfaces"
```

---

### Task 8: Progress on the three surfaces

**Files:**
- Create: `extension/src/status/progressNotification.ts`
- Modify: `extension/src/server/connection.ts`, `extension/src/status/controller.ts`, `extension/src/extension.ts`, `extension/src/testApi.ts`
- Test: `extension/src/test/integration/status.test.ts`

**Interfaces:**
- Consumes: Task 5's `m.ScanProgress`, Task 7's functions.
- Produces:

```ts
// server/connection.ts
readonly onScanProgress: vscode.Event<ScanProgressParams>;   // relayed like treeChanged, current session only
readonly onStopped: vscode.Event<void>;                      // the current session was retired or left the Running state

// status/progressNotification.ts
export class ProgressNotification {
  constructor(onCancel: () => void);
  /**
   * Opens the toast once `elapsedMs >= NOTIFICATION_DELAY_MS`, then keeps it and updates its message.
   * Does nothing while dismissed.
   */
  report(message: string, elapsedMs: number): void;
  /** What the toast's Cancel button runs: sets `dismissed`, calls `onCancel`, resolves the toast. */
  cancel(): void;
  /** Resolves the toast and clears `dismissed`. Called when the scan ends, the mode drops the notification, or the server stops. */
  close(): void;
  readonly open: boolean;
  /** The user cancelled during this scan. Stays set until `close()`. */
  readonly dismissed: boolean;
}

// status/controller.ts
export interface ShownProgress { progress: ScanProgressParams | undefined; mode: ScanProgressMode; notification: boolean; viewMessage: string | undefined }
class StatusController {
  constructor(view: vscode.TreeView<string>, prompts: Prompts, mode: ScanProgressMode);
  setMode(mode: ScanProgressMode): void;      // re-renders at once from the held status and progress
  progress(p: ScanProgressParams): void;
  clearProgress(): void;
  cancelNotification(): void;                 // ProgressNotification.cancel(), for the test hook
  readonly shownProgress: ShownProgress;
}

// testApi.ts, on ServerHooks
stop(): Promise<void>;                        // ServerConnection.stop(); Task 9 uses it too

// testApi.ts, on TestHooks
scanProgress(): ShownProgress;
/** Presses the notification's Cancel, as its cancellation token would. */
cancelScanNotification(): void;
/** Applies a fake scanning status and `p`; `undefined` re-applies the last real status. */
injectScanProgress(p: ScanProgressParams | undefined): void;
/** Calls `StatusController.progress(p)` and nothing else. */
deliverScanProgress(p: ScanProgressParams): void;
```

- [ ] **Step 1: Write the failing integration tests** in `status.test.ts`, with `p = { generation: 1, filesScanned: 12345, filesWithTodos: 3, currentFile: 'src/app.ts', elapsedMs: 600 }`, `shown = () => api.test.scanProgress()`, and every case ending in `finally { api.test.injectScanProgress(undefined); await setSetting('general.showScanningProgress', undefined); }`:

```ts
it('shows progress in the status bar by default', () => {
  api.test.injectScanProgress(p);
  assert.deepEqual(bar(), { text: 'Clippings: Scanning... 12,345 files', tooltip: 'Scanning src/app.ts\nClick to interrupt scan', command: 'clippings.stopScan', visible: true });
  assert.equal(shown().viewMessage, undefined);
  assert.equal(shown().notification, false);
});

it('shows a notification only once the scan has run for 500 ms', async () => {
  await setSetting('general.showScanningProgress', 'notification');
  api.test.injectScanProgress({ ...p, elapsedMs: 400 });
  assert.equal(shown().notification, false);
  api.test.injectScanProgress(p);
  assert.equal(shown().notification, true);
  assert.equal(bar()?.visible, false, 'the status bar is not taken over');
  api.test.injectScanProgress({ ...p, generation: 2, filesScanned: 1, elapsedMs: 100 });
  assert.equal(shown().notification, true, 'a scan that replaces a running one keeps the toast');
});

it('shows progress in the view message', async () => {
  await setSetting('general.showScanningProgress', 'tree');
  api.test.injectScanProgress(p);
  assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts');
  assert.equal(bar()?.visible, false);
  assert.equal(shown().notification, false);
});

it('shows all three, and nothing in none', async () => {
  await setSetting('general.showScanningProgress', 'all');
  api.test.injectScanProgress(p);
  assert.equal(bar()?.text, 'Clippings: Scanning... 12,345 files');
  assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts');
  assert.equal(shown().notification, true);
  await setSetting('general.showScanningProgress', 'none');
  assert.equal(bar()?.visible, false);
  assert.equal(api.test.tree.view.message, undefined);
  assert.equal(shown().notification, false);
  await setSetting('general.showScanningProgress', 'tree');
  assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts', 're-rendered from the held progress');
});

it('clears every surface when the scan ends', async () => {
  await setSetting('general.showScanningProgress', 'all');
  api.test.injectScanProgress(p);
  api.test.injectScanProgress(undefined);
  assert.equal(bar()?.visible, false);
  assert.equal(api.test.tree.view.message, undefined);
  assert.deepEqual([shown().progress, shown().notification], [undefined, false]);
});

it('drops progress that arrives while no scan is running', async () => {
  await setSetting('general.showScanningProgress', 'all');
  // The server is idle, so this is a message that outlived its scan.
  api.test.deliverScanProgress(p);
  assert.equal(shown().progress, undefined);
  assert.equal(api.test.tree.view.message, undefined);
});

it('drops progress from an older scan generation', async () => {
  api.test.injectScanProgress({ ...p, generation: 5 });
  api.test.deliverScanProgress({ ...p, generation: 4, filesScanned: 1 });
  assert.equal(shown().progress?.filesScanned, 12345);
});

it('keeps a cancelled notification closed until the scan ends', async () => {
  await setSetting('general.showScanningProgress', 'notification');
  api.test.injectScanProgress(p);
  assert.equal(shown().notification, true);
  api.test.cancelScanNotification();
  assert.equal(shown().notification, false);
  // The walk has not noticed the stop yet, so progress keeps coming.
  api.test.deliverScanProgress({ ...p, filesScanned: 12400, elapsedMs: 700 });
  assert.equal(shown().progress?.filesScanned, 12400, 'the message itself is still applied');
  assert.equal(shown().notification, false, 'the toast does not come back');
  // The scan ends, and the next one may show a toast again.
  api.test.injectScanProgress(undefined);
  api.test.injectScanProgress({ ...p, generation: 2 });
  assert.equal(shown().notification, true);
});

it('clears every surface when the server stops mid-scan', async () => {
  await setSetting('general.showScanningProgress', 'all');
  api.test.injectScanProgress(p);
  assert.equal(shown().notification, true);
  try {
    await api.test.server.stop();
    // No server is running, so no `clippings/status` can have done this:
    // only `onStopped` and `clearProgress()` can.
    assert.equal(api.test.server.running, false);
    assert.deepEqual([shown().progress, shown().notification, api.test.tree.view.message], [undefined, false, undefined]);
  } finally {
    await vscode.commands.executeCommand('clippings.restartServer');
    await whenIdle(api);
  }
  assert.deepEqual([shown().progress, shown().notification, api.test.tree.view.message], [undefined, false, undefined]);
});
```

  `injectScanProgress` fakes a whole scan because the fixture scan ends before the first 100 ms tick. `deliverScanProgress` delivers one message exactly as the connection would. `cancelScanNotification` also runs `clippings.stopScan`, which an idle server ignores.

  The stop test must fail when `server.onStopped` is not wired to `clearProgress()`. Check that once by commenting the subscription out after Step 3, then restore it.

- [ ] **Step 2: Run them and see them fail**

Run: `pnpm -C extension typecheck`
Expected: FAIL, `scanProgress` does not exist on `TestHooks`.

- [ ] **Step 3: Implement.**
  - `connection.ts`: `scanProgress` and `stopped` emitters. Relay `m.ScanProgress` with the existing `relay`. Fire `stopped` in `retire` when the session being retired is the current one, and in `onDidChangeState` when the current session leaves `State.Running`.
  - `ProgressNotification`: holds the resolver of one `vscode.window.withProgress({ location: ProgressLocation.Notification, title: 'Clippings: Scanning', cancellable: true }, ...)` promise and its `progress` reporter. `report` returns at once while `dismissed` is set; otherwise it opens the toast when due and sends `{ message }` with no increment. The token's `onCancellationRequested` calls `cancel()`, which sets `dismissed`, calls `onCancel` and resolves the promise. `close` resolves the promise and clears `dismissed`. No timer.
  - `StatusController`: keeps the last status, the latest progress and the mode. `update(status)` clears progress when `status.scanning` is false. `progress(p)` drops a message when the last status is not scanning or `p.generation` is lower than the held one. One private `render()` sets the status bar item from `statusBarView(status, progress, mode)`, sets `view.message` to `Scanning... ${progressMessage(p)}` when scanning with the tree surface and progress, else to today's `NEEDS_SCAN_MESSAGE` rule, and drives the notification: `report` when scanning with the notification surface and progress, else `close`. So a cancelled toast stays shut while the same scan keeps reporting, and `close` re-arms it when the scan ends, the mode drops the notification surface or the server stops. Its `onCancel` runs `vscode.commands.executeCommand('clippings.stopScan')`. `shownProgress.notification` is the helper's `open`.
  - `extension.ts`: construct the controller with `scanProgressMode(sync.current)`; `sync.onPush(() => statusController.setMode(scanProgressMode(sync.current)))`; subscribe `server.onScanProgress((p) => statusController.progress(p))`; call `statusController.clearProgress()` from the existing `server.onRunning` handler and from `server.onStopped`; add the four hooks (`scanProgress`, `injectScanProgress`, `deliverScanProgress`, `cancelScanNotification`) and `stop: () => server.stop()` on the server hooks. `injectScanProgress(p)` calls `statusController.update({ ...lastStatus, scanning: true, interrupted: false })` then `progress(p)`; with `undefined` it calls `statusController.update(lastStatus)`.

- [ ] **Step 4: Run the extension gates**

Run: `pnpm -C extension typecheck && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit && pnpm -C extension test:integration`
Expected: PASS. The existing case `is hidden in the default none mode and shows scanning during a scan` passes unchanged.

- [ ] **Step 5: Commit**

```bash
git add extension/src
git commit -m "feat(extension): show scan progress in the status bar, a notification and the view"
```

---

### Task 9: The Export Scan Diagnostics command

**Files:**
- Create: `extension/src/scanDiagnostics/snapshot.ts` (pure), `extension/src/server/settle.ts` (pure), `extension/src/commands/scanDiagnostics.ts` (the command)
- Modify: `extension/package.json`, `extension/src/server/connection.ts`, `extension/src/server/crashHistory.ts`, `extension/src/export/documents.ts`, `extension/src/extension.ts`
- Test: `extension/src/test/unit/scanDiagnostics.test.ts` (new), `crashHistory.test.ts`, `manifest.test.ts`, `extension/src/test/integration/scanDiagnostics.test.ts` (new), `commands.test.ts`

**Interfaces:**
- Consumes: Task 6's `m.ScanDiagnostics` and `ScanDiagnosticsResult`, `ExportDocuments`, `exportUri`, `buttons`, `statusBarClickBehaviour`, `scanProgressMode`, Task 8's `api.test.server.stop()`.
- Module rule (Global Constraints, "Unit tests import no `vscode`"): `scanDiagnostics/snapshot.ts` and `server/settle.ts` import no `vscode`, no `vscode-languageclient` and no module that does. They may import `config/clientSettings.ts` and `protocol.ts`, which are already free of it, and they take `CandidateSource` and anything else they need from `vscode`-importing modules with `import type` only. `scanDiagnostics.test.ts` imports from these two modules and from nowhere else in `src/` except `protocol.ts` and `config/clientSettings.ts`. Before Step 4 is done, check: `grep -n "from 'vscode\|languageclient" extension/src/scanDiagnostics/snapshot.ts extension/src/server/settle.ts` prints nothing.
- Produces:

```ts
// server/crashHistory.ts
count(now: number): number;                    // crashes inside CRASH_WINDOW_MS

// server/settle.ts (pure)
export function settleWithin<T>(work: Promise<T>, timeoutMs: number): Promise<T | 'timeout'>;

// server/connection.ts
get processInfo(): ServerProcessInfo;          // the type comes from scanDiagnostics/snapshot.ts by `import type`
/** The result, or why there is none: 'not running', 'timed out after 2000 ms', 'request failed: <message>'. */
scanDiagnostics(timeoutMs: number): Promise<ScanDiagnosticsResult | string>;

// scanDiagnostics/snapshot.ts (pure)
export const SCAN_DIAGNOSTICS_TIMEOUT_MS = 2000;
export interface ServerProcessInfo {
  running: boolean; pid: number | null;
  binary: { source: CandidateSource; path: string; version: string; target: string } | null;   // `import type { CandidateSource }`
  recentCrashes: number; lastStartError: string | null;
}
export interface ClientFacts { showScanningProgress: ScanProgressMode; statusBarClickBehaviour: ClickBehaviour; buttons: Buttons; scopes: number; serverPathSet: boolean; serverLogLevel: string; traceServer: string }
export function clientFacts(settings: Settings, server: { path: string; logLevel: string; trace: string }): ClientFacts;
export interface ExtensionFacts { version: string; protocolVersion: number; vscodeVersion: string; platform: string; arch: string; remoteName: string | null; workspaceTrusted: boolean; workspaceFolders: number; clientSettings: ClientFacts }
export interface Snapshot { schemaVersion: 1; generatedAt: string; extension: ExtensionFacts; serverProcess: ServerProcessInfo; server: ScanDiagnosticsResult | null; serverUnavailable: string | null }
export function buildSnapshot(parts: { now: Date; extension: ExtensionFacts; serverProcess: ServerProcessInfo; server: ScanDiagnosticsResult | string; home: string }): Snapshot;
export function snapshotName(now: Date): string;      // local time
export function homeRelative(text: string, home: string): string;   // Task 2's rule

// commands/scanDiagnostics.ts (imports vscode; no unit test imports it)
export function registerScanDiagnostics(deps: { server: ServerConnection; documents: ExportDocuments; settings: () => Settings; version: string }): vscode.Disposable[];

// export/documents.ts
export function registerExport(server: ServerConnection, documents: ExportDocuments): vscode.Disposable[];
```

- [ ] **Step 1: Write the failing unit tests**

`scanDiagnostics.test.ts` imports `buildSnapshot`, `snapshotName`, `homeRelative`, `clientFacts` and the types from `../../scanDiagnostics/snapshot`, and `settleWithin` from `../../server/settle`. With `extension`, `serverProcess` and `server` fixtures of the right types, `serverProcess.binary.path = '/Users/g/.vscode/extensions/x/bin/clippings'` and `serverProcess.lastStartError = 'spawn /Users/g/bin/clippings ENOENT'`:

```ts
it('builds the snapshot around a server answer', () => {
  const s = buildSnapshot({ now: new Date(Date.UTC(2026, 11, 25, 10, 15, 30, 400)), extension, serverProcess, server, home: '/Users/g' });
  assert.deepEqual(Object.keys(s), ['schemaVersion', 'generatedAt', 'extension', 'serverProcess', 'server', 'serverUnavailable']);
  assert.equal(s.schemaVersion, 1);
  assert.equal(s.generatedAt, '2026-12-25T10:15:30Z');
  assert.deepEqual(s.server, server);
  assert.equal(s.serverUnavailable, null);
});

it('still builds one when the server cannot answer', () => {
  const s = buildSnapshot({ now: new Date(), extension, serverProcess, server: 'timed out after 2000 ms', home: '/Users/g' });
  assert.equal(s.server, null);
  assert.equal(s.serverUnavailable, 'timed out after 2000 ms');
});

it('replaces the home directory in every string', () => {
  const s = buildSnapshot({ now: new Date(), extension, serverProcess, server, home: '/Users/g' });
  assert.equal(s.serverProcess.binary?.path, '~/.vscode/extensions/x/bin/clippings');
  assert.equal(s.serverProcess.lastStartError, 'spawn ~/bin/clippings ENOENT');
  assert.equal(homeRelative('/Users/gina/x', '/Users/g'), '/Users/gina/x');
  assert.equal(homeRelative('c:\\Users\\g\\src', 'C:\\Users\\g'), '~\\src');
  assert.equal(homeRelative('/Users/g/x', ''), '/Users/g/x');
});

it('names the document by local date and time', () => {
  assert.equal(snapshotName(new Date(2026, 11, 25, 10, 15, 30)), 'clippings-scan-diagnostics-20261225-101530.json');
  assert.equal(snapshotName(new Date(2027, 0, 5, 3, 4, 9)), 'clippings-scan-diagnostics-20270105-030409.json');
});

it('summarises the client-only settings without their values', () => {
  const settings = { general: { showScanningProgress: 'all' }, filtering: { scopes: [{}, {}] }, tree: {} } as unknown as Settings;
  const facts = clientFacts(settings, { path: '  ', logLevel: 'debug', trace: 'off' });
  assert.deepEqual(facts, { showScanningProgress: 'all', statusBarClickBehaviour: 'reveal', buttons: DEFAULT_BUTTONS, scopes: 2, serverPathSet: false, serverLogLevel: 'debug', traceServer: 'off' });
  assert.equal(clientFacts(settings, { path: '/opt/clippings', logLevel: 'info', trace: 'off' }).serverPathSet, true);
});

it('settleWithin gives up after the timeout and swallows a late failure', async () => {
  let fail: (e: Error) => void = () => undefined;
  const late = new Promise<number>((_, reject) => (fail = reject));
  assert.equal(await settleWithin(late, 20), 'timeout');
  fail(new Error('late'));                       // must not become an unhandled rejection
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(await settleWithin(Promise.resolve(7), 1000), 7);
  await assert.rejects(settleWithin(Promise.reject(new Error('boom')), 1000), /boom/);
});
```

`crashHistory.test.ts`:

```ts
it('counts the crashes inside the window', () => {
  const h = new CrashHistory();
  h.record(0); h.record(1000);
  assert.equal(h.count(1000), 2);
  assert.equal(h.count(CRASH_WINDOW_MS + 500), 1);
  h.clear();
  assert.equal(h.count(1000), 0);
});
```

`manifest.test.ts`: the commands test becomes `declares 38 commands in the Clippings category` with both `37` literals changed to `38`, and add:

```ts
it('declares Export Scan Diagnostics for the palette only', () => {
  const c = manifest.contributes.commands.find((x) => x.command === 'clippings.exportScanDiagnostics') as (Command & { icon?: string }) | undefined;
  assert.deepEqual(c, { command: 'clippings.exportScanDiagnostics', title: 'Export Scan Diagnostics', category: 'Clippings', icon: '$(output)' });
  for (const [menu, items] of Object.entries(manifest.contributes.menus)) {
    assert.ok(!items.some((i) => i.command === 'clippings.exportScanDiagnostics'), menu);
  }
});
```

- [ ] **Step 2: Write the failing integration tests.** New `extension/src/test/integration/scanDiagnostics.test.ts`, with the same `before` and `afterEach` as `export.test.ts`:

```ts
async function exported(): Promise<{ document: vscode.TextDocument; snapshot: Snapshot }> {
  await vscode.commands.executeCommand('clippings.exportScanDiagnostics');
  const document = vscode.window.activeTextEditor?.document;
  assert.ok(document, 'a diagnostics editor');
  return { document, snapshot: JSON.parse(document.getText()) as Snapshot };
}

it('opens a JSON snapshot of the scan state', async () => {
  const { document, snapshot } = await exported();
  assert.equal(document.uri.scheme, 'clippings-export');
  assert.match(document.uri.path, /^\/clippings-scan-diagnostics-\d{8}-\d{6}\.json$/);
  assert.equal(document.languageId, 'json');
  assert.ok(document.getText().startsWith('{\n  "schemaVersion": 1,'), 'two-space indentation');
  assert.equal(snapshot.serverUnavailable, null);
  assert.equal(snapshot.extension.version, api.version);
  assert.equal(snapshot.extension.clientSettings.showScanningProgress, 'status bar');
  assert.deepEqual([snapshot.serverProcess.running, snapshot.serverProcess.pid], [true, api.test.server.pid]);
  const walked = snapshot.server?.roots.walkedRoots ?? [];
  assert.equal(walked.length, 1);
  assert.ok(walked[0]?.replaceAll('\\', '/').endsWith(`/${basename(workspacePath())}`), walked[0]);
  assert.equal(snapshot.server?.scan.last?.outcome, 'completed');
});

it('still opens a document when the server is stopped', async () => {
  await api.test.server.stop();
  try {
    const { snapshot } = await exported();
    assert.equal(snapshot.server, null);
    assert.equal(snapshot.serverUnavailable, 'not running');
    assert.deepEqual([snapshot.serverProcess.running, snapshot.serverProcess.pid], [false, null]);
  } finally {
    await vscode.commands.executeCommand('clippings.restartServer');
    await whenIdle(api);
  }
});
```

In `commands.test.ts`: the title and literal become `38`, and `await run('clippings.exportScanDiagnostics');` goes before `await run('clippings.resetCache');`.

- [ ] **Step 3: Run them and see them fail**

Run: `pnpm -C extension build`
Expected: the build fails, `../../scanDiagnostics/snapshot` not found.

- [ ] **Step 4: Implement.**
  - `package.json`: the command entry after `clippings.showLog`. No menu entry, no keybinding, no when-clause.
  - `connection.ts`: keep the `Resolved` from `locateServer` in a field. Set `lastStartError` in `startFailed`, in the `startOnce` catch blocks and on a resolution error; clear it in `onClientRunning`. `processInfo` reads those, `this.running`, `this.pid ?? null` and `this.crashes.count(Date.now())`. `scanDiagnostics` returns `'not running'` without a running session, otherwise races `untilRetired(session, sendRequest(m.ScanDiagnostics, {}))` through `settleWithin` and maps `'timeout'` and a rejection to the two reason strings.
  - `server/settle.ts`: `settleWithin` clears its timer and attaches a no-op `catch` to `work`. It imports nothing.
  - `scanDiagnostics/snapshot.ts`: `buildSnapshot` assembles the object in the key order of spec 2.4, formats `generatedAt` as UTC whole seconds, and applies `homeRelative` to every string value of the whole snapshot (object keys excluded). `clientFacts`, `snapshotName`, `homeRelative`, the types and `SCAN_DIAGNOSTICS_TIMEOUT_MS` live here too.
  - `commands/scanDiagnostics.ts`: only `registerScanDiagnostics`. The command reads `vscode.version`, `process.platform`, `process.arch`, `vscode.env.remoteName ?? null`, `vscode.workspace.isTrusted`, the folder count, `clippings.server.path`, `clippings.server.logLevel` and `clippings.trace.server`; calls `server.scanDiagnostics(SCAN_DIAGNOSTICS_TIMEOUT_MS)`; and opens `exportUri('/' + snapshotName(new Date()))` with `JSON.stringify(snapshot, null, 2)` through `documents.set`, then `showTextDocument(document, { preview: true })`. It catches nothing else: every input has a fallback, so it never fails.
  - `extension.ts`: create one `ExportDocuments`, pass it to `registerExport` and `registerScanDiagnostics`. `registerExport` keeps registering the provider and the close handler. The `stop` server hook the integration test uses was added in Task 8.

- [ ] **Step 5: Run the extension gates**

Run: `pnpm -C extension typecheck && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit && pnpm -C extension test:integration`
Expected: PASS. `export.test.ts` passes unchanged. If `test:unit` fails with `Cannot find module 'vscode'`, a pure module picked up a runtime import: run the `grep` under Interfaces.

- [ ] **Step 6: Commit**

```bash
git add extension
git commit -m "feat(extension): Export Scan Diagnostics command"
```

---

### Task 10: Documentation and the performance gate

**Files:**
- Modify: `README.md`, `extension/README.md` (identical changes), `scripts/memprofile.py` (`first-tree --progress`)
- Create: `docs/benchmarks/2026-12-scan-progress.md`

**Interfaces:**
- Consumes: the finished feature. Produces nothing for other tasks.

- [ ] **Step 1: Edit both README files identically.**
  - Features, after the **File watching** bullet: `- **Scan progress**: during a long scan the status bar, a notification or the view shows how many files have been scanned and which file the scan is on (`clippings.general.showScanningProgress`).`
  - Settings table, after the `clippings.general.statusBar` row: `` | `clippings.general.showScanningProgress` | `status bar` | where scan progress shows: `none`, `status bar`, `notification`, `tree` or `all` | ``
  - Troubleshooting, a second paragraph: `Run **Clippings: Export Scan Diagnostics** to open a JSON snapshot of the scan state: roots, the settings in effect, counts, timings and recent errors. Attach it to a bug report. It works when the server is not running, and nothing is sent anywhere. Paths under your home directory are shown with `~`, and the rest is not redacted, so read it before you share it.`

- [ ] **Step 2: Check the copies match**

Run: `cmp README.md extension/README.md`
Expected: no output, exit code 0.

- [ ] **Step 3: Give `memprofile.py first-tree` a progress flag.** In `scripts/memprofile.py`: `start_server` gains a last parameter `progress: Optional[str] = None` and, when it is set, adds `settings["general"]["showScanningProgress"] = progress` before `initialize`. The `first-tree` subparser gains `f.add_argument("--progress", choices=["none", "status bar", "notification", "tree", "all"])`, and `first_tree_only` passes `args.progress` on. With no flag the key is not sent, so every other subcommand and the baseline's copy of the script behave as before.

Run: `python3 scripts/memprofile.py first-tree --help`
Expected: the usage text lists `--progress {none,status bar,notification,tree,all}`.

- [ ] **Step 4: Measure scan throughput before and after.** Two measurements, because they cover different code:
  - **CLI.** `clippings scan` runs `walk_and_scan`, which pays the per-file cost (one relaxed load, one or more relaxed adds) but is never sampled.
  - **Server.** `memprofile.py first-tree` starts `clippings lsp` and times the first full scan. Only this path has the 100 ms timer, the `want_current` handshake, the path clone per sample and the `clippings/scanProgress` messages. Spec section 6 asks for it with progress `none` and with `all`.

  Set up. The baseline is the commit recorded before Task 1 (Global Constraints, "Base commit"), not `main`:

```bash
SCRATCH=$(mktemp -d)
BASE=$(cat "$(git rev-parse --git-dir)/scan-progress-base")
git merge-base --is-ancestor "$BASE" HEAD && [ "$BASE" != "$(git rev-parse HEAD)" ] || echo "STOP: bad base commit"
git worktree add --detach "$SCRATCH/baseline" "$BASE"
cargo build --release --locked --manifest-path "$SCRATCH/baseline/Cargo.toml" -p clippings
cargo build --release --locked -p clippings
python3 scripts/memprofile.py generate "$SCRATCH/syn/a" files100k
python3 scripts/memprofile.py generate "$SCRATCH/syn/b" files100k
OLD="$SCRATCH/baseline"
median() { for i in $(seq 11); do /usr/bin/time -p "$@" >/dev/null 2>>"$SCRATCH/t"; done; awk '/^real/{print $2}' "$SCRATCH/t" | sort -n | sed -n 6p; : >"$SCRATCH/t"; }
# Median first-tree time in ms from a memprofile JSON file.
tree_ms() { python3 -c 'import json,statistics,sys; print(round(statistics.median(r["first_tree_ms"] for r in json.load(open(sys.argv[1]))["first_tree"][0]["runs"])))' "$1"; }
```

  If the base file is missing, stop and ask the owner which commit the work started from. Do not fall back to `main`.

  CLI, three rounds, alternating the two builds inside each round:

```bash
median "$OLD/target/release/clippings" scan --json "$SCRATCH/syn"
median target/release/clippings scan --json "$SCRATCH/syn"
```

  Server, three rounds, alternating the three configurations inside each round. The baseline runs its own copy of the script, which starts its own binary and speaks protocol version 1:

```bash
python3 "$OLD/scripts/memprofile.py" --json "$SCRATCH/old.json" first-tree --runs 5 "$SCRATCH/syn" && tree_ms "$SCRATCH/old.json"
python3 scripts/memprofile.py --json "$SCRATCH/none.json" first-tree --runs 5 --progress none "$SCRATCH/syn" && tree_ms "$SCRATCH/none.json"
python3 scripts/memprofile.py --json "$SCRATCH/all.json" first-tree --runs 5 --progress all "$SCRATCH/syn" && tree_ms "$SCRATCH/all.json"
```

  If `~/tilli/tilliX` exists, repeat the CLI pair with the tilliX full arguments recorded in `docs/benchmarks/2026-09-core.md` and the server triple with `~/tilli/tilliX` as the root, and run the smoke test on each build with that build's own script, since the script has no option for the binary: `python3 "$OLD/scripts/smoke-tillix.py"` for the baseline and `python3 scripts/smoke-tillix.py` for the new build. Record both first-tree times.

  Only when every measurement is taken:

```bash
git worktree remove --force "$SCRATCH/baseline"
```

  **The gate.** Each configuration gives three medians. Take the middle one as its figure, and the baseline's lowest and highest as its spread. A new figure passes when it is no more than 3% above the baseline's figure, or no higher than the top of the baseline's spread, whichever allows more. (`/usr/bin/time -p` resolves 10 ms, and the first-tree time includes a fixed 300 ms wait, so a tighter rule fails equal builds.) All of these must pass on every set: CLI new against CLI baseline, server `none` against server baseline, server `all` against server baseline. The 1.25 times ripgrep figure in `docs/benchmarks/2026-09-core.md` must still hold for the CLI.

- [ ] **Step 5: If the gate fails,** make `walk_and_scan_observed`'s workers count in thread-local `u64`s and flush to the shared counters every 64 files and when the worker closure is dropped, rerun Task 3's and Task 5's tests, and measure again. If only the server `all` figure fails, look first at `start_file`: it must do one relaxed load per file and nothing else (Task 3). Skip this step when the gate passes.

- [ ] **Step 6: Record the result** in `docs/benchmarks/2026-12-scan-progress.md`: the machine, the base commit, the file count of each set (`rg --files ... | wc -l`), the commands above, every median for the CLI and for the server with baseline, `none` and `all`, the gate's arithmetic, and one sentence stating pass or fail against spec section 6. Follow the layout of `docs/benchmarks/2026-09-core.md`.

- [ ] **Step 7: Run the whole suite once**

Run: `INSTA_UPDATE=no cargo test --all --locked && pnpm -C extension test && cmp README.md extension/README.md`
Expected: all pass, `cmp` prints nothing.

- [ ] **Step 8: Commit**

```bash
git add README.md extension/README.md scripts/memprofile.py docs/benchmarks/2026-12-scan-progress.md
git commit -m "docs: scan progress, Export Scan Diagnostics and the throughput check"
```
