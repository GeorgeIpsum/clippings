# Server Threads Setting Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `clippings.server.threads`, a cap on the worker threads a full workspace scan uses, and the same cap as `--threads` on `clippings scan` and `clippings watch`.

**Architecture:** The cap travels as `CoreConfig.threads` (0 means all cores), so no function signature changes. The walker is the one place that turns it into a worker count. In the server the raw setting value is kept as JSON and read by one function that returns a cap and an optional warning, so a bad value never makes the whole configuration unreadable. A change of the setting only recomputes the status; the next full scan picks the new number up.

**Tech Stack:** Rust (`ignore` 0.4 parallel walker, serde, clap 4.6 derive, tracing), TypeScript (strict, mocha unit tests in plain Node, `@vscode/test-cli` integration tests), pnpm 10.27.0. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-25-server-threads-design.md` ("the spec"). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` ("the main spec"), sections 5.3, 6.3, 7.2, 10.3 and 13. Read the spec in full before any task.

## Global Constraints

- **No step launches VS Code on this machine.** Do not run `pnpm -C extension test`, `test:integration` or `test:pathforms` locally. The integration suites run on CI, in the `extension` job of `.github/workflows/ci.yml`, after the branch is pushed. That workflow starts only for a pull request or a push to `main`, so a pushed branch needs an open pull request. Pushing and opening one is the call of the person running the epic.
- **Default unchanged.** With the setting at `0` and no flag, a scan uses `std::thread::available_parallelism()` workers (4 if the platform cannot say), as today. The scan goldens are not regenerated.
- **Never pass 0 to `WalkBuilder::threads`.** The `ignore` crate reads 0 as "all cores, at most 12".
- **Exact values.** Setting `clippings.server.threads`: type `integer`, default `0`, `minimum: 0`, no maximum, scope `machine`. Flag `--threads <N>`, default 0.
- **Exact texts.** Warning: `Invalid clippings.server.threads (<value>): expected a whole number, 0 or more. Using all cores.` Info line: `Scan threads: 4 of 14 (clippings.server.threads is 4)`. Flag help: `Maximum number of threads for the scan; 0 uses one per CPU core.`
- **`PROTOCOL_VERSION` is not bumped** (see "Epic coordination").
- `crates/clippings-core/src/settings.rs`, `protocol.rs` and `scan_diagnostics.rs` are mirrored by hand in `extension/src/protocol.ts`. A task that changes a mirrored Rust type changes the mirror in the same commit.
- A new setting goes in `extension/package.json`, the Rust settings model, and `NEW_KEYS` in `extension/src/importer/keys.ts`. No command, menu, keybinding or context key is added. `RESTART_SETTINGS` in `extension/src/commands/server.ts` and `restrictedConfigurations` do not change.
- `README.md` and `extension/README.md` are one document in two copies. Change both identically and run `cmp README.md extension/README.md` (no output means equal).
- **Rust gates** before every commit that touches `crates/`: `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `INSTA_UPDATE=no cargo test --all --locked`.
- **Extension gates** before every commit that touches `extension/`: `pnpm -C extension typecheck && pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:unit && pnpm -C extension test:scripts`. None of these opens a window.
- Test configurations are struct literals with `..Default::default()`. Assigning to a field right after `CoreConfig::default()` is clippy's `field_reassign_with_default`, an error under `-D warnings`.
- Work on a branch, one commit per task, with the subject given in the task, a blank line, then your model attribution trailer.

## Epic coordination (2026-12-25 batch)

`docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots (section 3) and the running counts (section 2.4). This plan is number 7 of its eight. It was written after the other seven.

**Order.** This plan lands **after todo-actions and before workspace-config-file**. It depends on none of the earlier plans for its idea, but its task text is written for the tree they leave. Before Task 1, check that tree. Every line must print something (the `fn warnings` line two hits, one per file), except the last, which must fail:

```bash
grep -n "pub fn walk_and_scan_observed" crates/clippings-core/src/walker.rs
grep -n "languages: &Languages" crates/clippings-core/src/walker.rs
grep -n "pub struct ScanRecord" crates/clippings-core/src/scan_diagnostics.rs
grep -n "fn configure_at" crates/clippings-core/src/server/tests.rs
grep -n "fn scan_diagnostics" crates/clippings-core/src/server/tests.rs
grep -n "fn warnings" crates/clippings-core/src/server/mod.rs crates/clippings-core/src/server/tests.rs
grep -n "clippings.actions.issueTemplates" extension/package.json
ls crates/clippings-core/src/config_file.rs
```

If the order has changed, use the last table of this section.

**Counts.** Write "what the test holds plus what this plan adds", never a number copied from here.

| | This plan adds | On landing, in the roadmap's order |
|---|---|---|
| Settings (`manifest.test.ts`) | 1 | 79 to 80 |
| `NEW_KEYS` (`importer.test.ts`) | 1 | 18 to 19 |
| Commands | 0 | 45 |
| Context keys | 0 | 24 |
| `CARRIED_KEYS` | 0 | 61 |
| `PROTOCOL_VERSION` | 0 | 2 |

**Protocol version.** The spec adds two fields, `server.threads` in the settings object and `threads` in `ScanRecord`, and says not to bump. That fits the roadmap's single bump: detection took the version to 2 for the whole batch, no release has been cut since, and these fields join the same unreleased version 2. It is also safe by itself: the server ignores settings it does not know, so an older binary keeps using all cores. If a release **was** cut after detection landed, the roadmap's rule asks for 3 and the spec says no bump; stop and ask the person running the epic.

**The walk.** The earlier plans leave `walk_and_scan_observed(cfg, roots, pattern, languages, fs, cancel, progress)`, which does the work, and `walk_and_scan(cfg, roots, pattern, languages, fs, cancel)`, which forwards to it. Neither signature changes here: the cap is inside `cfg`. The `.threads(...)` call sits in `walk_and_scan_observed`.

**The scan diagnostics snapshot** (scan-progress plan). Its top-level `threads` keeps its meaning, the cores of the server's host. `settings.server.threads` appears by itself once `Settings` has the field. This plan adds `threads` to `ScanRecord` and its mirror. It uses that plan's names: `full_rescan(trigger, now)`, `RunningScan`, `current_record(now)`, `ScanTrigger`, and the test helpers `scan_diagnostics(&mut s, now)` and `walk(generation, roots, outcome, elapsed)`. The module is `scan_diagnostics`; that plan's file lists spell the file `scanDiagnostics.rs` in places.

**Test helpers in `server/tests.rs`.** `configure_at(&mut s, settings, now)` comes from problems-panel. Detection has a two-argument `configure(&mut s, settings)` in the same file, which uses `Instant::now()`; the tests here pass their own `now`, so they use `configure_at`. `warnings(&s)`, the warnings of the last status, also comes from detection. `sent_methods(&rx)` is older than the epic.

**The warnings list.** Scan-progress moves it out of `send_status` into `Server::warnings()` in `server/mod.rs`, which both the status and the scan diagnostics snapshot use. The new warning goes there.

**Shared files.** `package.json`, the two count tests, `keys.ts`, `protocol.ts`, `settings.rs`, `config.rs`, `server/mod.rs`, `walker.rs`, `main.rs`, `configuration.ts`, `read.ts` and both READMEs. The Server group is last in the settings UI at order 9; its order does not change.

**What changed in workspace-config-file because this plan lands first.** Its plan and spec already include these; the table is a record, not work for this plan:

| Where in that plan | Change |
|---|---|
| Counts | 80 to 81 settings, 45 to 46 commands, `NEW_KEYS` 19 to 20; `SETTING_KEYS` has 80 entries, 81 after its Task 4 |
| `DISALLOWED_KEYS`, Rust and TypeScript | five keys, not four: `server.threads` joins; the Rust array is `[&str; 5]` |
| Fixture `disallowed-keys` | `server.threads` = `1` added; five warnings. This is the check that both `DISALLOWED_KEYS` lists hold the key |
| `leaves out the keys a file may not set` | also `server.threads` and `clippings.server.threads` |
| Task 3, `load_config` | its seven parameters stay as written. This plan sets the cap at the two call sites in `main` (ruling 1); those lines stay after the call. New CLI test: the file cannot set the cap, the flag can |
| Task 8, `getConfiguration('clippings')` check | `config/read.ts` is allowed; it reads `server.threads` |
| Spec sections 2.2, 2.3, 2.4 and 4, decision 8 | the fifth refused key, and `--threads` beside the other flags |

**If the order changed:**

| Finding | What to do |
|---|---|
| No `languages` parameter | drop that argument from the calls in Task 1's tests |
| No `walk_and_scan_observed` | make Task 1's change in `walk_and_scan`, and in Task 4 leave out every `ScanRecord` and `scan_diagnostics` line; the scan-progress plan then adds `ScanRecord.threads` when it lands (spec 3.4) |
| No `configure_at` test helper | send `method::CONFIGURE` with `notification(...)` |
| No `Server::warnings()` | extend the list inside `send_status`, and leave out the snapshot assertion on `state.warnings` |
| `config_file.rs` exists | in Task 5, also add `server.threads` to `SETTING_KEYS` and to both `DISALLOWED_KEYS`, update the `disallowed-keys` fixture, and run `pnpm -C extension schema`; commit all of it with the manifest |

## Rulings made while writing this plan

1. **The CLI cap is set at the two call sites, not inside `load_config`.** The spec says "applied last in `load_config`". workspace-config-file already names a seven-parameter `load_config`; an eighth trips clippy's `too_many_arguments`, which `-D warnings` makes an error. `cfg.threads = threads;` right after the call has the same effect and is still last. (Task 2)
2. **An absent key is `0`; an explicit `null` is invalid.** `ServerSettings::default()` holds the JSON number `0`, so a client that sends no `server` group gets all cores and no warning. `null` is "not a number" and warns. (Task 3)
3. **A whole number too large for the machine word is still a cap, not an error.** `100000` and `1e20` both mean all cores, without a warning. `4.0` is 4. (Task 3)
4. **`<value>` in the warning and in the info line is the value's JSON text**, so a string keeps its quotes: `("two")`. (Tasks 3 and 4)
5. **The debug line is written by the walker**, not by `full_rescan`: `Full scan on 1 of 14 threads`. It then covers the CLI too, and the CLI test can see that the flag reached the walk. (Task 1)
6. **The Rust struct is `ServerSettings`**, because `server::Server` exists. (Task 3)

## Review Focus

Inputs the spec implies but does not list a test for. Each has a test in the task that owns the code.

1. **A typo in the value at startup** (`"two"`). The user's tags and excludes must stay in force on the first scan, not only after a later change. Test `an_invalid_thread_cap_warns_and_keeps_the_other_settings` (Task 4) starts the server with it.
2. **An absurdly large number** (`1e20`), which does not fit an integer type. It means all cores and must not warn or overflow. Test `the_thread_cap_reads_whole_numbers_and_rejects_the_rest` (Task 3).
3. **An unrelated setting changes while a cap is set.** The client sends the whole object each time; the info line must not repeat. Test `lsp_logs_the_scan_threads_at_start_and_on_a_change` (Task 4).
4. **The cap changes while a scan runs.** The running scan's record keeps the number it started with. Test `a_running_scan_keeps_its_thread_count` (Task 4).
5. **`--threads` with a config file.** A `threads` key in the file does nothing and the flag still works. Test `a_threads_key_in_a_config_file_is_ignored` (Task 2).

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `crates/clippings-core/src/config.rs` | modify | `CoreConfig.threads` |
| `crates/clippings-core/src/walker.rs` | modify | `cores`, `worker_count`, the debug line |
| `crates/clippings-core/src/fs.rs` | modify | test-only `ThreadFs`, shared by two test modules |
| `crates/clippings/src/main.rs` | modify | `--threads` on `scan` and `watch` |
| `crates/clippings/tests/cli.rs`, `lsp.rs` | modify | the flag; the info line |
| `crates/clippings-core/src/settings.rs` | modify | `ServerSettings`, the value table, change classification |
| `crates/clippings-core/src/server/mod.rs`, `server/tests.rs` | modify | warning, info line, `ScanRecord.threads` |
| `crates/clippings-core/src/scan_diagnostics.rs` | modify | `ScanRecord.threads` |
| `extension/src/protocol.ts` | modify | mirrors of both fields |
| `extension/src/config/configuration.ts`, `read.ts` | modify | send `server: { threads }` |
| `extension/package.json`, `extension/src/importer/keys.ts` | modify | the setting |
| `extension/src/test/unit/*.test.ts`, `test/integration/server.test.ts` | modify | counts, shape, same server instance |
| `README.md`, `extension/README.md` | modify | one table row |
| `docs/benchmarks/2026-12-server-threads.md` | create | time by thread count |
| main spec, scan-progress spec, the spec | modify | record the setting and the rulings |

---

### Task 1: The cap in the core

**Files:**
- Modify: `crates/clippings-core/src/config.rs`, `crates/clippings-core/src/settings.rs` (one line in `core()`), `crates/clippings-core/src/walker.rs`, `crates/clippings-core/src/fs.rs`
- Test: the `mod tests` of `config.rs` and `walker.rs`

**Interfaces:**
- Produces:
  - `CoreConfig::threads: usize`, last field, `#[serde(skip)]`, default 0, doc comment: `Most workers a full scan may use; 0 is one per core. Never read from a file: the server and the CLI set it.`
  - `walker::cores() -> usize` (public): `available_parallelism()`, 4 on error
  - `walker::worker_count(cap: usize) -> usize` (public): never 0
  - in `fs.rs`, `#[cfg(test)] pub(crate) struct ThreadFs` (derives `Default`), an `Fs` that delegates every method to `NativeFs`; its `read` also records `std::thread::current().id()` and then sleeps 1 ms, so that every available worker gets some files. `pub(crate) fn take(&self) -> usize` returns the number of distinct threads recorded and clears them.

- [ ] **Step 1: Record the base commit** for Task 6's comparison

```bash
git rev-parse HEAD > "$(git rev-parse --git-dir)/server-threads-base"
```

- [ ] **Step 2: Write the failing tests**

In `config.rs`:

```rust
#[test]
fn threads_is_not_read_from_json() {
    let c: CoreConfig = serde_json::from_str(r#"{"tags":["TODO"],"threads":3}"#).unwrap();
    assert_eq!(c.threads, 0);
    assert!(serde_json::to_value(&c).unwrap().get("threads").is_none());
}
```

In `walker.rs`, with a helper `fn many_files() -> (tempfile::TempDir, PathBuf)` that writes 64 files, `d0/f0.ts` to `d7/f7.ts`, each `// TODO x\n`, and returns the canonical root; and `fn walk_with(threads: usize, root: &Path, fs: Arc<dyn Fs>) -> WalkOutcome` that calls `walk_and_scan` with `CoreConfig { threads, ..Default::default() }` and `&Languages::default()`:

```rust
#[test]
fn worker_count_clamps_to_the_cores() {
    let n = cores();
    assert!(n >= 1);
    assert_eq!(worker_count(0), n);
    assert_eq!(worker_count(1), 1);
    assert_eq!(worker_count(n), n);
    assert_eq!(worker_count(n + 1), n);
    assert_eq!(worker_count(usize::MAX), n);
}

#[test]
fn the_cap_bounds_the_threads_that_read_files() {
    let (_t, root) = many_files();
    let fs = Arc::new(ThreadFs::default());
    walk_with(1, &root, fs.clone());
    assert_eq!(fs.take(), 1);
    walk_with(2, &root, fs.clone());
    assert!((1..=2).contains(&fs.take()));
}

#[test]
fn the_cap_does_not_change_the_result() {
    let (_t, root) = many_files();
    let all = walk_with(0, &root, Arc::new(NativeFs));
    let one = walk_with(1, &root, Arc::new(NativeFs));
    assert_eq!(all.files.len(), 64);
    assert_eq!(one.files, all.files);
    assert_eq!(one.seen, all.seen);
}
```

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p clippings-core --lib walker::tests`
Expected: does not compile; `threads`, `cores`, `worker_count` and `ThreadFs` not found.

- [ ] **Step 4: Implement**

Add the field and its default. In `Settings::core()` write `threads: 0` for now; Task 3 fills it. In `walk_and_scan_observed`, compute `let threads = worker_count(cfg.threads);` after the empty-roots return, pass it to `.threads(threads)`, and log `tracing::debug!("Full scan on {threads} of {} threads", cores())`.

- [ ] **Step 5: Use `cores()` for the snapshot too**

In `server/mod.rs`, the `threads` field of `ScanDiagnostics` calls `walker::cores()` in place of its own `available_parallelism` expression.

Run: `grep -rn "available_parallelism" crates`
Expected: one hit, in `cores()`.

- [ ] **Step 6: Run the tests**

Run: `cargo test -p clippings-core --lib walker::tests && cargo test -p clippings-core --lib config::tests`
Expected: PASS, the 4 new tests included.

- [ ] **Step 7: Run the Rust gates and commit**

```bash
git add crates/clippings-core/src
git commit -m "feat(core): cap the workers of a full scan"
```

---

### Task 2: `--threads` in the CLI

**Files:**
- Modify: `crates/clippings/src/main.rs`
- Test: `crates/clippings/tests/cli.rs`, `crates/clippings/tests/lsp.rs` (it holds the `watch` tests)

**Interfaces:**
- Consumes: `CoreConfig::threads` and the debug line `Full scan on {threads} of {cores} threads` from Task 1. `CLIPPINGS_LOG=debug` sends it to stderr.
- Produces: `Command::Scan` and `Command::Watch` each gain `threads: usize`, declared `#[arg(long, value_name = "N", default_value_t = 0)]` with the help text from Global Constraints. `load_config` does not change (ruling 1).

- [ ] **Step 1: Write the failing tests** in `cli.rs`

`all()` below is `std::thread::available_parallelism().map_or(4, |n| n.get())`. Each test builds its own temp directory.

| Test | Setup and command | Assertions |
|---|---|---|
| `threads_flag_does_not_change_the_report` | 16 files in 4 directories, each `// TODO x\n`; `scan --json` with no flag, `--threads 0`, `--threads 1`, `--threads 100000` | all succeed; the four stdouts are byte-identical; the report has 16 files |
| `threads_flag_reaches_the_walk` | one file; `CLIPPINGS_LOG=debug`; `scan --threads 1`, then `scan` | stderr contains `Full scan on 1 of {all()} threads`, then `Full scan on {all()} of {all()} threads` |
| `a_bad_threads_value_is_a_usage_error` | `scan --threads two`, `scan --threads=-1`, `scan --threads=1.5`, and `watch --threads two` | exit code is `Some(2)`; stdout is empty; stderr contains `--threads` |
| `a_threads_key_in_a_config_file_is_ignored` | file `// NOTE x\n`; `--config` with `{"tags":["NOTE"],"threads":1}`; `CLIPPINGS_LOG=debug`; without the flag, then with `--threads 1` | stdout has the `NOTE` todo both times; stderr contains `Full scan on {all()} of`, then `Full scan on 1 of` |

In `lsp.rs`, `watch_takes_the_thread_cap`: spawn `watch --threads 1 <root>` as `watch_prints_changes` does, but with stderr piped and `CLIPPINGS_LOG=debug`. Read the first stdout line, assert it is `{ "event": "ready", "files": 1, "todos": 1 }`, kill the child, and assert `wait_with_output()`'s stderr contains `Full scan on 1 of`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p clippings --test cli threads`
Expected: FAIL with `unexpected argument '--threads'`. `a_bad_threads_value_is_a_usage_error` may pass already, since an unknown argument also exits with 2.

- [ ] **Step 3: Implement**

In both match arms: `let mut cfg = load_config(...)?; cfg.threads = threads;`. For `Watch`, pass that `cfg` to `watch::run`.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p clippings`
Expected: PASS, the 5 new tests included.

- [ ] **Step 5: Run the Rust gates and commit**

```bash
git add crates/clippings
git commit -m "feat(cli): --threads on scan and watch"
```

---

### Task 3: The setting in the Rust model and in the object the client sends

**Files:**
- Modify: `crates/clippings-core/src/settings.rs`
- Modify: `extension/src/protocol.ts`, `extension/src/config/configuration.ts`, `extension/src/config/read.ts`
- Test: `settings.rs` (`mod tests`); `extension/src/test/unit/configuration.test.ts`; and the literals passed to `buildConfiguration` in `contextKeys.test.ts`, `expansion.test.ts`, `icons.test.ts` and `protocol.test.ts`

**Interfaces:**
- Consumes: `CoreConfig::threads` (Task 1).
- Produces (Rust):
  - `pub struct ServerSettings { pub threads: serde_json::Value }`, deriving `Clone, Debug, PartialEq, Serialize, Deserialize` with the file's usual `#[serde(rename_all = "camelCase", default)]`; `Default` gives `Value::from(0)`
  - `ServerSettings::thread_cap(&self) -> (usize, Option<String>)`: the cap for `CoreConfig::threads`, and the warning
  - `Settings::server: ServerSettings`; `Settings::core()` sets `threads: self.server.thread_cap().0`
- Produces (TypeScript): `export interface ServerSettings { threads: number }`; `Settings.server: ServerSettings`; `ConfigurationSources.serverThreads: unknown`. `GROUPS` does not change, because only this one key of the group is sent.

- [ ] **Step 1: Write the failing Rust tests** in `settings.rs`

The test module gains `use serde_json::json;`.

```rust
#[test]
fn the_thread_cap_reads_whole_numbers_and_rejects_the_rest() {
    let read = |threads: Value| ServerSettings { threads }.thread_cap();
    for (v, cap) in [
        (json!(0), 0),
        (json!(1), 1),
        (json!(4), 4),
        (json!(4.0), 4),
        (json!(100000), 100000),
        (json!(1e20), usize::MAX),
    ] {
        assert_eq!(read(v.clone()), (cap, None), "{v}");
    }
    for (v, text) in [
        (json!(-1), "-1"),
        (json!(1.5), "1.5"),
        (json!("two"), "\"two\""),
        (json!("4"), "\"4\""),
        (json!(true), "true"),
        (Value::Null, "null"),
    ] {
        let warning = format!(
            "Invalid clippings.server.threads ({text}): expected a whole number, 0 or more. Using all cores."
        );
        assert_eq!(read(v), (0, Some(warning)));
    }
}

#[test]
fn a_bad_thread_cap_leaves_the_other_settings_readable() {
    for bad in ["\"two\"", "-1", "null", "[1]"] {
        let s: Settings = serde_json::from_str(&format!(
            r#"{{"general":{{"tags":["NOTE"]}},"server":{{"threads":{bad}}}}}"#
        ))
        .unwrap();
        assert_eq!(s.general.tags, ["NOTE"], "{bad}");
        assert_eq!(s.core().threads, 0, "{bad}");
    }
    let s: Settings = serde_json::from_str(r#"{"server":{"threads":3}}"#).unwrap();
    assert_eq!(s.core().threads, 3);
    for absent in ["{}", r#"{"server":{}}"#, r#"{"server":{"logLevel":"debug"}}"#] {
        let s: Settings = serde_json::from_str(absent).unwrap();
        assert_eq!(s.server.thread_cap(), (0, None), "{absent}");
    }
}

#[test]
fn a_thread_cap_change_only_recomputes_the_status() {
    let base = Settings::default();
    for v in [json!(2), json!("two")] {
        let mut s = base.clone();
        s.server.threads = v;
        let expected = Changes { status: true, ..Default::default() };
        assert_eq!(s.changes_from(&base), expected);
        assert_eq!(base.changes_from(&s), expected);
    }
}
```

Run: `cargo test -p clippings-core --lib settings::tests`
Expected: does not compile, `ServerSettings` not found.

- [ ] **Step 2: Implement in `settings.rs`**

- `thread_cap`: `as_u64` first, saturating into `usize`; else an `as_f64` that is at least 0 with no fraction, cast with `as usize` (it saturates); else 0 and the warning, with `{}` of the `Value` as `<value>`.
- `changes_from`: set `threads = 0` on both `CoreConfig` clones next to the two `tag_groups.clear()` calls, and add `|| old.server != self.server` to `c.status`.

Run: `cargo test -p clippings-core --lib settings::tests`
Expected: PASS, `defaults_match_todo_tree` and `change_classification` untouched.

- [ ] **Step 3: Write the failing TypeScript tests** in `configuration.test.ts`

Add `serverThreads: 4` to the source in the test that nests the groups, with `assert.deepEqual(settings.server, { threads: 4 });` before its JSON round trip. That test must pass a defined value: `{ threads: undefined }` does not survive JSON. Then add, with `base` a complete valid source object:

```ts
it('sends only the thread cap from the server group, unchecked', () => {
  for (const value of [0, 4, -1, 'two', null]) {
    assert.deepEqual(buildConfiguration({ ...base, serverThreads: value }).server, { threads: value });
  }
  // Not registered: the key is dropped, and the server uses its default.
  const sent = JSON.parse(JSON.stringify(buildConfiguration({ ...base, serverThreads: undefined }))) as Settings;
  assert.deepEqual(sent.server, {});
});
```

Run: `pnpm -C extension typecheck`
Expected: FAIL, `serverThreads` does not exist in `ConfigurationSources`.

- [ ] **Step 4: Implement the client side**

- `protocol.ts`: the interface and the `Settings` field. Extend the comment on `Settings`: the client sends only `threads` from the `server` group.
- `configuration.ts`: `server: { threads: src.serverThreads as number }`, with a comment that the server checks the value.
- `read.ts`: `serverThreads: clippings.get('server.threads')`.
- Every other literal passed to `buildConfiguration` gains `serverThreads: 0`; in `protocol.test.ts` use `serverThreads: 1`, which Task 4 relies on. `grep -rln "buildConfiguration(" extension/src` lists the files.

- [ ] **Step 5: Run both gates and commit**

Expected: PASS.

```bash
git add crates/clippings-core/src/settings.rs extension/src
git commit -m "feat(settings): read server.threads and send it to the server"
```

---

### Task 4: Warning, log line and scan record in the server

**Files:**
- Modify: `crates/clippings-core/src/server/mod.rs`, `crates/clippings-core/src/scan_diagnostics.rs`, `extension/src/protocol.ts`
- Test: `crates/clippings-core/src/server/tests.rs`, `scan_diagnostics.rs` (`mod tests`), `crates/clippings/tests/lsp.rs`, `extension/src/test/unit/protocol.test.ts`

**Interfaces:**
- Consumes: `ServerSettings::thread_cap`, `Settings::server` (Task 3); `walker::{cores, worker_count}`, `fs::ThreadFs` (Task 1); the names listed under "The scan diagnostics snapshot".
- Produces: `ScanRecord::threads: usize` after `trigger` (wire name `threads`) and `ScanRecord.threads: number` in `protocol.ts`; `RunningScan::threads: usize`; private `fn scan_threads_line(settings: &Settings) -> String` in `server/mod.rs`.

- [ ] **Step 1: Write the failing scheduler tests** in `server/tests.rs`

`sent_methods(&rx)`, already in the file, drains the channel and returns the method of every notification in it. `INVALID` is a constant with the warning text for `"two"`.

```rust
#[test]
fn a_thread_cap_change_waits_for_the_next_scan() {
    let (_t, root) = workspace();
    for i in 0..64 {
        write(&root.join(format!("d{}/f{i}.ts", i % 8)), "// TODO x\n");
    }
    let fs = Arc::new(ThreadFs::default());
    let now = Instant::now();
    let (mut s, rx) = server(&root, json!({ "server": { "threads": 0 } }), fs.clone());
    s.full_rescan(ScanTrigger::Refresh, now);
    let w = next_walk(&s);
    s.handle_work(w, now);
    s.tick(now + Duration::from_secs(1));
    fs.take();
    sent_methods(&rx);
    let generation = s.scan_generation;

    configure_at(&mut s, json!({ "server": { "threads": 1 } }), now);
    s.tick(now + Duration::from_secs(2));
    assert_eq!(s.scan_generation, generation, "no scan");
    assert_eq!(sent_methods(&rx), Vec::<String>::new(), "no tree, style or status message");

    s.handle_notification(notification(method::RESCAN, json!({})), now);
    assert_eq!(s.scan_generation, generation + 1);
    let w = next_walk(&s);
    s.handle_work(w, now);
    assert_eq!(fs.take(), 1, "the new scan reads on one thread");
    let d = scan_diagnostics(&mut s, now);
    assert_eq!(d["scan"]["last"]["threads"], 1);
    assert_eq!(d["settings"]["server"]["threads"], 1);
    assert_eq!(d["threads"], json!(cores()), "still the host's cores");
}

#[test]
fn a_running_scan_keeps_its_thread_count() {
    let (_t, root) = workspace();
    let now = Instant::now();
    let (mut s, _rx) = server(&root, json!({ "server": { "threads": 1 } }), Arc::new(NativeFs));
    s.full_rescan(ScanTrigger::Refresh, now);
    configure_at(&mut s, json!({ "server": { "threads": 0 } }), now);
    assert_eq!(scan_diagnostics(&mut s, now)["scan"]["current"]["threads"], 1);
    let w = next_walk(&s);
    s.handle_work(w, now);
    assert_eq!(scan_diagnostics(&mut s, now)["scan"]["last"]["threads"], 1);
}

#[test]
fn an_invalid_thread_cap_warns_and_keeps_the_other_settings() {
    let (_t, root) = workspace();
    let now = Instant::now();
    let with = |threads: Value| json!({ "general": { "tags": ["FIXME"] }, "server": { "threads": threads } });
    let (mut s, rx) = server(&root, with(json!("two")), Arc::new(NativeFs));
    s.send_status();
    assert_eq!(warnings(&s), [INVALID]);
    assert_eq!(scan_diagnostics(&mut s, now)["state"]["warnings"], json!([INVALID]));
    assert_eq!(s.settings.tags(), ["FIXME"]);

    sent_methods(&rx);
    configure_at(&mut s, with(json!(2)), now);
    assert!(warnings(&s).is_empty());
    assert_eq!(sent_methods(&rx), [method::STATUS], "one status, nothing else");
    configure_at(&mut s, with(json!("two")), now);
    assert_eq!(warnings(&s), [INVALID]);
    assert_eq!(s.scan_generation, 0, "no scan");
}

#[test]
fn the_scan_threads_line_names_the_workers_the_cores_and_the_setting() {
    let line = |threads: Value| {
        let mut s = Settings::default();
        s.server.threads = threads;
        scan_threads_line(&s)
    };
    let n = cores();
    assert_eq!(line(json!(1)), format!("Scan threads: 1 of {n} (clippings.server.threads is 1)"));
    assert_eq!(line(json!(0)), format!("Scan threads: {n} of {n} (clippings.server.threads is 0)"));
    assert_eq!(line(json!("two")), format!("Scan threads: {n} of {n} (clippings.server.threads is \"two\")"));
}
```

- [ ] **Step 2: Write the failing stdio test** in `lsp.rs`

Turn `lsp_stderr(level)` into a wrapper around `fn lsp_session_stderr(level: &str, settings: Value, configures: &[Value]) -> String`, which does what it does now with the initial settings and the `clippings/configure` payloads passed in. Keep the protocol version literal the file holds. Then:

```rust
#[test]
fn lsp_logs_the_scan_threads_at_start_and_on_a_change() {
    let log = lsp_session_stderr(
        "info",
        json!({ "server": { "threads": 1 } }),
        &[
            json!({ "server": { "threads": 1 }, "general": { "statusBar": "total" } }),
            json!({ "server": { "threads": 0 }, "general": { "statusBar": "total" } }),
        ],
    );
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("Scan threads: ")).collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[0].contains("(clippings.server.threads is 1)"), "{log}");
    assert!(lines[1].contains("(clippings.server.threads is 0)"), "{log}");
}
```

- [ ] **Step 3: Extend the record tests**

In `scan_diagnostics.rs`, `records_serialise_with_the_spec_names` builds its record with `threads: 4` and asserts `v["threads"] == 4`. In `protocol.test.ts`, `scanRecordFields` gains `threads: 1`, and the scan diagnostics test asserts `d.scan.last.threads === 1` and `d.settings.server.threads === 1` (Task 3 made that session send 1).

- [ ] **Step 4: Run them to see them fail**

Run: `cargo test -p clippings-core --lib server::tests`
Expected: does not compile, `scan_threads_line` not found.

- [ ] **Step 5: Implement**

- `full_rescan`: it already takes a fresh `self.settings.core()`. Store `worker_count(core.threads)` in `RunningScan`. Every place that builds a `ScanRecord` (`current_record`, the finished scan, the superseded one) copies it from there, never from the current settings.
- `Server::warnings()`: extend the list with `self.settings.server.thread_cap().1`. `send_status` and the scan diagnostics answer both call it, so the status and an exported snapshot show the warning.
- `start`: `tracing::info!("{}", scan_threads_line(&self.settings))` before the first scan. `configure`: the same line after the new settings are stored, only when `server` differs from the old settings.
- `protocol.ts`: `threads: number;` in `ScanRecord`, with the comment `The workers this scan was given.`

- [ ] **Step 6: Run both gates and commit**

Expected: PASS, 5 new Rust tests.

```bash
git add crates extension/src
git commit -m "feat(server): warn about, log and report the scan thread cap"
```

---

### Task 5: Manifest, importer, README and the integration test

**Files:**
- Modify: `extension/package.json`, `extension/src/importer/keys.ts`, `README.md`, `extension/README.md`
- Test: `extension/src/test/unit/manifest.test.ts`, `importer.test.ts`; `extension/src/test/integration/server.test.ts` (runs on CI)

**Interfaces:**
- Consumes: the setting's wire shape (Task 3) and the status warning (Task 4).
- Produces: the declared setting `clippings.server.threads`; `'server.threads'` in `NEW_KEYS` after `'server.logLevel'`.

- [ ] **Step 1: Write the failing unit tests**

`manifest.test.ts`: add 1 to the settings count, in the title and the assertion. The title becomes `declares <count> settings, all window scoped except server.path and server.threads`, and the expected scope is `machine-overridable` for `clippings.server.path`, `machine` for `clippings.server.threads`, else `window`. Add:

```ts
it('declares the scan thread cap in the Server group, after the log level', () => {
  const group = manifest.contributes.configuration.find((g) => g.title === 'Server');
  assert.deepEqual(Object.keys(group?.properties ?? {}), [
    'clippings.server.path', 'clippings.server.logLevel', 'clippings.server.threads', 'clippings.trace.server',
  ]);
  assert.deepEqual(settings['clippings.server.threads'], {
    default: 0,
    minimum: 0,
    markdownDescription:
      'Maximum number of threads a full workspace scan uses. `0` uses one per CPU core. Set a lower number to ' +
      'leave cores free for other programs; scans then take longer. Applies from the next scan.',
    type: 'integer',
    scope: 'machine',
  });
});
```

The existing assertion that `restrictedConfigurations` is `['clippings.server.path']` stays as it is.

`importer.test.ts`: add 1 to the `NEW_KEYS` count, in the title and the assertion, and add `assert.ok('skip' in mapSetting('server.threads', 4));` to the mapping test.

- [ ] **Step 2: Run them to see them fail**

Run: `pnpm -C extension build && pnpm -C extension test:unit`
Expected: FAIL in the two count tests and the new manifest test.

- [ ] **Step 3: Implement** the property in `package.json`, between `clippings.server.logLevel` and `clippings.trace.server`, and the key in `keys.ts`.

- [ ] **Step 4: Write the integration test** in `server.test.ts`, after `restarts when a setting fixed at start changes`

An invalid value is used first because its warning proves that the change reached the server:

```ts
it('takes a new thread cap without a restart', async () => {
  const s = api.test.server;
  const instance = s.status()?.instance;
  const pid = s.pid;
  const set = (value: unknown) =>
    vscode.workspace
      .getConfiguration('clippings')
      .update('server.threads', value, vscode.ConfigurationTarget.Global);
  const text =
    'Invalid clippings.server.threads (-1): expected a whole number, 0 or more. Using all cores.';
  const warned = () => s.status()?.warnings.includes(text);
  try {
    await set(-1);
    await waitFor('the warning', () => warned() === true, [s.onStatus]);
    await set(1);
    await waitFor('the warning to clear', () => warned() === false, [s.onStatus]);
  } finally {
    await set(undefined);
  }
  assert.equal(s.status()?.instance, instance);
  assert.equal(s.pid, pid);
  await whenIdle(api);
});
```

Do not run it here. `pnpm -C extension typecheck` checks that it compiles; CI runs it.

- [ ] **Step 5: Add the README row to both copies**, after the `clippings.server.logLevel` row

```markdown
| `clippings.server.threads` | `0` | the most threads a full scan uses; `0` is one per CPU core |
```

Run: `cmp README.md extension/README.md`
Expected: no output.

- [ ] **Step 6: Run the extension gates and commit**

Expected: PASS.

```bash
git add extension README.md
git commit -m "feat(extension): the clippings.server.threads setting"
```

---

### Task 6: Measurements and the specs

**Files:**
- Create: `docs/benchmarks/2026-12-server-threads.md`
- Modify: `docs/superpowers/specs/2026-09-23-clippings-design.md`, `docs/superpowers/specs/2026-12-25-scan-progress-design.md`, `docs/superpowers/specs/2026-12-25-server-threads-design.md`

**Interfaces:**
- Consumes: `clippings scan --threads` (Task 2); the base commit recorded in Task 1.
- Produces: the table the owner needs for spec decision 1 (the default).

- [ ] **Step 1: Check that the machine is idle**

Run: `sysctl -n vm.loadavg hw.ncpu`
Expected: a one-minute load under 2. If it is higher, find out whether your own processes cause it, stop only those, and check again. If it stays high, do Steps 4 to 6, leave Steps 2 and 3 open, and ask the person running the epic for a quiet moment. Numbers from a busy machine are worthless here.

- [ ] **Step 2: Build both versions and measure**

```bash
SCRATCH=$(mktemp -d)
BASE=$(cat "$(git rev-parse --git-dir)/server-threads-base")
git worktree add --detach "$SCRATCH/baseline" "$BASE"
cargo build --release --locked --manifest-path "$SCRATCH/baseline/Cargo.toml" -p clippings
cargo build --release --locked -p clippings
```

The two scan sets, their config files (`tags.json`, `wide.json`), the regex `$R` and the exact `clippings` and `rg` commands are in `docs/benchmarks/2026-09-core.md`. The repository `~/tilli/tilliX` is read-only. If it is missing, use `python3 scripts/memprofile.py generate "$SCRATCH/syn" files100k` as the only set and say so in the document.

Method, as in that document: a Python script starts each command as a fresh process and times it with `time.perf_counter()`; 2 warm-up runs, then 15 timed runs; median, minimum and maximum; two rounds. Within a round, interleave the commands of one set so that drift hits all of them alike. For each set, with N cores:

| Command | Thread counts |
|---|---|
| new build, `scan --json ... --threads n` | 1, 4, N/2, 0 |
| `rg --threads n` with the set's flags | 1, 4, N/2, N |
| baseline build, no flag | all cores |

Also check, once per set, that the new build's JSON output is identical for all four thread counts (`cmp`).

- [ ] **Step 3: Write `docs/benchmarks/2026-12-server-threads.md`** in the layout of `2026-09-core.md`: machine, load average, base commit, commands, method, one table per set with a row per thread count (clippings, ripgrep, ratio), and these conclusions with their arithmetic:
  - **Default unchanged**: the new build with `--threads 0` is no more than 3% above the baseline's median, or no higher than the slower of the baseline's two medians. If it fails, stop and report; the code adds one comparison per scan, so look for a measurement error first.
  - **Ratio at equal thread counts** against the 1.25 target. A miss at a cap is recorded, not a failure (spec section 4).
  - **Evidence for the default**: how much longer half the cores takes than all of them, in milliseconds, on both sets. State the numbers; the owner decides.

Then remove the worktree: `git worktree remove --force "$SCRATCH/baseline"`.

- [ ] **Step 4: Update the main spec**

| Section | Edit |
|---|---|
| 1, the non-goal about new features | "an epic of seven feature groups" becomes "eight" |
| 5.3 | "with one worker per available core" becomes "with one worker per available core, or fewer when `server.threads` sets a cap" |
| 6.3, first sentence | also except `server.threads`, which is machine scoped |
| 6.3, object | the object also has `server { threads }`, the only key of the Server group the client sends; the server keeps the raw value, so a bad one gives a warning and all cores and the rest of the object stays in force |
| 6.3, change table | new row: `server.threads` / status recompute; the next full scan uses the new number |
| 7.2, New table | new row after `server.logLevel`: `server.threads` / integer / `0` / most threads a full scan uses; 0 is one per core |
| 7.2, last paragraph | the Server group also holds `server.threads` |
| 10.3 | after the info line at startup: "and one with the number of scan threads, repeated when `server.threads` changes. Each full scan logs its worker count at debug level." |
| 13 | the targets hold for the default; the 50 ms target is not promised under a cap; a capped run is compared with `rg --threads N`; every run records its thread count; `clippings bench`, when it exists, takes `--threads` |

- [ ] **Step 5: Update the two feature specs**

In the scan-progress spec, add `"threads": 10` after `"trigger"` in the example's `scan.last`, and one field note: `threads` on a scan record is the number of workers that scan was given; the top-level `threads` is the host's cores. In the server-threads spec, add `## 7. Implementation rulings` with this plan's six rulings, one line each, and link the benchmark table from section 4.

- [ ] **Step 6: Final checks and commit**

```bash
cmp README.md extension/README.md
grep -rn "PROTOCOL_VERSION.*=" crates/clippings-core/src/lib.rs extension/src/protocol.ts   # both still 2
git diff --stat "$(cat "$(git rev-parse --git-dir)/server-threads-base")" -- '*.snap'        # prints nothing
```

Run both gates once more. Expected: PASS.

```bash
git add docs
git commit -m "docs: the scan thread cap, with times by thread count"
```

- [ ] **Step 7: Report**

In the final report:
- the integration test of Task 5 has not run until CI has run it on the pushed branch;
- the benchmark's evidence for spec decision 1, or that it is still open;
- anything in this plan's result that differs from what the workspace-config-file plan now assumes (the table in "Epic coordination"), or that nothing does;
- the one hand check of spec section 5, which needs a person with a remote window: in Remote-SSH or WSL, a value in the local user settings is not applied and one in the remote settings is.
