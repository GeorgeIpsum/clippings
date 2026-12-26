# Scan progress and scan diagnostics export

Status: draft for owner review, 2026-12-25.
Extends: `2026-09-23-clippings-design.md` (the "main spec" below). Its non-goal "no new features beyond todo-tree" is lifted for this work.

## 1. Summary

Two additions that make a full scan observable:

1. **Scan progress.** While a full scan runs, Clippings shows how many files it has scanned and which file it is on, in the status bar, a notification, the view's message, or all three. The setting `clippings.general.showScanningProgress` picks the surfaces.
2. **Scan diagnostics export.** The command **Clippings: Export Scan Diagnostics** opens a JSON snapshot of the scan state: roots, the settings in effect, counts, timings, recent errors and versions. It is meant to be pasted into a bug report.

### Goals

- Counting, sampling the current file and assembling the snapshot happen in the Rust server. The extension only formats two short strings and shows them.
- No cost when idle: no new timer exists outside a full scan.
- No measurable cost to scan throughput (section 6).
- The export works when the server is down, because that is when a bug report is most likely.

### Non-goals

- A percentage or an ETA. The walk and the scan are one pass, so the total is unknown until the scan ends (decision D3).
- Progress for anything but a full scan: buffer rescans, single-file rescans and rewalks of a created directory take milliseconds and stay silent.
- A command that opens the file being scanned (better-todo-tree's `openCurrentScanFile`). The status bar click stays "stop the scan" (decision D6).
- Sending the snapshot anywhere. The command only opens a document.
- A persistent scan history. The server keeps the current scan and the last finished one in memory.

## 2. User-visible behaviour

### 2.1 Setting

| Key | Type | Default | Values | Scope |
|---|---|---|---|---|
| `clippings.general.showScanningProgress` | string enum | `"status bar"` | `"none"`, `"status bar"`, `"notification"`, `"tree"`, `"all"` | window |

It is declared in the General group after `clippings.general.statusBarClickBehaviour`. Description: "Where to show progress while the workspace is being scanned." Enum descriptions:

- `none`: "Do not show scanning progress"
- `status bar`: "Show the number of files scanned in the status bar"
- `notification`: "Show scanning progress in a notification, with a button to stop the scan"
- `tree`: "Show scanning progress at the top of the tree view"
- `all`: "Show scanning progress in the status bar, a notification and the tree view"

A change takes effect at once, including during a scan, and never starts a rescan.

### 2.2 Surfaces

`N` is the number of files scanned so far, formatted with `toLocaleString('en-US')` (`12,345`), followed by `file` or `files`. `PATH` is the file a worker was scanning when the server last sampled, relative to its walked root, with `/` separators.

| Surface | Used by | What it shows |
|---|---|---|
| Status bar item | `status bar`, `all` | Text `Clippings: Scanning... N files`. Tooltip `Scanning PATH` on one line and `Click to interrupt scan` on the next. Click runs `clippings.stopScan`, as today. |
| Notification | `notification`, `all` | `vscode.window.withProgress` at `ProgressLocation.Notification`, title `Clippings: Scanning`, message `N files · PATH`, indeterminate, cancellable. Cancel runs `clippings.stopScan`. |
| View message | `tree`, `all` | `TreeView.message` set to `Scanning... N files · PATH`. |

Rules:

- Until the first progress message arrives, about 100 ms into a scan, the status bar shows today's text, `Clippings: Scanning...`, with today's tooltip. A scan that finishes sooner looks exactly as it does now.
- The notification opens only once a scan has run for 500 ms, so short scans never raise a toast. It closes when the scan ends for any reason.
- After the user presses Cancel, the notification stays closed for the rest of that scan, even though progress keeps arriving until the walk notices the stop. The next scan can open it again.
- In `none`, `notification` and `tree` the status bar item is not taken over during a scan: it keeps showing what `general.statusBar` asks for, or stays hidden.
- `Clippings: Scanning interrupted.` (click to restart) is shown after a stop in every mode, as today. It reports state, not progress.
- When `PATH` is not known, the separator and path are left out, and the tooltip is only `Click to interrupt scan`.
- The view message for `tree.scanAtStartup: false` ("Click the refresh button to scan...") is unchanged. It shows only when no scan is running, so the two never compete.
- When a scan ends, every surface is cleared on the `clippings/status` that reports `scanning: false`.

### 2.3 Command

| Id | Title | Category | Icon |
|---|---|---|---|
| `clippings.exportScanDiagnostics` | Export Scan Diagnostics | Clippings | `$(output)` |

It appears in the Command Palette only. No view menu entry, no `tree.buttons.*` setting and no keybinding (the manifest declares none for any command). It needs no when-clause: it works with no folder open and with the server stopped.

The command opens a read-only virtual document named `clippings-scan-diagnostics-YYYYMMDD-HHMMSS.json` under the existing `clippings-export` scheme, in a preview editor, as Export Tree does. The content is pretty-printed JSON with two-space indentation. The user saves or copies it. Running the command again opens a new document with a new timestamp.

### 2.4 Snapshot contents

```jsonc
{
  "schemaVersion": 1,
  "generatedAt": "2026-12-25T10:15:30Z",
  "extension": {
    "version": "0.2.0", "protocolVersion": 2,
    "vscodeVersion": "1.96.0", "platform": "darwin", "arch": "arm64",
    "remoteName": null, "workspaceTrusted": true, "workspaceFolders": 2,
    "clientSettings": {
      "showScanningProgress": "status bar", "statusBarClickBehaviour": "reveal",
      "buttons": { "reveal": true /* ... */ }, "scopes": 0,
      "serverPathSet": false, "serverLogLevel": "info", "traceServer": "off"
    }
  },
  "serverProcess": {
    "running": true, "pid": 4242,
    "binary": { "source": "bundled", "path": "~/.vscode/extensions/.../clippings", "version": "0.2.0", "target": "aarch64-apple-darwin" },
    "recentCrashes": 0, "lastStartError": null
  },
  "server": {                       // null when the server could not answer
    "version": "0.2.0", "protocolVersion": 2, "instance": "1092-18f3...",
    "pid": 4242, "os": "macos", "arch": "aarch64", "threads": 10, "uptimeMs": 81234,
    "roots": {
      "workspaceFolders": ["~/src/app"], "treeRoots": ["~/src/app"],
      "scanRoots": ["~/src/app"], "walkedRoots": ["~/src/app"], "fromRootFolder": false
    },
    "watcher": { "kind": "client", "registered": true },   // "client" | "notify" | "none"
    "settings": { /* the full configuration object in effect, main spec 6.3 */ },
    "state": { "scanning": false, "interrupted": false, "needsScan": false, "error": null, "warnings": [] },
    "index": { "diskFiles": 310, "diskTodos": 1204, "openDocuments": 3, "admittedDocuments": 3, "visibleTodos": 1198 },
    "scan": {
      "current": null,              // a ScanRecord while a scan runs
      "last": {
        "generation": 4, "trigger": "refresh", "startedAt": "2026-12-25T10:15:01Z",
        "durationMs": 43, "outcome": "completed",
        "filesScanned": 21877, "filesWithTodos": 310, "todos": 1204,
        "filesSkipped": 512, "errorCount": 2
      },
      "completedScans": 4
    },
    "timings": { "lastViewBuildMs": 3, "lastWalkMs": 43 },
    "errors": [
      { "at": "2026-12-25T10:15:01Z", "source": "walk", "path": "~/src/app/locked", "message": "Permission denied (os error 13)" }
    ]
  },
  "serverUnavailable": null         // or why: "not running", "timed out after 2000 ms", "request failed: ..."
}
```

Field notes:

- `trigger` is one of `startup`, `refresh`, `configuration`, `workspace folders`, `ignore file`, `git`, `periodic`, `watcher failure`, `recovery`.
- `outcome` is one of `completed`, `cancelled`, `failed`, `superseded`. It is absent on `scan.current`, whose `durationMs` is the time so far.
- `filesScanned` counts text files read, each once. `filesSkipped` counts files the scanner rejected as binary or unreadable. Both are final for `last` and live for `current`.
- When walked roots are nested, the walker reaches a file once per root that holds it. `filesScanned`, `filesWithTodos` and `todos` still count it once. `filesSkipped` and `errorCount` count every visit, so they can be higher than the number of distinct files.
- `errors` holds the newest 50 entries, oldest first. `source` is `walk` (a directory entry the walker could not read), `read` (a file that could not be read), `scan` (a failed or panicked full walk), `configuration` (the same text as `state.error` or a configuration warning, recorded when it first appears; the Problems panel's cap warning is a limit and stays in `state.warnings` only) or `watcher`. `path` is null when the error has none. `errorCount` on a scan record is the true number for that scan, which can exceed what the list kept.
- `settings` is what the server is running on, not what the client sent. They differ when the server could not read the configuration and kept the previous one (or, at startup, the defaults), and seeing that is the point.

**Paths.** Every path in the snapshot has the user's home directory replaced with `~`. Nothing else is redacted: root paths, globs, tags and regexes are what a maintainer needs (decision D8). The document opens in an editor so the user reads it before sharing it.

## 3. Architecture

### 3.1 Protocol

`PROTOCOL_VERSION` goes from 1 to 2 in `crates/clippings-core/src/lib.rs` and `extension/src/protocol.ts`. The probe in `extension/src/server/probe.ts` then skips an older binary set through `clippings.server.path` with its existing message, instead of running it without progress and failing on the new request. The other specs in this group also change the protocol, and the release takes one bump for all of them: in the epic's order (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`) the detection plan makes it and this one finds the constant already at 2.

Naming: the problems-panel spec of the same epic publishes LSP diagnostics. To keep the two features apart, every identifier here says "scan diagnostics" (`clippings/scanDiagnostics`, `scan_diagnostics.rs`, `ScanDiagnosticsResult`, `Method.scanDiagnostics`), and none is a bare `diagnostics`.

| Method | Direction | Kind | Params and result |
|---|---|---|---|
| `clippings/scanProgress` | server to client | notification | `{ generation: number, filesScanned: number, filesWithTodos: number, currentFile: string or null, elapsedMs: number }` |
| `clippings/scanDiagnostics` | client to server | request | `{}` returns the `server` object of section 2.4 |

`clippings/scanProgress` semantics:

- Sent only while `scanning` is true and `general.showScanningProgress` is not `none`, at most once per 100 ms, and only when `filesScanned` or `currentFile` differs from the last one sent.
- `generation` is the server's scan generation. A higher value than the last one seen means a new scan replaced the old one and the counts start again.
- It is never sent after the `clippings/status` that reports the end of that scan. Both are sent from the scheduler thread, so the order holds on the wire.
- `currentFile` is a display string relative to the deepest walked root, not a URI.

`clippings/status` is unchanged. Section 6.1's sentence "Full scans are not LSP requests and do not use LSP progress" stays true.

New setting on the wire: `general.showScanningProgress` in the configuration object, as `ScanProgressMode` with serde names equal to the enum values and default `status bar`. The server only tests it against `none`. The surfaces are the client's business. A string that is not one of the five values is read as `status bar` and is not an error (decision D17). A value that is not a string is an unreadable configuration, as for any setting.

### 3.2 Server (`crates/clippings-core`)

- **`settings.rs`**: `ScanProgressMode` enum and `General::show_scanning_progress`. `changes_from` gains a `progress` flag, set when the field changes. It is not part of `rescan`, `view` or `status`.
- **New `progress.rs`**: `ScanProgress`, shared between the walk's worker threads and the scheduler through an `Arc`:
  - `scanned`, `with_todos`, `skipped`, `error_count`: `AtomicU64`, incremented with `Ordering::Relaxed`.
  - `want_current: AtomicBool` and `current: Mutex<Option<PathBuf>>`. The scheduler sets `want_current` when it samples. Each worker loads it before a file and, only when it reads true, tries a compare-and-exchange to false; the one worker that wins stores its path. A worker never writes the flag when no sample is wanted, so the per-file cost of the current file is one atomic load on a line nobody is writing, and one path clone happens per sample, not per file.
  - `issues: Mutex<Vec<ScanIssue>>`, capped at 50 per scan. Further errors only increment `error_count`.
- **`walker.rs`**: `walk_and_scan_observed(cfg, roots, pattern, fs, cancel, &ScanProgress)` does the work. `walk_and_scan` keeps its signature and calls it with a throwaway `ScanProgress`, so `report.rs`, `clippings watch`, the golden tests and the memory profile example do not change. Walk-entry errors and file read errors, which today only reach `tracing::debug!`, are also recorded as issues. A scanned file is counted only when its path is new to the walk's `seen` set, so nested roots do not count a file twice and the live count equals `seen`. `WalkOutcome` is unchanged: final counts still come from `files` and `seen`.
- **New `scan_diagnostics.rs`**: `ScanTrigger`, `ScanOutcome`, `ScanRecord`, the bounded `ErrorLog` (50 entries), the `ScanDiagnostics` result type and `home_relative(path, home)`. Pure and unit-tested.
- **`server/mod.rs`**:
  - `full_rescan` and `rescan_all` take a `ScanTrigger`. Each of the nine call sites passes its own.
  - `full_rescan` creates a fresh `Arc<ScanProgress>`, stores a `ScanRecord` as the current scan, and sets `progress_due = now + 100 ms` when progress is enabled. If a scan was running, its record becomes `last` with outcome `superseded`. `full_rescan` gains a `now: Instant` parameter for this.
  - `next_deadline` includes `progress_due`. `tick` handles it: when due and still scanning, read the counters, take `current`, set `want_current`, send `clippings/scanProgress` if anything changed, and rearm for 100 ms later. When not scanning, clear it.
  - `handle_work(Work::Walk)` for the current generation clears `progress_due`, moves the current record to `last` with its outcome, final counts and duration, and appends the walk's issues to the `ErrorLog`. A walk of an older generation is still dropped, as today. The worker thread measures the walk with its own `Instant` and returns the duration in `Work::Walk`.
  - `configure`: on `changes.progress`, arm or clear `progress_due` if a scan is running.
  - `rebuild_view` records how long `View::build` and the delta took as `lastViewBuildMs`.
  - `handle_request` answers `clippings/scanDiagnostics` from state the scheduler already owns. It runs under the existing `catch_unwind`, reads no files and blocks on nothing. A scan in progress does not delay it, because walks run on worker threads.
  - The server records its start `Instant` for `uptimeMs`, and takes the home directory from `env("HOME")` or `env("USERPROFILE")`, as export does.
- **`protocol.rs`**: `method::SCAN_PROGRESS`, `method::SCAN_DIAGNOSTICS`, `ScanProgressParams`, `ScanDiagnosticsResult`.

Wall-clock timestamps come from `chrono::Utc::now()`, already a dependency. Durations that tests assert on are computed from the `now: Instant` the scheduler is handed, so the server's fake-clock tests stay deterministic.

### 3.3 Extension (`extension/`)

- **`package.json`**: the setting and the command. The settings count goes up by one and the commands by one (65 to 66 and 37 to 38 on `main` at `cedca59`; 72 to 73 and 39 to 40 in the epic's order). The description of `clippings.general.statusBar`'s `none` value changes from "Only show the scanning status in the status bar" to "Show nothing in the status bar when idle".
- **`src/protocol.ts`**: `PROTOCOL_VERSION = 2`, `Method.scanProgress`, `Method.scanDiagnostics`, `ScanProgressMode`, `General.showScanningProgress`, `ScanProgressParams`, `ScanDiagnosticsResult`.
- **`src/server/connection.ts`**: an `onScanProgress` event relayed like `treeChanged`, and `scanDiagnostics(timeoutMs)`, which returns the result, or a reason string when the server is not running, does not answer in time or answers with an error. It also exposes what it already knows: the resolved candidate and probe info, the crash count inside the window, and the last start error.
- **`src/config/clientSettings.ts`**: `scanProgressMode(settings)`, which falls back to `status bar` on an unknown value.
- **New `src/status/progress.ts`** (pure): `progressSurfaces(mode)` returns `{ statusBar, notification, tree }`. `progressText(p)` returns the count string and the path. `statusBarView(status, progress, mode)` in `presentation.ts` grows the two extra parameters and stays pure.
- **`src/status/controller.ts`**: keeps the latest progress and the mode. `update(status)` clears progress when `scanning` is false. A new `progress(p)` method re-renders the status bar item, sets `view.message`, and drives a small `ProgressNotification` helper that holds the open `withProgress` promise, reports messages to it, and resolves it when the scan ends, the mode changes or the server stops or restarts. Its cancellation token calls `clippings.stopScan` and marks the helper dismissed, so later messages of the same scan do not reopen the toast. Closing the helper at the end of the scan clears the mark.
- **New `src/scanDiagnostics/snapshot.ts`** (pure, no `vscode` import, so the unit tests can load it): the snapshot types, `buildSnapshot(parts)`, the document name, the client-side home replacement and the client settings summary. **New `src/server/settle.ts`** (pure): the timeout helper `scanDiagnostics` uses.
- **New `src/commands/scanDiagnostics.ts`**: registers `clippings.exportScanDiagnostics`. It calls `server.scanDiagnostics(2000)`, builds the `extension` and `serverProcess` objects, passes them to `buildSnapshot`, and opens the result through the existing `ExportDocuments` provider, which `registerExport` now shares.
- **`src/extension.ts`**: wiring, a `server.onScanProgress` subscription, clearing progress in `server.onRunning` and in a new `server.onStopped`, and test hooks: `test.scanProgress()` for the last progress applied and the surfaces shown, and the snapshot builder's output through the command's document.
- **`src/importer/keys.ts`**: no change. Todo Tree has no such setting, so there is nothing to import.

### 3.4 Data flow

Progress: worker threads bump counters in `ScanProgress` → the scheduler's 100 ms timer reads them → `clippings/scanProgress` → `ServerConnection.onScanProgress` → `StatusController.progress` → status bar item, notification, view message. The end of the scan arrives as `clippings/status`, which clears all three.

Diagnostics: command → `clippings/scanDiagnostics` → the scheduler serialises its state → the client adds its own two objects → virtual document.

## 4. Edge cases and error handling

- **Scan faster than 100 ms.** No progress message is sent. This is the common case on the tilliX defaults set (about 50 ms).
- **A scan replaces a running one** (a setting change during a scan). `generation` rises, counts restart, the open notification keeps its toast and shows the new counts, and the 500 ms threshold is not applied again.
- **Cancel pressed on the notification.** The toast closes at once and stays closed while the walk winds down, although progress messages may still arrive for a moment.
- **Stop.** `clippings/stopScan` cancels the walk, and the final `status` carries `interrupted: true`. Surfaces clear, the status bar shows the interrupted text, and the record's outcome is `cancelled`.
- **Server crash or restart during a scan.** No final `status` arrives from the dead server, so `server.onRunning` and the connection's stop path (`onStopped`) also clear progress and resolve the notification. The stop path matters on its own: when the server stays down, no new server ever sends a status. Progress relayed from a retired session is dropped by the existing session check.
- **Setting changed during a scan.** The client re-renders at once from the last progress it holds. Switching to `none` makes the server stop sending and the client clear every surface. Switching away from `none` shows the first message within 100 ms.
- **View hidden or empty.** With `tree.hideTreeWhenEmpty` the view may not be visible, so `tree` mode shows nothing. That is accepted. `all` covers it.
- **Unknown setting value** from a hand-edited file. Server and client both treat an unknown string as `status bar`, with no warning, and the rest of the configuration stays in force. It is deliberately not sent down the unreadable-configuration path: at `initialize` that path replaces every setting with its default, which would drop the user's tags, regex and excludes over a typo in a display setting (decision D17). A value of the wrong type still takes that path, as for any setting.
- **Diagnostics with the server down, starting or hung.** The command never fails. `server` is null and `serverUnavailable` gives the reason. The 2000 ms timeout covers a scheduler stuck in a long computation, which is itself worth reporting.
- **Diagnostics during a scan.** Answered immediately, with `scan.current` filled in and live counters.
- **No workspace folder.** The roots arrays are empty and the scan records are null.
- **Non-UTF-8 paths.** Rendered with lossy conversion in both the progress string and the snapshot.
- **Error flood** (a tree full of unreadable directories). The per-scan issue list stops at 50 and the log keeps the newest 50. Only a counter grows.
- **Panic in the walk.** Already caught. It is recorded as a `scan` error with outcome `failed`.

## 5. Testing

Rust unit tests, written first:

- `progress.rs`: counters; the `want_current` handshake stores one path per request; the issue cap.
- `settings.rs`: an unknown progress mode string deserialises to `status bar` and leaves the other settings readable; a non-string value is an error.
- `scan_diagnostics.rs`: `home_relative` on Unix and Windows forms, and on a path that only shares a prefix with home; `ErrorLog` eviction; `ScanRecord` serialisation names.
- `settings.rs`: the enum's wire names and default; `changes_from` sets `progress` alone.
- `walker.rs`: `walk_and_scan_observed` counts match `seen` and `files` on a fixture, and on nested roots; an unreadable file is recorded as an issue.
- `server/tests.rs` with the fake clock: no progress before 100 ms; one message per due tick while scanning; none when unchanged; none in `none` mode; none after the final status; `next_deadline` has no progress timer when idle; a superseding scan records `superseded`; each trigger is recorded; the `clippings/scanDiagnostics` result for a scanned fixture, for `scanAtStartup: false`, and for an invalid regex.

Protocol integration tests (`crates/clippings-core/tests/server.rs`, `crates/clippings/tests/lsp.rs`): a fixture large enough to outlast 100 ms yields at least one `clippings/scanProgress` before the final `status` and none after; a server started with an unknown progress mode serves the tree on the user's other settings with no warning; a `clippings/scanDiagnostics` round trip over stdio.

Extension unit tests: `progress.ts` text and surfaces for every mode; `statusBarView` with and without progress; `buildSnapshot` with and without a server part; `manifest.test.ts` counts and the new enum; `protocol.test.ts` field lists for `ScanProgressParams` and `ScanDiagnosticsResult` against the real server.

Extension integration tests: `status.test.ts` gains a case per mode, driven by a test hook that injects a progress message, because the fixture scan is too fast to rely on; a case that stops the server mid-scan and asserts the surfaces are clear while it is still stopped, so that no status from a new server can account for it; a case that cancels the notification and checks that further progress does not reopen it; the existing "shows scanning during a scan" case keeps passing unchanged. A new `scanDiagnostics.test.ts` runs the command and asserts the document's scheme, name pattern, that it parses, `schemaVersion`, and that `server.roots.walkedRoots` names the fixture; then it stops the server and asserts `server` is null with a reason.

Documentation: the new setting and command are added to `README.md` and `extension/README.md` identically, checked with `cmp`.

## 6. Performance

- **Scan throughput.** Each scanned file adds two relaxed atomic operations: one increment and one load of `want_current`. The path clone and the mutex happen once per sample, ten times a second. The gate has two parts, on the synthetic 200,000-file set and tilliX full, against a build of the commit this work started from. The CLI scan time (`clippings scan`, which pays the per-file cost but is never sampled) must be within noise of the baseline. The server's first-tree time (`clippings lsp`, which also runs the timer, the sampling and the messages) must be within noise of the baseline with progress `none` and with `all`. "Within noise" is a stated tolerance: no more than 3% above the baseline's median, or no higher than the top of the baseline's own run-to-run spread, whichever allows more. The 1.25 times ripgrep target must still hold. If the shared counter shows up as contention, workers batch increments thread-locally and flush every 64 files.
- **Idle.** `progress_due` exists only while a full scan runs. The "zero timer wakeups when idle" target is unaffected and has a test.
- **Extension host.** At most ten messages a second during a scan, each a few hundred bytes. Handling one sets up to three strings. It does not touch context keys, the tree or decorations, which is why progress is not carried in `clippings/status` (decision D1).
- **Diagnostics.** One request, on demand. Serialising the settings and a few counters takes well under a millisecond. `diskTodos` is a sum over the index, linear in files with todos.
- **Memory.** One `ScanProgress`, two `ScanRecord`s and at most 100 short error entries.

## 7. Decisions

| # | Decision | Rejected alternative | Why |
|---|---|---|---|
| D1 | Progress travels in a new `clippings/scanProgress` notification. | Extra fields on `clippings/status`. | Every status makes the client recompute context keys, title, badge and notices, and the server dedupes status by equality. Ten a second would defeat both. |
| D2 | A Clippings notification, not LSP `$/progress`. | Work-done progress through `vscode-languageclient`. | The language client renders it its own way in one place, so the setting could not choose surfaces. The main spec already keeps full scans off LSP progress. |
| D3 | Count and current file only. No percentage or ETA. | A counting pre-walk, or an estimate from the previous scan's file count. | A pre-walk doubles the directory traversal and breaks the ripgrep target. An estimate is wrong exactly when a scan is slow for a new reason. |
| D4 | Default `status bar`. | `none`, or `all`. | The status bar is where scanning shows today, so nothing moves. Only scans longer than 100 ms gain a count. It is also better-todo-tree's default. |
| D5 | `none` removes the scanning text from the status bar altogether. | `none` keeps today's bare `Clippings: Scanning...`. | The value should mean what it says. The cost is that `none`, `notification` and `tree` have no status bar click to stop a scan. The notification has Cancel, and `clippings.stopScan` can still be bound to a key. |
| D6 | The status bar click during a scan stays "stop". No `openCurrentScanFile`. | better-todo-tree's click-to-open-current-file. | The current file changes ten times a second, so the click target is arbitrary, and stop is existing behaviour that tests pin. |
| D7 | The current file is sampled on request by one worker. | Every worker writes its path for every file. | A lock and an allocation per file, across all cores, is measurable on 200,000 files. Sampling costs one atomic load. |
| D8 | Paths keep their full form with the home directory shown as `~`. | better-todo-tree's full redaction with ephemeral path IDs, or no redaction. | Most path bugs (symlinked roots, case, nested roots, `rootFolder` expansion) need the real shape of the paths. The user name is the main private part, and the user reviews the document before sharing. |
| D9 | The server builds the scan part of the snapshot. The client adds host facts. | The client assembles everything from `status` and its own copy of the settings. | The client does not know walked roots, index counts, timings, walk errors or which configuration the server actually accepted. |
| D10 | The command still produces a document when the server is down, with a 2 s timeout. | Show an error and stop. | "The server will not start" and "the server is stuck" are the reports that most need the client half. |
| D11 | Output is a read-only virtual document under `clippings-export`. | An untitled JSON buffer, a file written to disk, or the clipboard. | It matches Export Tree, leaves no dirty buffer asking to be saved, and writes nothing without the user asking. |
| D12 | Palette only: no view button, menu entry or keybinding. | A view title button with a `tree.buttons.*` setting. | It is a rare support action, and the title bar is already full. |
| D13 | Bump `PROTOCOL_VERSION` to 2. | Leave it at 1, since unknown notifications are ignored. | An old binary behind `server.path` would otherwise run with no progress and fail the diagnostics request. The probe's existing message is clearer. |
| D14 | Walk and read errors are collected, capped at 50, in addition to the debug log. | Tell reporters to set `server.logLevel` to `debug` and attach the log. | A snapshot that says "2 errors, here they are" needs no second round trip with the reporter. |
| D15 | The notification waits for 500 ms of scan time. The other surfaces wait only for the first message. | Show the notification at once. | A toast for a 50 ms scan on every refresh, git poll or settings change is noise. Status bar and view text change in place and do not distract. |
| D16 | `filesScanned` counts text files read, each path once. Skipped binary files are counted apart. | Count every directory entry visited, or every visit of a file. | It equals the walk's `seen` count, including with nested roots, so the last progress number and the snapshot agree. |
| D17 | The server reads an unknown `showScanningProgress` string as `status bar`. | Strict deserialisation, as for `general.statusBar`. | A strict enum makes the whole configuration unreadable, and at startup the server then runs on the defaults for everything. Losing tags and excludes, and perhaps scanning a whole monorepo unfiltered, is out of proportion to a typo in a setting the server only compares with `none`. |
| D18 | Cancel on the notification dismisses it for the rest of that scan. | Let the next progress message reopen it. | A cancelled scan runs on until the walk sees the flag. A toast that returns every 100 ms after being dismissed reads as a bug. |
