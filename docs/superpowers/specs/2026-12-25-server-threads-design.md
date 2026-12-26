# Server threads setting

Date: 2026-12-25. Extends `2026-09-23-clippings-design.md` (the "main spec"), sections 5.3, 6.3, 7.2, 10.3 and 13.

Part of the 2026-12-25 epic, added after its other seven features. In the epic's order (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`) it lands seventh, after todo-actions and before the workspace config file. Its idea depends on none of the other plans; section 3.4 lists where it touches them.

## 1. Summary

A full scan uses one worker per core: `walk_and_scan` in `crates/clippings-core/src/walker.rs` sets the walker's thread count to `std::thread::available_parallelism()`. On a machine that is already busy, that burst competes with everything else. The new setting **`clippings.server.threads`** caps the workers, and `clippings scan` and `clippings watch` take the same cap as `--threads`.

### Goals

- One number that bounds how many cores a full scan can use.
- No change for anyone who does not set it.
- The same todos at every value. Only the scan's duration and CPU use change.

### Non-goals

- Lowering the server's process or thread priority (decision 9).
- A cap across VS Code windows. Each window has its own server and each server applies the cap to itself, so two windows scanning at once use up to twice the number.
- Fewer or rarer scans. What triggers a scan does not change.

## 2. User-visible behaviour

### 2.1 Setting

| Key | Type | Default | Range | Scope |
|---|---|---|---|---|
| `clippings.server.threads` | integer | `0` | `minimum: 0`, no declared maximum | machine |

Description: "Maximum number of threads a full workspace scan uses. `0` uses one per CPU core. Set a lower number to leave cores free for other programs; scans then take longer. Applies from the next scan." It goes in the Server group, after `clippings.server.logLevel`.

How a value is read, where `cores` is `available_parallelism()` (4 if the platform cannot say, as today):

| Value | Workers |
|---|---|
| `0` or not set | `cores`, as today |
| `1` to `cores` | that many |
| a whole number above `cores` | `cores`; not an error, because the setting is a cap |
| negative, fractional, or not a number | `cores`, with the warning below |

VS Code flags an invalid value in the Settings editor and in `settings.json`, but still passes it on. The server then adds this to the warnings in `clippings/status`, which the client shows once: `Invalid clippings.server.threads (<value>): expected a whole number, 0 or more. Using all cores.` The other settings stay in force. This differs from most settings, where a value of the wrong type makes the whole configuration unreadable and, at startup, drops the user's tags and excludes (main spec 6.3).

### 2.2 When a change applies

The next full scan uses the new number. A change does not restart the server, does not start a scan, and does not touch the tree or decorations. A scan already running finishes with the number it started with; to apply a lower cap at once, stop the scan and refresh.

### 2.3 Scope and remote windows

The right number depends on the machine that runs the scan, so the scope is `machine`: it is set in user settings or remote settings, never in a workspace, and Settings Sync leaves it out. Under Remote-SSH, WSL and containers the server runs on the remote host, so the value comes from that host's remote settings and `cores` is counted there. The value in the local user settings does not apply to a remote window.

A repository cannot set it, so it needs no entry in `restrictedConfigurations`.

### 2.4 CLI

`clippings scan` and `clippings watch` gain `--threads <N>`: "Maximum number of threads for the scan; 0 uses one per CPU core." It defaults to 0 and clamps to `cores` as the setting does. A negative, fractional or non-numeric value is a usage error from clap, with its usual exit code 2. For `watch` it caps the initial scan; later events are handled on one thread.

The flag is the only way to set the cap in the CLI, so it has nothing to take precedence over. A file passed with `--config` cannot set it: in today's flat format a `threads` key is ignored like any unknown key, and in the format of the workspace-config-file spec `server.threads` is refused with a warning, as `server.path` is.

`clippings bench` is in the main spec but does not exist yet. When it is added it takes the same flag and records the number it used.

### 2.5 Show Log and the diagnostics snapshot

- The server logs one info line at startup, and again when the setting changes: `Scan threads: 4 of 14 (clippings.server.threads is 4)`. Each full scan logs its worker count at debug level.
- In the snapshot of the scan-progress spec, `server.threads` keeps its meaning, the cores available on the server's host. `server.settings.server.threads` shows the setting. Each `ScanRecord` gains `threads`, the workers that scan was given. A report then reads "14 cores, setting 4, last scan used 4" without arithmetic.

## 3. Architecture

### 3.1 What the cap covers

The walker is the only place Clippings runs scan work in parallel. There is no rayon and no other thread pool in `crates/`. The rest, none of which grows with the number of cores:

| Work | Threads | Capped |
|---|---|---|
| Full scan (`walk_and_scan`), including all file reads and matching | N workers | **yes** |
| The thread that starts a full scan (`full_rescan`) | 1, blocked while the workers run | no |
| Buffer scans, single-file rescans, the rewalk of a created directory (`rewalk_dir`, a serial walk), view builds, decorations | the one scheduler thread | no |
| Git polling | 1 short-lived thread and one `git` process per workspace folder, only with `automaticGitRefreshInterval` set | no |
| LSP input and output, the fallback file watcher | a few, mostly idle | no |

So a scan with a cap of N keeps at most N cores busy, plus one if the scheduler has work at the same moment.

One exception: starting a scan cancels a running one without waiting for it. The old workers stop at their next file, so for that moment both sets are alive. The cap is per scan, and this overlap is accepted (decision 8).

### 3.2 Rust

- **`config.rs`**: `CoreConfig` gains `threads: usize`, where 0 means all cores, marked `#[serde(skip)]` so that no config file sets it. Carrying it here leaves the signature of `walk_and_scan` alone, along with its callers and the epic plans that extend it.
- **`walker.rs`**: a public `worker_count(cap: usize) -> usize` applies the table in 2.1 and `walk_and_scan` passes its result to `.threads(...)`. It must never pass 0 on: the `ignore` crate reads 0 as "all cores, at most 12", which would change today's behaviour on larger machines.
- **`settings.rs`**: a `Server` group with `threads` kept as a raw `serde_json::Value`, as `rulerLane` is, so that a bad value cannot fail the whole object. One function turns it into a cap and an optional warning. `Settings::core()` fills in `CoreConfig.threads`.
- **`Settings::changes_from`**: it compares two `CoreConfig`s to decide on a rescan, so `threads` must be cleared on both sides first, as `tag_groups` already is. Without that, every change of the setting would start a full scan. A change sets only `status`, so that the warning appears and clears.
- **`server/mod.rs`**: the list of warnings that the status and the scan diagnostics snapshot share gains this one; `start` and `configure` write the log line. `full_rescan` needs no change, because it already takes a fresh `settings.core()` for each scan.
- **`main.rs`**: the flag on `Scan` and `Watch`, applied last in `load_config`.

### 3.3 Extension and protocol

- **`package.json`**: the setting. **`src/importer/keys.ts`**: `server.threads` joins `NEW_KEYS`. todo-tree has no such setting, so nothing is imported, and a `-j` in `ripgrep.ripgrepArgs` is dropped with that key, as today.
- **`src/protocol.ts`**, **`src/config/configuration.ts`**, **`src/config/read.ts`**: the configuration object gains `server: { threads }`. The client sends only that key, not the whole group, because the server has no use for `server.path` or `server.logLevel`. The value goes through unchecked; the server validates it.
- **`src/commands/server.ts`**: `RESTART_SETTINGS` stays as it is. It names `clippings.server.path` and `clippings.server.logLevel` in full, so the new key does not match, and the change takes the ordinary `clippings/configure` route.

`PROTOCOL_VERSION` is not bumped for this. The server ignores fields it does not know, so an older binary behind `server.path` keeps using all cores.

### 3.4 The rest of the epic

- **Workspace config file**: `server.threads` joins the keys the file may not set (four become five). In the roadmap's order that plan lands later and its text already says so. If it has landed first after all, this one also adds the key to `SETTING_KEYS` and `DISALLOWED_KEYS`, updates the shared fixture, and regenerates the schema.
- **Scan progress**: whichever lands second adds `threads` to `ScanRecord` and its mirror.
- **Counts**: one more setting and one more `NEW_KEYS` entry than the tests hold at that point (79 to 80 and 18 to 19 in the roadmap's order). No new command or context key. The manifest test that allows only `server.path` a scope other than `window` learns this second exception.

## 4. Performance

- **Targets.** Those in main spec section 13 hold for the default. The "under 50 ms" target is not promised under a cap. The "within 1.25 times ripgrep" comparison is fair only when both sides get the same number, so a capped run is compared with `rg --threads N`. Every benchmark run records its thread count.
- **Cost of a cap.** Not measured yet. The default tilliX scan takes about 23 ms on 14 cores and the wide set about 190 ms (`docs/benchmarks/2026-09-core.md`), so the difference should matter only on large scan sets. The implementation records median times for 1, 4, half and all cores on both sets in `docs/benchmarks/`, on an otherwise idle machine. That table is also the evidence for decision 1.
- **Default path.** One comparison per scan and nothing per file, so the default must stay within noise of the build before it.
- **Memory.** Fewer workers hold fewer files at once, so a cap cannot raise the peak.

## 5. Testing

Rust:

- `walker.rs`: `worker_count` for 0, 1, `cores` and a number above `cores`. A walk with a cap of 1, over a test `Fs` that records thread ids, reads every file on one thread; with a cap of 2, on at most two. `files` and `seen` are the same for caps of 1 and 0.
- `settings.rs`: the table in 2.1, including that a string or a negative number leaves the other settings readable; `Settings::default().core()` still equals `CoreConfig::default()`; a changed value sets `status` and nothing else.
- `server/tests.rs`: changing the setting starts no scan and sends no tree or style message; the next `clippings/rescan` runs with the new cap; an invalid value adds the warning, in the status and in the scan diagnostics snapshot, and a valid one clears it.
- `crates/clippings/tests/cli.rs`: `scan --json` output is identical with `--threads 1`, `--threads 0` and no flag; `--threads two` and `--threads=-1` exit with 2; a `threads` key in a flat config file changes nothing.

Extension:

- `manifest.test.ts`: type, default, minimum, scope and place in the group. `importer.test.ts`: the count. `configuration.test.ts`: only `threads` is sent from the `server` group.
- Integration: changing the setting keeps the same server instance.
- By hand, once: in a Remote-SSH or WSL window, a value in the local user settings is not applied and one in the remote settings is. VS Code's documentation describes `machine` scope this way; nobody has checked it for this setting.

Documentation: a row in the settings table of `README.md` and `extension/README.md`, identical in both (`cmp README.md extension/README.md`), and main spec sections 5.3, 6.3, 7.2, 10.3 and 13.

## 6. Decisions

| # | Decision | Rejected alternative | Why |
|---|---|---|---|
| 1 | The default is `0`, all cores, as today. | **Option for the owner:** half the cores, or all but two. | Existing users keep today's speed, and common scans end in tens of milliseconds. A lower default would be kinder to busy machines without anyone finding the setting, but slows every large first scan. Decide with the table from section 4. |
| 2 | The number is a cap, clamped to the core count. | Use the number as given, as `rg --threads` does. | More workers than cores rarely helps a scan, and clamping lets one value suit several machines. The cost: nobody can raise the count for a slow network disk. |
| 3 | `0` means all cores. | `null`, or an `"auto"` string. | A plain integer gets a number field in the Settings editor, and `0` already means "automatic" in ripgrep and the `ignore` crate. |
| 4 | `machine` scope. | `machine-overridable`, as `server.path` is, or `window`. | The cap protects the machine, so a repository should not be able to lift it. The cost: no per-workspace value. |
| 5 | A bad value means all cores plus a warning, and the other settings stay. | Strict reading, as for other numbers. | Strict reading at startup would drop the user's tags and excludes over a typo here, and could scan far more files. |
| 6 | A change waits for the next scan. | Rescan at once, or restart the running scan. | The results would be the same, and a scan is the load the user is trying to reduce. |
| 7 | In the CLI only the flag sets the cap. | Accept it from the config file, with the flag winning. | A checked-in file is shared between machines, and the number does not affect which todos are found. |
| 8 | A cancelled scan may overlap its successor for a moment. | Wait for the old workers before starting. | Waiting delays the new scan, and the overlap lasts about one file per worker. |
| 9 | Cap threads; leave priority alone. | Run scan workers at low priority, so they use only idle cores. | Priority may suit a busy machine better and needs no number, but it needs separate code per platform and is harder to test. It could be added later beside the cap. |
| 10 | The name `server.threads`. | `server.scanThreads`. | It is the name the owner asked for. The description says it covers full scans only. |
