# Clippings

Clippings is a fast alternative to [Todo Tree](https://github.com/Gruntfuggly/todo-tree). It finds `TODO`, `FIXME` and other tags in your workspace, shows them in a tree and highlights them in the editor, with Todo Tree's features and settings.

A Rust language server does the scanning, indexing and tree building in its own process, so typing, saving and rescanning stay off the editor's extension host even in large monorepos. The server ships inside the extension: there is nothing else to install.

## Features

- A **TODOs** view in the activity bar, as a tree of folders and files, a flat list of files, or tags only. Group by tag or sub-tag, filter by text, and hide or show only a folder.
- **Highlights** for tags in the editor, with custom colours, icons, gutter icons and overview ruler marks per tag.
- **Problems panel** entries: todos can show in the Problems panel, as a squiggle under the tag and in Go to Next Problem (F8), with a severity per tag. Off by default.
- A **status bar** count: the total, per tag, the top three tags, or the current file.
- **Scan modes**: the whole workspace and open files, the workspace only, open files only, or the current file only.
- **File watching**: changes on disk update the tree as they happen, including changes made outside the editor.
- **Scan progress**: during a long scan the status bar, a notification or the view shows how many files have been scanned and which file the scan is on (`clippings.general.showScanningProgress`).
- **Never-index list**: build output and dependency folders such as `node_modules`, `target` and `.next` are never scanned (`clippings.filtering.builtInExcludes`).
- Optional comment-aware detection, whole-word tags and custom comment syntax per language.
- Go to next and previous todo, reveal the current file in the tree, and export the tree to text or JSON.
- Multi-root workspaces, Remote-SSH, WSL and dev containers: the server runs where the files are.

## Coming from Todo Tree

Settings live under `clippings.*` with Todo Tree's names and defaults below the prefix, so `todo-tree.general.tags` becomes `clippings.general.tags`. When Clippings finds Todo Tree settings it offers to import them; run **Clippings: Import Settings from Todo Tree** to import them at any time.

Todo Tree's `ripgrep.*` settings have no equivalent, because Clippings does not run a ripgrep binary, and `general.debug` is replaced by `clippings.server.logLevel`. Disable Todo Tree while you use Clippings, or both will highlight the same tags.

## Settings

The most used settings:

| Setting | Default | Meaning |
|---|---|---|
| `clippings.general.tags` | `BUG`, `HACK`, `FIXME`, `TODO`, `XXX`, `[ ]`, `[x]` | the tags to find |
| `clippings.regex.regex` | comment prefixes followed by `($TAGS)` | the regular expression that finds a tag |
| `clippings.regex.commentAware` | `false` | count a tag only as the first token of a real comment for the file's language, or of a Markdown list item |
| `clippings.regex.wholeWord` | `false` | match tags as whole words, so `BUG` does not match inside `DEBUG` |
| `clippings.regex.wholeWordByTag` | `{}` | whole-word matching per tag, e.g. `{ "BUG": true }` |
| `clippings.languages.customPatterns` | `[]` | comment syntax for languages Clippings does not know |
| `clippings.highlights.customHighlight` | icons per tag | colours, icons and highlight type per tag |
| `clippings.filtering.excludeGlobs` | `**/node_modules/*/**` | globs of files to leave out |
| `clippings.filtering.builtInExcludes` | 25 build and dependency folders | folder names never scanned |
| `clippings.tree.scanMode` | `workspace` | which files to scan |
| `clippings.general.statusBar` | `none` | what the status bar shows |
| `clippings.general.showScanningProgress` | `status bar` | where scan progress shows: `none`, `status bar`, `notification`, `tree` or `all` |
| `clippings.general.problems` | `none` | show todos in the Problems panel: `open files` or `workspace` |
| `clippings.server.path` | empty | a server binary to use instead of the bundled one |
| `clippings.server.logLevel` | `info` | the server's log level in the Clippings output channel |

Every setting is described in the Settings editor under **Extensions > Clippings**.

To list todos in the Problems panel, set `clippings.general.problems` to `open files` or `workspace`. Every todo is an information entry unless its tag has a `problemSeverity` (`error`, `warning`, `information`, `hint` or `none`) in `clippings.highlights.customHighlight` or `clippings.highlights.defaultHighlight`. `hint` shows only in the editor, and `none` leaves the tag out. In `workspace` scope, unopened files are listed up to 5,000 todos.

### Comment-aware detection

With `clippings.regex.commentAware` on, a tag counts only when it is the first token of a comment for the file's language, or of a Markdown list item, so `TODO = 1` in code is no longer a todo. It applies only while `clippings.regex.regex` is the default; with a custom regex the setting has no effect. Files whose language Clippings does not know are still matched by the regex. Comment-aware detection also matches tags as whole words, unless `clippings.regex.wholeWordByTag` says otherwise for a tag.

`clippings.languages.customPatterns` teaches Clippings the comment syntax of a language it does not know, or corrects one it does:

```json
"clippings.regex.commentAware": true,
"clippings.regex.wholeWordByTag": { "BUG": true },
"clippings.languages.customPatterns": [
  { "languageIds": ["bicep"], "extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]] },
  { "filenames": ["Justfile"], "filenameGlobs": ["*.just"], "lineComments": ["#"] }
]
```

A `languageIds` entry applies to files on disk through the file associations of the extensions installed where Clippings runs, and through `files.associations`. In a remote window (SSH, WSL, containers) a language extension installed only on the local side is not seen, so name the files with `extensions`, `filenames` or `filenameGlobs` there.

## Platforms

The extension is published per platform, each with its own server: Windows x64 and Arm64, Linux x64, Arm64 and Armhf (glibc 2.28 or later), Alpine Linux x64 and Arm64, and macOS Intel and Apple silicon. VS Code installs the right one.

A universal package without a server also exists. It works only when `clippings.server.path` points at a server you built yourself from the [Clippings repository](https://github.com/GeorgeIpsum/clippings) with `cargo build --release -p clippings`.

## Troubleshooting

Run **Clippings: Show Log** to open the Clippings output channel, and **Clippings: Restart Server** to restart the server. Set `clippings.server.logLevel` to `debug` for more detail.

Run **Clippings: Export Scan Diagnostics** to open a JSON snapshot of the scan state: roots, the settings in effect, counts, timings and recent errors. Attach it to a bug report. It works when the server is not running, and nothing is sent anywhere. Paths under your home directory are shown with `~`, and the rest is not redacted, so read it before you share it.

## License

MIT
