# Compound files design: embedded documents and whole-notebook scanning

Status: draft for review, 2026-12-25.
Extends `2026-09-23-clippings-design.md` ("the base spec"). The base spec's non-goal "no new features beyond todo-tree" is lifted for this work.
Builds on the detection plan's comment-syntax work (`2026-12-25-detection-design.md`). Section 3 states what this spec needs from it and, since the two were reconciled, the names it is provided under. In the epic's order (`docs/superpowers/plans/2026-12-25-epic-roadmap.md`) detection lands first.

## 1. Goal and non-goals

A compound file holds several pieces of text that each have their own comment syntax. This spec covers two kinds:

1. **Embedded documents.** Vue, Svelte, Astro and HTML files are split into regions (`<script>`, `<style>`, frontmatter, the surrounding markup) and every todo uses the comment syntax of the region it starts in. Users can describe further formats with `clippings.languages.embeddedDocuments`.
2. **Whole notebooks.** A `.ipynb` file found by a workspace scan is parsed and scanned cell by cell. Each todo points at its cell and its line inside that cell, whether or not the notebook is open.

What happens today, checked by running `clippings scan --json` on a scratch workspace:

- A `.vue` or `.svelte` file is scanned as one text with the HTML syntax. `/* TODO block in script */` inside `<script>` gives the label text `block in script */`, and continuation lines in a script keep their `//`. `.astro` has no syntax at all.
- A `.ipynb` on disk is scanned as raw JSON text. Todos are found, but with JSON line numbers, labels such as `cell one\n",`, and matches inside cell **outputs**. Clicking one opens the notebook without going to the cell. Only open cells give correct results, and they use the notebook's path to pick a syntax, which finds none.

Non-goals:

- No region is ever hidden from the scanner. Regions choose a comment syntax; they do not filter matches. Every todo found today is still found.
- No general HTML, JSX or Markdown parser. Fenced code blocks in Markdown, `{ ... }` expressions in Astro and Svelte markup, and `%%` cell magics are not regions.
- No LSP notebook synchronisation (`notebookDocument/*`). Open cells keep arriving as text documents through `general.schemes`.
- nbformat 3 and older, and other notebook formats (`.rmd`, `.qmd`, Jupytext scripts).
- No new commands, menus, keybindings or tree buttons.

## 2. User-visible behaviour

### 2.1 Setting

One new setting, in the **Languages** group placed after Regex in the settings UI. The detection spec creates that group for `clippings.languages.customPatterns`; this setting joins it. Window scope, like the others.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `clippings.languages.embeddedDocuments` | array of descriptor objects | `[]` | Formats whose files are scanned per region, added to the built-in ones |

A descriptor:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | string, required | | Name of the descriptor. A user descriptor with a built-in's `id` replaces it. |
| `extensions` | string array | `[]` | File extensions, compared without the dot and ignoring case |
| `languageIds` | string array | `[]` | VS Code language IDs, used for open documents |
| `baseLanguage` | string | `""` | Language of the text outside every region. Empty means no comment syntax. |
| `extraBlockComments` | array of `[open, close]` string pairs | `[]` | Block comment markers added to the base language, tried before its own |
| `frontmatter` | object `{ start, end, language }` | none | A region that begins on the first non-blank line if that line is exactly `start`, and runs to the next line that is exactly `end` |
| `regions` | array of region objects | `[]` | Element regions |

A region:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `element` | string, required | | Element name, compared ignoring ASCII case |
| `language` | string | the base language | Language when no attribute decides it |
| `languageAttribute` | string | none | Attribute whose value names the language, e.g. `lang` |
| `typeAttribute` | string | none | Attribute holding a MIME type or keyword, e.g. `type` |
| `typeAliases` | object, string to string | `{}` | `typeAttribute` values mapped to languages |
| `rawText` | boolean | `false` | Content ends at the first closing tag and nested same-name tags are not counted, as HTML does for `script` and `style` |

A language is named by a VS Code language ID or a file extension without its dot (`typescript` or `ts`). At least one of `extensions` and `languageIds` must be non-empty. The first matching descriptor wins, with user descriptors before built-in ones.

Built-in descriptors:

| `id` | Extensions | Language IDs | Base | Regions |
|---|---|---|---|---|
| `vue` | `vue` | `vue` | `html` | `script` (javascript, `lang`, `type`, raw), `style` (css, `lang`, raw), `template` (base, `lang`) |
| `svelte` | `svelte` | `svelte` | `html` | `script` (javascript, `lang`, `type`, raw), `style` (css, `lang`, raw) |
| `astro` | `astro` | `astro` | `html`, plus block pair `["/*", "*/}"]` | frontmatter `---` to `---` (typescript); `script` and `style` as above |
| `html` | `html`, `htm` | `html` | `html` | `script` (javascript, `type`, raw), `style` (css, raw) |

Every built-in `script` region carries the aliases `module` → `javascript`, `text/babel` → `javascript`, `importmap` → `json`, `application/ld+json` → `json`, `text/x-template` → `html`.

To turn a built-in off, add a descriptor with the same `id`, the same `extensions` and nothing else: the file is then one region with no comment syntax. To get exactly today's behaviour for `.vue`, give it `"baseLanguage": "html"` and no regions.

There is no setting for notebooks. Whether a notebook is scanned at all stays with the existing filtering settings, e.g. `"**/*.ipynb"` in `filtering.excludeGlobs`.

### 2.2 Embedded documents

- A todo's label text, block-comment closer and continuation lines follow the region the match **starts** in. In a Vue `<script lang="ts">`, `/* TODO x */` now gives `x`, and a multi-line todo's extra lines lose their `//`.
- Positions, tree placement, decorations, navigation and export do not change. The file is still one document.
- Open documents use the same rules on the buffer text. A descriptor matches an open document by extension or by the `languageId` sent in `didOpen`, so an untitled Vue document is covered.
- Anything the detection plan adds that depends on comment syntax works per region, because it gets its syntax from the same lookup (section 3).

### 2.3 Notebooks

- A workspace scan lists the todos of every admitted `.ipynb` under one file node, as open notebooks already are. Code, markdown and raw cells are scanned. Outputs, attachments and metadata are not.
- `${line}` and `${column}` in labels and tooltips are relative to the cell, as for open cells today.
- Clicking a todo opens the notebook in the notebook editor, selects the cell and puts the cursor at the todo, following `general.revealBehaviour`.
- Under a file node, todos from a closed notebook are ordered by cell, then by position.
- When the notebook is opened its cell buffers take over, as buffers shadow disk results today (base spec 5.8). The todos stay; their node IDs change, which at most drops a selection.
- Cell syntax: a code cell uses the cell's `metadata.vscode.languageId`, else the notebook's `metadata.language_info.name`, else `metadata.kernelspec.language`, else `python`. A markdown cell uses `markdown`. A raw cell has no syntax. An open cell uses the `languageId` from `didOpen` instead of the notebook's path, which fixes the missing syntax for open cells.
- Export: a closed notebook's todo has the key `cell N line L` (`cell N line L:C` when two todos share a line), with `N` counted from 1. Open cells keep their cell-URI prefix.

### 2.4 Commands, menus, keybindings

None are added or changed. `clippings.revealInFile` accepts an optional third argument, the 0-based cell index. It is an internal command with no palette entry.

## 3. Assumptions about the detection plan

This spec needs three things from the comment-syntax work. If the detection plan provides them under other names, use those. If it does not provide one, this plan adds it in `comments.rs` in the form given here.

1. **A lookup by language name.** `comments::syntax_for_language(name: &str) -> Option<Arc<CommentSyntax>>`, accepting a VS Code language ID or an extension without the dot, ignoring case. `syntax_for(path)` stays for plain files. The fallback implementation is an alias table from language IDs to the existing extension table (`javascript` → `js`, `typescript` → `ts`, `python` → `py`, `shellscript` → `sh`, `markdown` → `md`, and so on).
2. **`CommentSyntax` values can be built at run time**, with owned strings, so that `extraBlockComments` can extend a base syntax. Today the fields are `&'static`.
3. **The scanner asks for a syntax by byte offset, not by path.** Today `scan_text`, `extract` and `strip_line_comment` take `path: &str` only to call `syntax_for`. They take a `&SyntaxMap` (section 4.1) instead. Any comment-aware matching the detection plan adds must ask the map for the syntax at the offset it is looking at, and must not cache one syntax per file.

**What the detection plan provides.** The two documents were reconciled after both were written; these are the names to use.

| Need | Provided by detection as | This spec adds on top |
|---|---|---|
| 1. Lookup by language name | `SyntaxTable::resolve(path, language_id) -> Option<&CommentSyntax>` on `ScanPattern.syntax`. Its built-in language-ID column is active only under comment-aware detection. | `SyntaxTable::for_language(&self, name) -> Option<Arc<CommentSyntax>>`: `resolve("", Some(name))` first, so `languages.customPatterns` entries can be named, then the alias table of item 1 and `resolve("x.<ext>", None)`. There is no free function `syntax_for_language` and no `syntax_for`. |
| 2. Syntaxes built at run time | `CommentSyntax { line: Vec<String>, block: Vec<(String, String)> }`, owned. | `CommentSyntax::none()` and `with_extra_blocks`. |
| 3. Syntax by byte offset | Not provided: detection's `scan_text(p, text, path, language_id)` resolves one syntax per file. | `SyntaxMap` and `scan_text_mapped(p, text, path, language_id, map)`, which `scan_text` calls with a single-entry map. The comment-aware path reads its syntax from the map: block state is computed per map entry and does not cross a region boundary. |

Also provided by detection and reused here, not re-created: `Document.language_id`, the settings struct `settings::Languages` (this spec adds `embedded_documents` to it; there is no `LanguageSettings`), `'languages'` in the client's `GROUPS`, the Languages group in the manifest, and `PROTOCOL_VERSION = 2`. This spec's planner type in `languages.rs` is also called `Languages`; the two are told apart by module path (`settings::Languages`, `languages::Languages`).

`languages.customPatterns` definitions feed the lookup in item 1, and region and cell languages can name them.

Under comment-aware detection the base language `html` resolves to detection's merged HTML syntax (`<!-- -->` plus `//` and `/* */`), so a `// TODO` in the markup of a Vue or HTML file still counts as a comment there. This is a known imprecision, biased towards keeping a todo; see the roadmap.

The `languageId` of an open document is used for two things only: to match a descriptor (section 2.2) and to give an open notebook cell its syntax (section 2.3). The syntax of any other open document is resolved exactly as it is without this work. If the detection plan has its own rule for when a language ID takes part in that lookup (for example only for `untitled` documents), that rule stays; an ordinary `file:` buffer keeps resolving by path, so its labels equal those of the file on disk.

## 4. Architecture

All parsing, region resolution and scanning happens in the Rust server. The extension gains one settings group and one branch in the reveal command. No parsing of Vue files or notebooks runs on the extension host, and the server never asks the client to open a notebook in order to scan it.

### 4.1 Rust core

**`comments.rs`** gains `SyntaxMap`: a list of `(start_byte, Arc<CommentSyntax>)` sorted by start, whose first entry starts at 0. When two entries start at the same byte, the one given later wins. `SyntaxMap::single(syntax)` covers a plain file. `at(offset)` is a binary search.

**`compound.rs`** (new) holds descriptors and the region parser.

- `Descriptors::new(user: &[serde_json::Value]) -> (Descriptors, Vec<String>)` validates each user descriptor on its own and returns warnings for the ones it drops.
- `Descriptors::find(path, language_id) -> Option<&Descriptor>`.
- `Descriptor::map(text: &[u8]) -> SyntaxMap` runs the parser.

The parser is one forward pass over the bytes:

1. If the descriptor has `frontmatter` and the first non-blank line is exactly `start`, the region runs to the end of the next line that is exactly `end`, or to the end of the text.
2. From there, look for `<`. `<!--` skips to `-->`. An opening tag whose name matches a region is read to its `>`, honouring quoted attribute values. A self-closing tag starts no region.
3. The content starts after `>` and ends before the matching `</name`. With `rawText` this is the first one. Without it, same-name opening tags in between are counted, except self-closing ones (`<template #slot />`), which have no closing tag. An unclosed element runs to the end of the text.
4. The region's language is the `languageAttribute` value if present. Otherwise the `typeAttribute` value is looked up in `typeAliases`; if it is not there and has the form `text/x` or `application/x`, the language is `x` without a leading `x-`; otherwise it is the value itself. Otherwise it is `language`, and failing that the base language.
5. A language the lookup does not know gives the region no comment syntax. The region is still scanned.

Tags and attribute names are ASCII, so the parser works on bytes and needs no decoding beyond what `scanner::decode` already does.

**`notebook.rs`** (new) parses nbformat 4 with serde into a struct that names only `nbformat`, `metadata.language_info.name`, `metadata.kernelspec.language` and, per cell, `cell_type`, `source` and `metadata.vscode.languageId`. `source` is a string or an array of strings, joined without a separator. Every other field, outputs included, is skipped by serde without being stored. The result is `Vec<Cell { index: u32, text: String, language: String }>`.

**`languages.rs`** (new) holds `Languages`, built from the settings next to the scan pattern and shared with the walker. `Languages::plan(path, language_id) -> Plan`, where `Plan` is `Notebook`, `Compound(&Descriptor)` or `Plain(Arc<CommentSyntax>)`. `Notebook` is chosen only for a path ending in `.ipynb` with no language ID, which means a file read from disk.

**`scanner.rs`**: `scan_text(p, text, &SyntaxMap)`. `todos_from_lines` receives the absolute byte offset of its slice, which grep-searcher's `SinkMatch` provides, so it can ask the map for the syntax at the match start and at each continuation line's start. `scan_file_with` takes `&Languages`:

- `Plain`: as today.
- `Compound`: read and decode, build the map, scan once. A file above `HEAP_LIMIT` is streamed with the base syntax only.
- `Notebook`: read, decode and parse; scan each cell's text with the reused searcher and the cell's syntax; set `cell` on each todo. A file above `HEAP_LIMIT` is parsed from the reader with `serde_json::from_reader`, so outputs are never held in memory.

**`model.rs`**: `Todo` gains `cell: Option<u32>`, the 0-based cell index, `None` everywhere except disk notebook results. Positions are then relative to the cell. It is serialised as `cell` and appears in `clippings scan --json`.

**`config.rs`, `settings.rs`**: the settings group `languages` (`settings::Languages`, created by detection with `custom_patterns`) gains `embedded_documents: Vec<serde_json::Value>`, default empty. `CoreConfig` gains `embedded_documents`, so a change counts as a full-rescan trigger and, through the existing rule, as a view rebuild. The elements stay untyped at this level so that one bad descriptor cannot make the whole configuration object unreadable (base spec 6.3).

**`documents.rs`, `server/mod.rs`**: `Document` stores `language_id` from `didOpen`, which is already on the wire and unused. `scan_document` calls `Languages::plan(path, language_id)`: a compound descriptor gives a region map, a notebook cell (scheme `vscode-notebook-cell`) gives the syntax for its language ID, anything else is as today. `rescan_disk_file` and `rewalk_dir` pass `Languages` through. Descriptor warnings join `clippings/status` `warnings`.

**`index.rs`**: unchanged. A notebook's disk result is one `Vec<Todo>` under its path, and open cell buffers shadow it by path as they do now.

**`view/place.rs`, `view/mod.rs`, `view/render.rs`, `view/shape.rs`, `view/export.rs`**: `TodoData` gains `cell_index: Option<u32>`. A todo with a cell index has the own key `t:c<cell>:<line>:<column>` under a file node and `t:<uri>:c<cell>:<line>:<column>` elsewhere, so cells cannot collide. The sort key gains the cell index between path and position. Render copies it into the reveal command. Export uses the key in section 2.3.

### 4.2 Protocol

No new messages. Two additions to existing payloads, mirrored in `extension/src/protocol.ts`:

- The configuration object's `languages` group (which detection adds with `customPatterns`) gains `embeddedDocuments: object[]`.
- `ViewNode.command` of kind `reveal` gains `cell: number | null`, the 0-based index of the notebook cell that `position` is relative to. `null` means `position` is in the document `uri`.

`protocolVersion` is 2, because an old client would open a notebook todo at the wrong place. The batch bumps it once, from 1 to 2: in the epic's order the detection plan makes that bump and this spec's plan leaves the number alone.

### 4.3 Extension

- `package.json`: the `clippings.languages.embeddedDocuments` contribution with the schema in section 2.1.
- `config/configuration.ts`: `languages` joins `GROUPS`, so the group is sent as VS Code resolves it.
- `tree/items.ts`: passes `command.cell` as the third argument of `clippings.revealInFile`.
- `tree/open.ts`: when `cell` is a number, `revealInFile` calls `vscode.workspace.openNotebookDocument(uri)` and `vscode.window.showNotebookDocument(notebook, { selections: [new NotebookRange(cell, cell + 1)] })`, then `vscode.window.showTextDocument(notebook.cellAt(cell).document, { selection })` and flashes the line. Whether `showTextDocument` focuses a cell editor reliably at the `engines.vscode` floor (1.91.0) is to be confirmed by the integration test; the fallback is to stop after selecting the cell.
- `README.md` and `extension/README.md`: the new setting and the notebook behaviour, changed identically in both.

### 4.4 Data flow

Walk: path → `Languages::plan` → region map or cell list → scan → `FileResult` → index → view → `ViewNode` with `cell`. Click: `ViewNode.command` → `clippings.revealInFile(uri, position, cell)` → notebook opens → its cells arrive by `didOpen` → buffer results shadow the disk result.

## 5. Edge cases and error handling

- **Invalid descriptor** (missing `id`, no `extensions` or `languageIds`, wrong field type, empty `element`, an empty frontmatter `start` or `end`): the descriptor is skipped, the others apply, and `clippings/status` carries a warning such as `languages.embeddedDocuments[1] (id "mdx"): regions[0].element is required`.
- **Two user descriptors with one `id`**: the later one wins, with a warning.
- **Malformed markup**: the parser never fails. An unclosed tag, comment or frontmatter runs to the end of the text.
- **A multi-line match that crosses a region boundary**: the tag text uses the syntax at the match start, and each continuation line the syntax at its own start.
- **`<script>` inside an HTML comment** is not a region. `</script>` inside a JavaScript string ends the region, as it does in a browser.
- **`.ipynb` that is not valid nbformat 4** (invalid JSON, merge-conflict markers, nbformat 3, a non-notebook file): scanned as plain text, which is today's behaviour, with a debug log line. Todos are kept and none carries a cell.
- **Unknown `cell_type`, or a cell without `source`**: the cell is skipped. Indexes still count every cell, so they match VS Code's.
- **A `.ipynb` opened in the text editor** arrives as a `file:` document. It is scanned as plain text so decorations fit that editor, and it shadows the disk result while open.
- **Stale cell index**: the notebook is dirty, or changed on disk after the scan. The client clamps: if the index is past the last cell it shows the notebook without a selection, and if the line is past the cell's end it selects the cell only.
- **`workspace only` mode with the notebook open**: the tree shows the disk result, so todos follow the saved file, as for any other file in this mode.
- **Notebook cells of an untitled notebook** have no file on disk. They are handled as today.
- **Encoding**: BOMs and UTF-16 are handled by `scanner::decode` before parsing. A notebook above `HEAP_LIMIT` is read as UTF-8 only.
- **Problems panel** (`2026-12-25-problems-panel-design.md`): a todo with a cell index gets no diagnostic. Its positions are relative to the cell, and a diagnostic can only be published for the `.ipynb` file's URI, where they would point at the wrong text. Open cells are documents of their own and are listed as before.
- **Todo actions** (`2026-12-25-todo-actions-design.md`): a closed notebook's todo node is not offered Copy, Edit, Remove or Export as issue. Those act on a document, and a cell has none until the notebook is open. Once it is open, the cell buffers take over and the actions work on them.
- **Scan progress** (`2026-12-25-scan-progress-design.md`): a compound file or a notebook counts as one scanned file.

## 6. Performance

- The base spec's target holds: a cold scan within 1.25 times ripgrep's time on the same files. Plain files pay one extension lookup per file, which they already pay per todo.
- A compound file costs one extra linear pass to find regions. A file whose pattern has no match still pays it; if the benchmark shows that this matters, the map can be built lazily on the first match, since `Descriptor::map` is a pure function of the text.
- A notebook is parsed once per scan at serde_json speed. Outputs are skipped, not stored, so memory follows the size of the sources. Cells reuse the worker's searcher.
- No prefilter runs the pattern over the raw JSON to skip parsing. JSON escaping changes the text, so a miss there does not prove there is no match.
- Typing in a compound buffer rebuilds its map on each debounced buffer scan. It is linear in the buffer and runs on the server.
- A benchmark case is added: 1,000 `.vue` files with todos, 1,000 `.vue` files of the same size with regions but no todo (the case the lazy map would help), and 100 notebooks with large outputs, each compared with the same files scanned as plain text.

## 7. Testing

- **Rust unit tests**, in each module: the region parser (attributes with both quote styles and none, self-closing tags, comments, nested `template`, unclosed elements, case, frontmatter present, absent and unclosed, `type` resolution, unknown languages); descriptor validation and override by `id`; `SyntaxMap::at` at boundaries; notebook parsing (string and array `source`, the language fallback chain, unknown cell types, outputs ignored, invalid JSON, nbformat 3); the scanner with a map (closer stripped per region, extra lines per region, a match crossing a boundary); node IDs, sort order and export keys for cell todos; change classification for `languages.embeddedDocuments`.
- **Golden tests**: `tests/fixtures/workspace/` gains `component.vue`, `widget.svelte`, `page.astro`, `index.html` and `analysis.ipynb` (two code cells, one markdown cell, a todo inside an output that must not appear). The scan and view snapshots are regenerated and reviewed.
- **Protocol integration tests** (`crates/clippings-core/tests/server.rs`): a closed notebook's todo node carries `cell`; opening its cells replaces the disk result without duplicates; closing them restores it; a configure with a bad descriptor gives a status warning and keeps the others; a configure that changes descriptors rescans.
- **Extension tests**: a unit test that `languages` is in the configuration object; in `notebook.test.ts`, the tree lists a notebook's todos before it is opened, and clicking one opens the notebook with the right cell selected and the cursor on the todo's line.
- **Parity oracle**: the changed labels in compound files are added to its allow file.

## 8. Decisions

1. **Regions choose a syntax and never hide text.** Rejected: skipping regions whose language is unknown, as better-todo-tree's `maskWhenUnresolved` does. Clippings matches the user's regex over the whole file today, and hiding text would lose todos that existing users see.
2. **One scan per file with a syntax lookup per match.** Rejected: scanning each region as its own text. That needs offset shifting, breaks multi-line matches at boundaries and runs the searcher several times per file.
3. **Notebooks are parsed in the server from disk.** Rejected: opening each notebook with `openNotebookDocument` on the extension host, as better-todo-tree does. That puts work proportional to the workspace on the extension host and loads every notebook into VS Code.
4. **Cell-aware scanning is always on, with no setting.** This changes results for existing users, against the general rule of keeping today's behaviour by default. The reason is that today's raw-JSON results are wrong: wrong lines, escaped labels, matches in outputs, and a click that cannot reach the cell. Rejected: a `clippings.languages.notebooks` switch defaulting to raw scanning.
5. **Built-in descriptors are always on, and are overridden by `id`.** The only visible change is cleaner label text in `.vue`, `.svelte`, `.astro` and `.html` files. Rejected: a separate enable setting, and a `disabled` field on descriptors.
6. **A simpler descriptor shape than better-todo-tree's.** No `parser` field, no attribute predicates, no filename globs, no wrapped regions. Rejected: copying its schema for drop-in compatibility. The importer only handles `todo-tree.*` keys, which have no such setting, and one parser does not need a parser registry.
7. **Astro `{/* ... */}` comments are handled by an extra block-comment pair on the base syntax**, not by parsing `{ ... }` expressions as JavaScript regions. Rejected: an expression parser, which needs brace matching through strings and template literals.
8. **HTML is a built-in descriptor.** The task names it, and inline `<script>` blocks have the same problem as Vue's. Rejected: leaving HTML as one region.
9. **Bad descriptors are skipped one by one.** Rejected: typed deserialisation of the whole setting, which under base spec 6.3 would make one typo keep the previous configuration for every setting.
10. **A notebook that does not parse falls back to a plain-text scan.** Rejected: showing nothing. The fallback is exactly today's behaviour and never drops a todo without saying so.
11. **Reveal carries a cell index, and the client finds the cell.** Rejected: the server producing `vscode-notebook-cell:` URIs. VS Code builds their fragments from internal cell handles, which the server cannot know for a closed notebook.
12. **Cell todos sort by cell for closed notebooks only.** Open cells keep today's order by position and URI, because the server does not know an open cell's index. Rejected for now: LSP notebook sync, which would give the order but changes how every cell document is synchronised.
13. **Markdown and raw cells are scanned.** Open markdown cells are scanned today, and the existing integration test expects it. Rejected: code cells only.
14. **`protocolVersion` is bumped to 2** although the new field is optional. Rejected: leaving it at 1, which lets a mismatched client and server (possible through `server.path`) open notebook todos at the wrong place without any error.
