# Workspace config file design

Date: 2026-12-25. Extends `2026-09-23-clippings-design.md` (called "the design" below). The design's non-goal "no new features beyond todo-tree" is lifted for this work.

Part of the 2026-12-25 epic. In its order (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`) this feature lands last, so the file can carry the settings the other seven features add, all but one (section 2.4).

## 1. Goal

A project can keep its Clippings settings in one file at the workspace root, checked in with the code. The editor and `clippings scan` both read it, so a CI run reports the same todos as a teammate's editor without anyone copying settings into `.vscode/settings.json` or a `--config` argument.

### Non-goals

- Per-folder configuration in a multi-root workspace. The server holds one configuration per window (design 6.3), and that stays.
- Config files in subdirectories, or cascading files as ESLint does.
- A `.js` config file. The reference extension (vscode-todo-highlight) loads one with `require`; Clippings never executes workspace code.
- Reading `.vscode/settings.json` or user settings from the CLI.
- Writing to the config file from commands. Clippings only reads it.
- Reloading the file in a running `clippings watch`. It is read once at start.

## 2. The file

### 2.1 Names and discovery

Auto-detected names, in this order of preference: `.clippings.jsonc`, `.clippings.json`, `clippings.jsonc`, `clippings.json`. Only the root of a workspace folder (editor) or of a scan root (CLI) is searched, never subdirectories or parents.

### 2.2 Format

JSON with comments and trailing commas, whatever the extension. The top level is an object whose keys are setting ids, exactly as in `settings.json`, with the `clippings.` prefix optional:

```jsonc
{
  // Shared by the editor and CI.
  "clippings.general.tags": ["TODO", "FIXME", "SECURITY"],
  "filtering.excludeGlobs": ["**/vendor/**"],
  "regex.regexCaseSensitive": false,
}
```

- A key replaces that setting's whole value. Object settings such as `highlights.customHighlight` and `general.tagGroups` are not merged with the value from settings.
- If a setting appears both with and without the prefix, the prefixed one wins and a warning is logged.
- `$schema` is accepted and ignored.
- Keys the file may not set: `server.path`, `server.logLevel`, `server.threads`, `trace.server` and `configFile`. They are ignored with a warning. `server.path` picks a binary to run and must keep its approval prompt (design 7.4); `server.threads` caps the CPU a scan uses and depends on the machine, not the project; the other three are per-machine debugging and bootstrap settings.
- Any other key that is not a declared `clippings.*` setting is ignored with a warning that names it.
- A file larger than 1 MiB is rejected as invalid.

### 2.3 Precedence

Editor, lowest to highest:

1. setting defaults;
2. user, remote and workspace settings, as VS Code resolves them at window level;
3. the config file;
4. view state clicked in the view (flat, tags only, expanded, grouping, filter, temporary globs), which already overrides the `tree.*` settings (design 7.8).

`files.exclude`, `search.exclude` and `explorer.compactFolders` still come from VS Code only.

CLI, lowest to highest: defaults, the config file, the `--hidden` and `--no-ignore` flags, and the detection spec's `--comment-aware` and `--whole-word` flags, which can turn those two behaviours on over the file but not off. The server-threads spec's `--threads` is the only way to set the thread cap in the CLI: the file may not hold `server.threads` (2.2), so the flag has nothing to override.

### 2.4 Settings added by the rest of the epic

The file may set every `clippings.*` setting the manifest declares, apart from the five of 2.2. With the whole epic landed that includes, beyond today's settings:

| Feature | Keys | Read by |
|---|---|---|
| View toggles | `tree.buttons.cycleViewStyle`, `tree.buttons.toggleExpansion` | editor only |
| Detection | `regex.commentAware`, `regex.wholeWord`, `regex.wholeWordByTag`, `languages.customPatterns` | editor and CLI |
| Problems panel | `general.problems`, and `problemSeverity` inside `highlights.customHighlight` and `highlights.defaultHighlight` | editor only |
| Scan progress | `general.showScanningProgress` | editor only |
| Compound files | `languages.embeddedDocuments` | editor and CLI |
| Todo actions | `actions.insertFormat`, `actions.issueTitleFormat`, `actions.issueContextLines`, `actions.issueDestination`, `actions.issueTemplates` | editor only |
| Server threads | `server.threads` | refused in the file, with a warning (2.2) |

Two points follow from the rule that a key replaces the whole value (2.2): a file that sets `highlights.customHighlight` must repeat any `problemSeverity` it wants to keep, and a file that sets `languages.customPatterns` replaces the user's whole list.

`languageIds` inside `languages.customPatterns` reach files on disk through a language-association map that only the editor can build (detection spec 3.3). The editor builds it from the effective value, so ids named in the file work there. The CLI has no such map: there `languageIds` match nothing, and it warns once when the file uses them. `extensions`, `filenames` and `filenameGlobs` behave the same on both sides.

## 3. User-visible behaviour in the editor

### 3.1 Setting

| Key | Type | Default | Scope | Meaning |
|---|---|---|---|---|
| `clippings.configFile` | string | `""` | window | Path to a config file. Empty means auto-detect. |

It sits in the General group of the settings UI. A leading `~` and `${workspaceFolder}` expand as they do for `server.path` (`${workspaceFolder}` is the first folder). A relative path is tried against each workspace folder in order and the first existing file is used. An absolute path may point outside the workspace. When the setting is non-empty, auto-detection is off: if the named file does not exist, no file is loaded and a warning says so.

`clippings.configFile` is added to `capabilities.untrustedWorkspaces.restrictedConfigurations`, next to `clippings.server.path`. See section 6.

### 3.2 Which file is used

One file per window. With `configFile` empty, the workspace folders are searched in order and the first folder that holds any of the four names supplies the file; within that folder the name order of 2.1 decides. Files found in later folders, and lower-preference names in the same folder, are not read; each is named in one log line. With no workspace folder open there is no auto-detection, though an absolute `configFile` still works.

Only workspace folders on the `file` scheme take part: they are the only ones searched, watched and counted in the log line of 3.4. A folder on another scheme has no real local path, so nothing is probed or read for it.

### 3.3 Reloading

The file is watched. It is read again when it is created, changed or deleted, when `clippings.configFile` changes, when workspace folders change, and when workspace trust is granted. Changes are debounced by 200 ms. After a reload the client pushes the configuration as it does for a settings change, and the server's diff (design 6.3) decides whether that means a rescan, new styles, a view rebuild or nothing. If the effective `general.schemes` changed, the client restarts the server, as it does when that setting changes.

Deleting the file drops its overrides and the values from settings apply again.

### 3.4 Show Log

Every load writes one info line to the Clippings output channel, which `Clippings: Show Log` opens:

- `Config file: loaded <path> (<n> settings)`
- `Config file: none found (looked for .clippings.jsonc, .clippings.json, clippings.jsonc, clippings.json in <n> workspace folders); using settings only`
- `Config file: clippings.configFile is "<value>", which does not exist; using settings only` (warning)
- `Config file: <path> ignored; <path in use> is in use`
- `Config file: <path>: <problem>` for each ignored key and each error (warning)
- `Config file: <path> was removed; using settings only`

### 3.5 Commands

| Id | Title | Category |
|---|---|---|
| `clippings.openConfigFile` | Open Config File | Clippings |

Command Palette only: no menu entries, no keybinding. It opens the file in use. When none is in use and a folder is open, it asks "No Clippings config file is in use. Create .clippings.jsonc in <first folder name>?" with a Create action, which writes a file holding only a comment and an empty object, then opens it. With no folder open it shows an information message instead.

### 3.6 Commands that write settings

A command that writes a setting (`addTag`, `removeTag`, the scan mode commands, `toggleItemCounts`, `toggleBadges`, `toggleCompactFolders`, the status bar click, clearing scopes) would have no visible effect when the file sets that key. In that case the command writes nothing and shows: "Clippings: clippings.<key> is set in <file name>, which overrides your settings. Edit the file to change it." with an Open Config File action.

The todo-tree importer is exempt: it writes its settings as before and logs one line listing the imported keys the file overrides.

### 3.7 Editing support

- `contributes.jsonValidation` maps the four file names to `./schemas/config-file.schema.json`, so the file gets completion, hovers and type checking. The schema is generated from the manifest's `contributes.configuration` by a new script, `extension/scripts/config-schema.mjs`: every allowed setting appears under both spellings of its key, `additionalProperties` is false, and `$schema` is allowed. The schema also sets `allowComments` and `allowTrailingCommas` to true at its top level. VS Code's JSON language service reads those two keywords; without the second it reports a "Trailing comma" warning in every `jsonc` document, and the format of 2.2 allows trailing commas. A unit test fails when the checked-in schema is stale, and its message says to run the generator.
- `contributes.languages` associates the file names `.clippings.json` and `clippings.json` with the `jsonc` language, so comments are not flagged in them.

A file named by `clippings.configFile` under another name gets the schema only if it carries a `$schema` key.

## 4. The CLI

`clippings scan` and `clippings watch` change the same way.

- With `--config <path>`: that file is used. A missing file is an error, as today.
- Without `--config`: each root is searched in argument order for the four names, then the current directory. The first hit is used. No hit means defaults, as today.
- New flag `--no-config`: skip auto-detection. It conflicts with `--config`.
- The file in use is logged to stderr at info level: `config file: <path>`, or `config file: none`.
- `--hidden` and `--no-ignore` still apply on top, as do `--comment-aware`, `--whole-word` and `--threads`.

The CLI reads the scanner's keys: `general.tags`, `regex.*` (including the detection spec's `commentAware`, `wholeWord` and `wholeWordByTag`), `languages.customPatterns`, `languages.embeddedDocuments`, and `filtering.includeGlobs`, `excludeGlobs`, `includeHiddenFiles`, `ignoreGitSubmodules`, `useBuiltInExcludes` and `builtInExcludes`. View, highlight and status keys are accepted and unused. `general.rootFolder`, `filtering.includedWorkspaces`, `filtering.excludedWorkspaces` and `tree.scanMode` do not apply, because the CLI scans the roots it is given.

If `filtering.useBuiltInExcludes` is not `none`, the CLI warns that VS Code's `files.exclude` and `search.exclude` are not available to it, so results may differ from the editor.

**Old `--config` shape.** Today `--config` takes a flat object of scanner fields (`{"regex": "...", "excludeGlobs": [...]}`). That keeps working: a file passed with `--config` in which no key contains a dot is read as the old shape, with a deprecation warning on stderr. Auto-detected files are always read as the new format.

## 5. Architecture

No protocol change. There are no new messages and `PROTOCOL_VERSION` stays as it is. The server keeps receiving one resolved configuration object in `initialize` and `clippings/configure`; the file is one more source the client folds into it.

### 5.1 Why the client loads the file in the editor

The client already owns settings resolution (design 6.3), and several keys are read only by the client: `tree.buttons.*`, `general.statusBarClickBehaviour`, `filtering.scopes`, and `general.schemes` for the document selector, which is needed before the server starts. The client must also know which keys the file sets to guard setting writes (3.6). Loading one small JSON file is not scanning or matching, so the goal of keeping that work off the extension host is untouched. Since `extensionKind` is `workspace`, the extension host runs where the files are and can read them with Node's `fs`.

The CLI has its own loader in Rust. Both loaders follow section 2 and are held together by shared fixtures (section 9).

### 5.2 Rust

- New module `crates/clippings-core/src/config_file.rs`:
  - `NAMES: [&str; 4]`, the names in preference order.
  - `find(dirs: &[PathBuf]) -> Option<PathBuf>`.
  - `strip_jsonc(text: &str) -> String`: replaces comments and trailing commas with spaces, leaving string contents and line breaks alone, so `serde_json` error positions stay true. No new crate.
  - `load(path: &Path) -> Result<Loaded, ConfigFileError>`, where `Loaded { settings: Settings, warnings: Vec<String> }`. It strips, parses, normalises keys, drops disallowed and unknown keys with warnings, builds the nested object of design 6.3 from the dotted keys, and deserialises it into `Settings` through `serde_path_to_error`, so a type error reads `general.tags: invalid type: ...` as the server's does.
  - `SETTING_KEYS`, the declared setting ids, used to spot unknown keys. A test compares it with `extension/package.json`. From now on a new setting is added to this list by hand and the schema of 3.7 is generated again; the two tests' failure messages say so, because other work adds settings without knowing about either.
- `crates/clippings/src/main.rs`: `load_config` takes the roots and the `--no-config` flag, performs discovery, calls `config_file::load`, takes `Settings::core()`, then applies the flags. It holds the old-shape fallback. `Scan` and `Watch` gain `--no-config`.
- The server (`crates/clippings-core/src/server/`) does not change.

### 5.3 Extension

- New `extension/src/config/configFile.ts`, pure: names, key normalisation, the allowed-key and light type check (JSON type and enum, taken from the manifest's configuration properties), the same comment and trailing-comma stripping followed by `JSON.parse`, and `locate(folders, setting, exists)`, with `candidatePaths` listing every path `locate` may probe so the caller can do the `stat` calls itself. A syntax error's position comes from a small strict JSON scan of the stripped text, run only after `JSON.parse` has thrown, because the engine gives no position for most of its messages. Reading comes in a synchronous and an asynchronous form that share the parsing. Result type: `{ path, overrides: Record<string, unknown>, warnings: string[] } | { path, error: string } | { path: undefined }`, with override keys unprefixed.
- New `extension/src/config/configFileWatcher.ts`: holds the current result, reads the file, owns the `FileSystemWatcher`s (one non-recursive pattern per workspace folder covering the four names, or one for the explicit path), debounces, logs the lines of 3.4, and raises `onDidChange`. The first load at activation is synchronous, so the first configuration sent in `initialize` already includes the file; reloads are asynchronous (`fs.promises`), so a slow or network file system never blocks the extension host from a watcher callback. Each reload takes a number, and a read that a later reload has overtaken is dropped. The debounce is a small pure class with an injectable timer, so it has a unit test.
- `config/configuration.ts`: `ConfigurationSources` gains an optional `overrides: Record<string, unknown>`; absent means none, so existing callers are unchanged. `buildConfiguration` copies each group and then sets each override at its path (`tree.buttons.reveal` sets `tree.buttons.reveal`). Everything that reads `sync.current` then sees effective values with no further change.
- `config/read.ts`: `readSources` takes the overrides from the watcher. `affectsServer` is unchanged.
- `config/writes.ts`: `SettingWriter.write` refuses a key the file overrides (3.6) unless the caller passes `{ force: true }`, which the importer does.
- `commands/filters.ts` reads `filtering.scopes` from `sync.current` instead of `getConfiguration`, so scopes set in the file are honoured.
- `commands/server.ts`: registers `clippings.openConfigFile`.
- `extension.ts`: builds the watcher before `ConfigurationSync`; on `onDidChange` calls `sync.push()`, restarts the server if `general.schemes` changed, and resets expansion as the settings listener does when `tree.expanded` changed.
- `package.json`: the setting, the command, `restrictedConfigurations`, `jsonValidation`, `languages`. New `schemas/config-file.schema.json`.

### 5.4 Data flow in the editor

1. Activation: locate and read the file synchronously, log the result.
2. `ConfigurationSync` reads settings, applies overrides, attaches view state; the object goes out in `initialize`.
3. A watcher event, after the debounce: reload, log, `sync.push()` sends `clippings/configure`.
4. The server diffs and acts (design 6.3).

## 6. Workspace trust

The file is loaded in untrusted workspaces. It can set only what `.vscode/settings.json` can already set there: the single setting restricted in an untrusted workspace, `server.path`, cannot be set from the file at all. Refusing the file would make Restricted Mode show different todos for no gain in safety.

`clippings.configFile` is itself restricted, because a workspace value could point outside the workspace. In an untrusted workspace VS Code ignores its workspace value, so the user's own value or auto-detection applies. Granting trust triggers a reload.

## 7. Errors and edge cases

A file is invalid when it cannot be read, is over 1 MiB, has a syntax error, has a top level that is not an object, or gives an allowed key a value of the wrong type.

- **Editor, invalid file:** nothing from that read is applied. The overrides from the last good read in this session stay; at startup that means settings only. This follows the server's rule for an unreadable configuration (design 10.1) and avoids a rescan each time a half-typed file is saved. One warning message per distinct problem, "Clippings: <file name> is invalid: <problem>. Keeping the previous configuration.", with Open Config File and Show Log actions; syntax errors always carry line and column (5.3). Fixing the file clears the state silently. The "already shown" memory is also cleared when the file goes away or a different file comes into use, so an invalid file that is deleted and comes back with the same error warns again. If a different file comes into use and is invalid at first sight, the overrides of the old file are dropped: "the last good read" means the last good read of the file in use.
- **Editor, type error the light check misses:** the server rejects the object and reports it through `clippings/status`, exactly as for a bad value in `settings.json`.
- **CLI, invalid file:** exit with a non-zero status and the message on stderr. A CI job must not pass on a config it could not read.
- **Unknown and disallowed keys:** a warning on both sides, never an error, so a file written for a newer Clippings still loads on an older one.
- **Invalid regex or glob in the file:** handled as today. The server reports it in status; the CLI fails with `invalid regex`.
- **Several candidates:** covered by 3.2; the ignored ones are logged, not shown as a message.
- **Empty object or empty file:** an empty object is valid and overrides nothing. An empty file is a syntax error.
- **The config file as scan input:** it is scanned like any other file. The dotted names are hidden files and so are skipped unless `filtering.includeHiddenFiles` is on.
- **Symlinks:** a symlinked config file is followed. The watcher watches the link's location.
- **Remote:** the extension and server both run on the remote host, so the remote copy of the file is read.

## 8. Performance

- Discovery costs at most four `stat` calls per workspace folder and one read of at most 1 MiB, once at activation and once per watcher event.
- The watchers are non-recursive root-level patterns, separate from the server's file watching.
- The 200 ms debounce folds editor save bursts into one reload.
- A reload always sends `clippings/configure`; the server's diff makes an unchanged configuration a no-op and limits full rescans to changes in rescan-trigger keys.
- The CLI adds four `stat` calls per root and one small read before the scan.

## 9. Testing

- **Shared fixtures:** `tests/fixtures/config-files/` holds pairs of an input file and the expected result (normalised overrides and warnings, or an error). A Rust unit test and an extension unit test both run every pair, which keeps the two loaders in step. Cases: comments, trailing commas, comment markers inside strings, both key spellings, the duplicate-key rule, disallowed keys, unknown keys, `$schema`, wrong types, non-object top level, empty file.
- **Rust unit tests** in `config_file.rs`: `strip_jsonc` keeps offsets, `find` order across names and directories, `SETTING_KEYS` equals the manifest's keys.
- **CLI tests** in `crates/clippings/tests/cli.rs`: auto-detection in a root; first root wins; current-directory fallback; `--config` beats auto-detection; `--no-config`; `--hidden` over the file; invalid file exits non-zero and names the key; unknown key warns and succeeds; the old flat shape still works with a warning; `watch` picks the file up.
- **Extension unit tests:** `configFile.test.ts` (locate, including multi-root and `configFile` forms; validation; the position of syntax errors the engine gives no position for), `debounce.test.ts` (a delete followed by a create inside the delay is one reload), `configuration.test.ts` (overrides applied to groups and to client-only keys), `writes.test.ts` (blocked write and `force`), `manifest.test.ts` (new setting, command, restricted list, schema not stale).
- **Extension integration test** `configFile.test.ts`: creating the file changes the tree; editing it rescans; deleting it restores settings; an invalid edit keeps the previous tree and raises the warning; an invalid file that is deleted and comes back warns again; a save by rename never shows the overrides gone; `addTag` is refused for an overridden key; `openConfigFile` opens the file in use.
- Trust behaviour is covered by unit tests, as elsewhere (design 12.5).

Documentation: the README gains a section on the file and the CLI flags. `README.md` and `extension/README.md` must receive the identical change.

## 10. Decisions

1. **The client loads the file in the editor; the CLI has a second loader in Rust.** Rejected: the server loads it and reports the effective settings back. That needs a new server-to-client message and a protocol bump, and the client needs effective values before the server starts (`general.schemes`) and for client-only keys. Shared fixtures cover the risk of two loaders drifting.
2. **Keys are setting ids, prefix optional; no nested-object form.** Rejected: also accepting `{"general": {"tags": []}}`. One spelling that copies straight from `settings.json` is easier to document and to give a schema.
3. **A key replaces the whole value; objects are not merged.** Rejected: merging object settings as VS Code does across scopes. Replacing makes the file the single source for that key in both the editor and CI. Cost: setting `highlights.customHighlight` in the file drops the default icons for `BUG`, `FIXME` and the rest unless they are repeated.
4. **The file overrides settings, and view state overrides the file.** Rejected: user settings over the file. The file exists to make a project consistent; clicked view state is a personal, per-workspace choice the design already ranks above settings.
5. **One file per window; the first workspace folder that has one wins.** Rejected: merging files from every folder, or per-folder configuration. The server has one configuration, and merging hides which file set what.
6. **A non-empty `configFile` that does not exist loads nothing.** Rejected: falling back to auto-detection. An explicit path that silently resolves to another file is harder to debug than a warning.
7. **No setting to switch auto-detection off in the editor.** Rejected: a `clippings.useConfigFile` boolean. No existing workspace has these files, so nothing changes for current users, and the file is opt-in by creating it. The CLI does get `--no-config`.
8. **`server.path`, `server.logLevel`, `server.threads`, `trace.server` and `configFile` cannot be set from the file.** Rejected: allowing every `clippings.*` key. A checked-in file must not choose the binary to run or bypass the approval prompt, nor decide how many cores a teammate's machine gives to a scan.
9. **Loaded in untrusted workspaces; `configFile` becomes a restricted setting.** Rejected: ignoring the file until trust is granted. Workspace settings already carry the same keys in Restricted Mode.
10. **Editor keeps the last good configuration on an invalid file; the CLI fails.** Rejected: falling back to settings only in the editor (a full rescan on every half-typed save), and warning-and-continue in the CLI (CI would pass on the wrong configuration).
11. **Unknown keys warn and never fail.** Rejected: strict failure in the CLI. Older binaries should accept files written for newer versions.
12. **CLI discovery: each root, then the current directory; no walk up to parents.** Rejected: searching ancestors, which matches neither the editor nor a predictable CI layout. The current directory covers `clippings scan src` run from the repository root. This is the one place the CLI looks somewhere the editor does not.
13. **The old flat `--config` shape keeps working, with a deprecation warning.** Rejected: breaking it. It is cheap to detect (no dotted keys) and existing scripts keep running.
14. **Commands refuse to write a setting the file overrides.** Rejected: writing to settings anyway (the click appears to do nothing) and editing the file (loses comments and changes shared configuration on a click).
15. **Hand-written comment stripping on both sides, no JSONC dependency.** Rejected: a JSONC crate and an npm package. The same small algorithm on both sides gives the same accepted syntax and true error positions. In the editor the position itself comes from a hand-written JSON scan, not from the `JSON.parse` message. Rejected: reading the position out of the engine's message, which has none for an unexpected token; and telling the user to look in the Problems panel, which helps only for the four auto-detected names.
16. **Schema and `jsonc` association shipped with the feature.** Rejected: leaving the file unvalidated. A generated schema is the cheapest way to catch typos while editing; it can be dropped or deferred without affecting the rest.
17. **No config file path in the `scan --json` report.** Rejected: adding a `configFile` field. The stderr log line is enough, and the report shape stays stable.
