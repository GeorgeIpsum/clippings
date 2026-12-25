# Todo actions design: insert, copy, edit, remove, export as issue markdown

Status: draft, awaiting written-spec review.
Author: Ibrahim Saberi, with Claude.
Extends: `2026-09-23-clippings-design.md` ("the base spec"). Section numbers such as §5.12 point into it.
Part of the 2026-12-25 epic; `docs/superpowers/plans/2026-12-25-epic-roadmap.md` gives the order. This spec lands after the detection and compound-files specs and uses their comment-syntax interface (§3.3).

## 1. Summary

Clippings gets five commands that act on a single todo: insert a new one at the cursor, copy, edit or remove an existing one from the tree, and export one as GitHub issue markdown, optionally laid out in one of the repository's issue templates.

The base spec's non-goal "no new features beyond todo-tree" is lifted for this work by the owner. These are new features and are listed under "New behaviour" in §11.2 when implemented.

### Goals

1. Every edit lands exactly on the comment the user picked, or does nothing and says so. A stale tree never causes a wrong edit.
2. The server decides what a comment is, where it starts and ends, and what the issue markdown says. The extension shows prompts and applies results.
3. No cost on the scan, index or view-diff paths. Everything here runs on demand for one file.

### Non-goals

- Calling the GitHub API, storing or asking for credentials, or opening a pre-filled `issues/new` URL. The export only produces markdown.
- Other trackers (GitLab, Jira, Trello) and other export formats.
- Bulk actions on several todos, folders or tags.
- Changing a multi-line todo's continuation lines through Edit.
- Editor context-menu entries and code actions.
- The legacy single-file template `.github/ISSUE_TEMPLATE.md` and `config.yml` contact links.

## 2. User-visible behaviour

### 2.1 Commands

Category `Clippings` for all, as in §7.1.

| Command id | Title | Where |
|---|---|---|
| `clippings.insertTodo` | Insert TODO | palette, keybinding |
| `clippings.copyTodo` | Copy TODO | todo context menu |
| `clippings.editTodo` | Edit TODO... | todo context menu |
| `clippings.removeTodo` | Remove TODO | todo context menu |
| `clippings.exportIssueMarkdown` | Export as GitHub Issue Markdown | todo context menu, palette |

**Menus.** `view/item/context`, each with `when: view == clippings-view && viewItem == todo`, in a new first group: `0-todo@1` copy, `0-todo@2` edit, `0-todo@3` remove, `0-todo@4` export. `commandPalette` hides `copyTodo`, `editTodo` and `removeTodo` with `when: false`, as the folder filter commands are hidden today.

**Keybinding.** `clippings.insertTodo`: `ctrl+k t`, `cmd+k t` on macOS, `when: editorTextFocus && !editorReadonly`. This is the extension's first keybinding. The implementation plan must check the chord against VS Code's default keybindings at the `engines.vscode` floor and at stable before shipping; it was chosen from memory, not verified.

**Context value.** Todo nodes get `contextValue: "todo"` (today: none). Extra-line, tag, sub-tag and status nodes stay without one. Existing menu entries test only `folder` and `file`, so nothing else changes.

### 2.2 Settings

A new settings group "Actions" directly before "Server", which stays last. On `main` today that is Actions at order 7 and Server at 8; with the Languages group the detection spec adds after Regex, it is Languages 7, Actions 8, Server 9. All window scope.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `clippings.actions.insertFormat` | string | `"${tag} "` | Text placed inside the comment by Insert TODO. `${tag}` and its `:uppercase`, `:lowercase`, `:capitalize` forms expand as in `tree.labelFormat`. The cursor lands at its end. Example: `"${tag}(me): "`. |
| `clippings.actions.issueTitleFormat` | string | `"${tag}: ${after}"` | Issue title. All `tree.labelFormat` placeholders work. |
| `clippings.actions.issueContextLines` | integer, 0 to 20 | `3` | Lines of code shown before and after the todo in the issue body. |
| `clippings.actions.issueDestination` | enum `document`, `clipboard`, `document and clipboard` | `document` | Where the export goes. |
| `clippings.actions.issueTemplates` | enum `ask`, `never` | `ask` | `ask`: when the repository has issue templates, offer them. `never`: always export without a template. |

No existing setting changes meaning or default.

### 2.3 Insert TODO

1. Acts on the active text editor; with none, it does nothing.
2. Quick pick titled `Insert TODO` listing `general.tags` in configured order, with the tag last inserted in this workspace moved to the top. One configured tag skips the pick. With no tags configured the command inserts `TODO` without a pick, because that is the tag the server scans for when the list is empty.
3. The server composes the comment for the document (§3.2). Examples with the defaults: `// TODO ` in `a.ts`, `# TODO ` in `a.py`, `<!-- TODO  -->` in `a.html` with the cursor before the closer.
4. Inserted at the primary selection's start; the selection is not replaced. If the text before the cursor on that line is not blank and does not end in whitespace, one space is put first. Other cursors are left alone.
5. The document is not saved.
6. If the server reports the result would not match the current regex, the comment is still inserted and one information message per session says `Clippings: the inserted comment does not match clippings.regex.regex, so it will not appear in the tree.`

### 2.4 Copy, Edit, Remove

Each asks the server for the todo's details (§3.3), which carry three spans of the document, each a range plus the text the server saw there:

- **comment**: the whole comment. Starts at the match start, moved left over a comment leader of the file's syntax when the regex did not include it. Ends at the end of the match's last line without trailing whitespace, including a block closer.
- **edit**: from the tag's start to the end of the comment text on the match's first line, excluding a block closer and the whitespace before it. Without a tag range it starts at the match's first non-blank character.
- **remove**: what deleting the comment should take away. If only whitespace surrounds the comment on its lines, the whole lines with their line terminator. Otherwise the comment plus the whitespace run between it and the code before it; for a block comment followed by code, the whitespace after the closer instead when nothing precedes it. If the comment begins with a block opener whose closer is not on the match's last line, `remove` equals `edit` plus the whitespace before it, so the block stays closed.

**Copy** writes the comment span's text to the clipboard. No message.

**Edit** shows an input box titled `Edit TODO`, pre-filled with the edit span's text (`TODO fix the thing`), with the part after the tag selected. Empty input is rejected with `Use Remove TODO to delete the comment.` Unchanged or cancelled input does nothing. Otherwise the edit span is replaced with the trimmed input. The tag may be changed this way.

**Remove** deletes the remove span. There is no confirmation.

**Applying an edit** (Edit and Remove): the client opens the document with `openTextDocument`, checks that the document's text in the span's range equals the span's text, refuses if the document has unsaved changes, and otherwise applies one `WorkspaceEdit` and saves the document. The refusal is the warning `Clippings: <file name> has unsaved changes. Save it and try again.`; no edit is made. The check is `document.isDirty`, or for a notebook cell the notebook's `isDirty`; an untitled document always counts as unsaved. So Edit and Remove only ever act on a file whose buffer equals what is on disk, and always leave it saved. The file is not revealed and focus stays in the tree.

### 2.5 Export as GitHub Issue Markdown

**Target.** From the tree: the clicked todo. From the palette: the todo under the primary cursor in the active editor, meaning the one whose match-start-to-line-end range holds the cursor, else the first one starting on that line; none gives `Clippings: no TODO on this line.`

**Template choice.** With `issueTemplates: ask`, the client asks the server for the repository's templates. If there are any, a quick pick titled `Issue template` lists `No template` first, then each template by its `name` with its file name as the description. A name that repeats in the list, or is literally `No template`, is shown as `<name> (<file name>)`, so every entry is distinct. Cancelling the pick cancels the export. No templates, or `never`: no pick.

**Title.** `actions.issueTitleFormat` applied to the todo, whitespace collapsed to single spaces, cut to 256 characters. If `after` is empty the title is `<tag> in <filename>:<line>`. A template's `title` value is put in front as written (`[Bug]: ` becomes `[Bug]: TODO: fix the thing`).

**Todo block.** The server's rendering of the todo, used on its own or placed in a template:

````
**TODO** at `crates/clippings-core/src/index.rs:42`

https://github.com/owner/repo/blob/<sha>/crates/clippings-core/src/index.rs#L42

```rs
<issueContextLines before, the todo's lines, issueContextLines after>
```
````

- The path is relative to the git toplevel, else to the file's tree root, else the URI's basename; `/` separators everywhere. The line is 1-based.
- The permalink line is present only when known (§3.5). A multi-line todo uses `#L42-L44`.
- The fence info string is the file's lowercased extension, and empty for a document that is not a `file:` document (a notebook cell, an untitled document); the fence is one backtick longer than the longest backtick run in the excerpt, at least three. Excerpt lines are cut at 1,000 bytes, as labels are.

**Without a template** the body is the todo block.

**Markdown template** (`*.md`): YAML front matter gives `name`, `about`, `title`, `labels`, `assignees`. The body is the template's body with the todo block replacing the first line that is exactly `<!-- clippings -->`, or put before the template body when there is no such line.

**Form template** (`*.yml`, `*.yaml`, except `config.yml`): rendered the way GitHub renders a submitted form. For each `body` element in order: `markdown` elements are skipped; every other element gives `### <attributes.label>` and a value. The first `textarea` element's value is the todo block. Other `textarea` and `input` elements use `attributes.value` when present, else `_No response_`. `dropdown` gives `_No response_`. `checkboxes` gives one `- [ ] <label>` line per option. A form with no `textarea` gets the todo block first.

**Output.** The document is:

```
# <title>

<!-- Issue template: <name> (<file>). Labels: a, b. Assignees: c. -->

<body>
```

The comment line appears only with a template, and its `Labels` and `Assignees` parts only when the template sets them. They are there because markdown cannot apply them.

- `document`: a new untitled document with language `markdown` holding the document, shown in the active editor group.
- `clipboard`: the body goes to the clipboard, and an information message `Clippings: copied the issue body. Title: <title>` offers `Copy Title`, which replaces the clipboard with the title.
- `document and clipboard`: both.

## 3. Architecture

### 3.1 Division of work

| Work | Side | Why |
|---|---|---|
| Comment syntax, comment composition, regex check | server | it owns `comments.rs` and the pattern |
| Finding the todo and its three spans | server | matching stays off the extension host |
| Git lookups, template discovery and parsing, title and body | server | export content is server-owned, as `clippings/export` is |
| Prompts, clipboard, untitled document, applying and saving edits | client | VS Code APIs |

### 3.2 Protocol

`PROTOCOL_VERSION` is 2. The epic bumps it once, from 1 to 2; in the epic's order the detection plan has made the bump before this work starts. Four new client-to-server requests, declared in `protocol.rs` and mirrored in `protocol.ts`:

| Method | Params | Result |
|---|---|---|
| `clippings/composeTodo` | `{ uri, languageId, tag }` | `{ text: string, cursor: number, recognised: boolean }` |
| `clippings/todo` | `{ target: TodoRef }` | `{ todo: TodoDetails or null }` |
| `clippings/issueTemplates` | `{ uri }` | `{ templates: IssueTemplate[] }` |
| `clippings/issue` | `{ target: TodoRef, template: string or null, permalink: boolean }` | `{ issue: Issue or null }` |

- `TodoRef`: `{ id: string }` for a tree node, or `{ uri: string, position: Position }` for a cursor.
- `Span`: `{ range: Range, text: string }`.
- `TodoDetails`: `{ uri, tag, subTag: string or null, after: string, comment: Span, edit: Span, remove: Span, tagLength: number }`. `tagLength` is the tag's UTF-16 length inside `edit.text`, zero without a tag, for the input box selection.
- `IssueTemplate`: `{ file: string, name: string, description: string }`. `file` is relative to the repository root, such as `.github/ISSUE_TEMPLATE/bug_report.yml`.
- `Issue`: `{ title: string, body: string, document: string }`.
- `cursor` in `composeTodo` is a UTF-16 offset into `text`.
- `permalink` is `vscode.workspace.isTrusted`; when false the server runs no git command for the request.

`ViewNode.contextValue` gains the value `todo`. A todo node of a closed notebook (one that carries a cell index, compound-files spec §4.1) does not get it, so the todo actions are not offered there. Settings gain an `actions` object: the server reads `insertFormat`, `issueTitleFormat` and `issueContextLines`; `issueDestination` and `issueTemplates` are client-only keys the server ignores, like `tree.buttons`. A change to `actions.*` triggers no server action in the §6.3 table.

### 3.3 Server

New and changed modules in `crates/clippings-core/src`:

- `actions.rs` (new, pure): `compose(pattern, syntax, format, tag)` and `spans(text, todo, syntax)`.
- `issue.rs` (new, pure apart from `Fs` reads): title, todo block, remote URL to web URL, markdown and form templates, document assembly.
- `comments.rs`: language ids are looked up with `SyntaxTable::for_language(name)`, which the compound-files spec adds on top of the detection spec's `SyntaxTable`; this spec only extends its alias table where an id is missing. It is used when the path's extension is unknown (untitled documents). No separate `syntax_for_language` function is added.
- `server/git.rs`: adds `repo_info(dir, file)` returning toplevel, HEAD commit, remote URL and the file's HEAD blob.
- `view/render.rs`: `context_value: Some("todo")` for `Kind::Todo`.
- `settings.rs`: the `Actions` struct with serde defaults.
- `server/mod.rs`: the four handlers. `handle_request` gains a deferred path: a handler may return nothing and hand a job to a worker thread that sends the response through the server's sender clone.

**`composeTodo`** is stateless; the document need not be known to the server. The syntax comes from the URI's path, then from `languageId`. The check against the scan pattern runs as a scan of that path would, so with comment-aware detection on it uses the comment rules. In a compound file (Vue, Svelte, Astro, HTML) the request has no position, so the syntax is the file's base language and not the region's. Candidates are the syntax's line leaders, then its block pairs. The text is `<leader> <format output>` plus ` <closer>` for a block pair. The first candidate whose text, on a line of its own with sample text added, the scan pattern matches with that tag wins, with `recognised: true`. If none matches, the first candidate is used with `recognised: false`. With no known syntax the text is the format output alone and `recognised` reports whether the pattern matches it.

**`todo`** resolves the target to a URI and start position: for an `id`, through the view's arena; for a cursor, directly. It then takes the text VS Code would edit — the open buffer when the server has the document, in every scan mode, else the file read through `Fs` — scans that one text with `scan_text`, and picks the todo at exactly that start (or, for a cursor, by the rule in §2.5). Not found gives `null`. The index is not consulted, so index and text can never disagree. The scan is the one the server would run for that document: a compound file is scanned with its region map, and each span uses the comment syntax of the region the todo starts in. A node of a closed notebook (a todo with a cell index) gives `null`. The file is read only for a `file:` URI and only up to the scanner's 64 MB in-memory limit; a notebook cell or other non-file document the server does not hold, and a larger closed file, give `null`. A cell URI's path is the notebook's `.ipynb` file, whose JSON is never scanned as the cell.

**`issueTemplates` and `issue`** take what they need on the main loop (todo, excerpt lines, settings) and finish on a worker thread, because they run git and read template files. When the server shuts down, a worker stops waiting on git at once and runs no further git command, so an export in flight does not delay the exit. The repository root is the git toplevel of the file's directory, else the file's tree root. Templates are the `*.md`, `*.yml` and `*.yaml` files directly in `.github/ISSUE_TEMPLATE` (directory name compared case-insensitively), sorted by file name, each at most 256 KB. The `template` parameter is matched against that listing and never joined to a path as given.

### 3.4 Client

- `commands/insertTodo.ts`, `commands/todoActions.ts` (copy, edit, remove), `export/issue.ts` (new).
- `server/connection.ts`: `composeTodo`, `todo`, `issueTemplates`, `issue`, each resolving to `undefined` with no running server, as `export` does.
- `config/clientSettings.ts`: `issueDestination`, `issueTemplates`. `config/read.ts`: `actions` joins the groups sent to the server.
- All prompts and messages go through `ui/prompts.ts`.
- Workspace storage gains `lastInsertTag`; `clippings.resetCache` clears it.
- `package.json`: the commands, menus, keybinding and settings above. `README.md` and `extension/README.md` get the same new section; they must stay identical.

Tree commands receive the node ID string, the tree's element type, and pass it as `TodoRef.id`.

### 3.5 Permalink

Only when `permalink` is true. All git calls use `std::process::Command` without a shell, in the file's directory, each with a 5 second limit: toplevel and `HEAD` from `git rev-parse`, the remote URL from `git remote get-url origin` (when there is no `origin`, the first name `git remote` prints), and the file's content at HEAD from `git cat-file`. No command that refreshes the index (`status`, `diff`) is used.

- The remote URL is accepted in the forms `https://host/owner/repo(.git)`, `ssh://git@host/owner/repo(.git)` and `git@host:owner/repo(.git)`. User names, passwords and tokens in the URL are dropped. Anything else gives no link.
- The link is `https://<host>/<owner>/<repo>/blob/<sha>/<path>` with each path segment percent-encoded, for any host.
- The `#L` anchor is added when the HEAD version has the todo's first line text at the same line number, or else at exactly one other line, whose number is then used. Otherwise the link has no anchor. The HEAD version is decoded as scanned files are (UTF-16, UTF-8 BOM) before the comparison; one that is not text gets no anchor.
- No link when: any step fails or times out, the file is not in HEAD, or the todo is in a notebook cell or a non-`file` document.

## 4. Edge cases and error handling

| Case | Behaviour |
|---|---|
| Server returns `todo: null` (tree is stale, comment gone or moved) | warning `Clippings: that TODO is no longer there.`; no edit |
| Span text differs from the document (unsaved edits the server has not seen, `workspace only` mode showing disk results, a different file encoding) | warning `Clippings: <file name> changed since it was scanned. Refresh and try again.`; no edit |
| `applyEdit` returns false, or opening or saving fails (read-only file, deleted file) | warning `Clippings: could not edit <file name>.` |
| No server running | commands do nothing, as `exportTree` does today |
| Todo in a notebook cell | copy works on the cell document; edit and remove are refused while the notebook has unsaved changes, and otherwise edit the cell and save the notebook; export uses the notebook's path with the line inside the cell, no permalink, and a fence without an info string |
| Notebook cell or other non-file document the server does not hold (scheme not in `general.schemes`, cell closed) | `todo: null`, so the warning or message of the first row; the file behind it is not read |
| Closed file above 64 MB | `todo: null`, as above; the file is not read |
| Todo of a notebook that is not open (compound-files spec) | its node has no `todo` context value, so the four tree actions are not offered; a request for it answers `todo: null`. Open the notebook and the actions work on its cells |
| Insert TODO inside a `<script>` or `<style>` region of a compound file | the comment uses the file's base language (`<!-- TODO  -->` in a `.vue` file); known limit |
| `general.tags` is empty | Insert TODO inserts `TODO`, the tag the server scans for |
| Two issue templates with the same `name` | each is listed with its file name in the label, and the chosen one is used |
| Server shuts down during an export | the worker abandons its git calls; the request gets no answer |
| Untitled document | insert uses `languageId`; export uses the URI basename, no permalink, no templates |
| Multi-line todo | comment and remove cover every line of the match; edit covers the first line; the excerpt includes all its lines |
| Regex without `$TAGS`, or a match with no tag | edit starts at the match's first non-blank character; issue title uses the format with an empty tag, trimmed of a leading `: ` |
| Two todos on one line | each has its own start, so tree actions are exact; a cursor picks by position |
| Template file with unreadable YAML or front matter | left out of the pick and logged at warn level |
| Template deleted between the pick and the export | exported without a template, with warning `Clippings: issue template not found; exported without it.` |
| Unpushed HEAD commit | the permalink is still produced and may not resolve until pushed; not detected |
| Untrusted workspace | no git commands, so no permalink; templates are still read as data |
| Remote is not GitHub or GitHub Enterprise | the GitHub-shaped link is still produced |
| Handler panics | the existing `request panicked` error response; a worker thread catches its own panic and answers with the same error |

## 5. Performance

- Scan, index, view build and view diff are untouched. The only steady-state change is `"contextValue":"todo"` in place of `null` on todo nodes.
- `clippings/todo` scans one text once per user action. For a closed file it reads that one file, and only when it is at most 64 MB, so the main loop never holds a larger read.
- `composeTodo` runs the matcher over at most a few short strings.
- Git and template reads happen only on export, on a worker thread, so a slow disk or a hung git cannot stall tree requests or scans. Nothing is cached between exports.
- No new timers, watchers or background work; "idle means idle" (§1) holds.

## 6. Testing

- **Rust unit, `actions.rs`**: composition per syntax family (line, block-only, both, none), leader choice against the default regex and a custom one, `recognised` false; the three spans for a trailing comment, a comment on its own line, first and last line of a file, CRLF, block comment with code after it, unterminated block opener, leader outside the match, multi-line match, non-ASCII text before the tag (UTF-16 columns).
- **Rust unit, `issue.rs`**: title format, empty `after`, 256-character cut; fence length; the three remote URL forms and credential stripping; anchor rules against a HEAD blob; markdown template with and without the marker line; form rendering per element type; malformed templates.
- **Rust unit, `server/git.rs`**: `repo_info` in a temporary repository and in a plain directory, as the existing `head` test does; a command past its time limit, and one cancelled by shutdown, is killed.
- **Golden files**: view snapshots regenerate for the new context value. The fixture workspace gains `.github/ISSUE_TEMPLATE/bug_report.md` and `feature.yml`; goldens that include hidden files regenerate.
- **Protocol integration (`crates/clippings/tests/lsp.rs`)**: `todo` by node id and by cursor, against an open buffer and a closed file; `null` after the buffer changes; a notebook cell that is open and one that is not; a closed file above the size limit; `issueTemplates` and `issue` over the fixture; a permalink for a file with a BOM; shutdown with an export in flight; version 1 clients are rejected.
- **Extension unit**: manifest test covers the five commands, the menu clauses, the keybinding and the five setting defaults; `protocol.test.ts` covers the new shapes; the pure parts of the client (leading-space rule, document vs clipboard choice).
- **Extension integration (`actions.test.ts`)**: insert into a `.ts` and a `.py` document with a scripted tag pick; edit and remove through the commands with a node id and scripted input, checking the file on disk; a deliberately stale node gives the warning and no change; the span check called directly with a span that does not match and with a deleted file; edit in a notebook cell; export opens an untitled markdown document with the expected title line, and with `clipboard` fills the clipboard.

## 7. Decisions

| # | Decision | Rejected alternative | Why |
|---|---|---|---|
| 1 | The server composes inserted comments from its own syntax table, extended with language ids. | Snippet variables (`$LINE_COMMENT`) or `editor.action.addCommentLine` on the client, which know every installed language. | The server can check the result against the current regex and pick a leader the regex accepts. A comment the scanner then ignores is the worse failure. Cost: languages missing from the table get bare text. |
| 2 | Tree actions re-scan the target text and the client verifies span text before editing. | Trusting the node's line and column, or sending a document version. | Works the same for open and closed files and for every scan mode; fails safe. |
| 3 | Edit and Remove are refused on a document with unsaved changes; on a clean one they apply and save. (Owner ruling, 2026-12-25, replacing "apply and leave a dirty file unsaved".) | Apply in the buffer and leave it dirty; always save (the reference extension). | The user's unsaved work is never mixed with an edit they did not type or written for them, and the tree always matches the disk afterwards. |
| 4 | Remove has no confirmation. | A modal confirm. | It is a deliberate context-menu choice on one line under version control. The owner may prefer a confirm for files not open in an editor. |
| 5 | Edit covers the tag and the text. | Text only. | Retagging (`TODO` to `FIXME`) is the most common edit, and one input box is enough. |
| 6 | Copy copies the comment as written. | The tree label, or text with path and line. | It is what a paste into code needs; Export covers the path-and-line case. |
| 7 | Copy, Edit and Remove are tree-only; Export and Insert are also in the palette. | All five in the palette acting on the cursor. | In the editor the first three are ordinary typing. |
| 8 | Insert acts on the primary cursor only. | Every cursor. | The leading-space rule differs per cursor; multi-cursor insert of a TODO is rare. |
| 9 | Keybinding `ctrl+k t` / `cmd+k t`. | The reference's `ctrl+shift+a`, which is Toggle Block Comment on Linux. | A `ctrl+k` chord is unlikely to collide; still to be verified (§2.1). |
| 10 | Default `insertFormat` is `${tag} ` with no colon. | `${tag}: `. | With the default `tree.labelFormat` a colon shows in the label as `TODO : text`. |
| 11 | The server builds the issue markdown and parses templates. | The client, with an npm YAML package. | Keeps the client a relay and makes the output testable in Rust. It adds one YAML parsing crate to `clippings-core`; the plan picks a maintained one and pins it. |
| 12 | Default destination is an untitled document; the clipboard option copies the body and offers the title. | Clipboard by default; copying title and body together. | GitHub has separate title and body fields; a document lets the user review and fill in template sections first. |
| 13 | Forms render as GitHub renders a submitted form, with the todo block in the first textarea. | Dumping the YAML, or asking the user to map fields. | The result reads like an issue filed through the form. A wrong field choice is a cut and paste away. |
| 14 | Markdown templates take the todo block at a `<!-- clippings -->` line, else at the top. | Appending at the end. | The top is where a reader looks first; the marker gives repositories control. |
| 15 | Templates are offered whenever they exist (`issueTemplates: ask`). | Opt-in. | The owner asked for the option; `never` removes the extra pick. |
| 16 | Remote is `origin`, else the first remote; no setting. | A remote setting; the current branch's upstream. | One rule covers most repositories. Fork users filing against `upstream` edit one line. |
| 17 | The line anchor is checked against the HEAD blob, not against the working tree's dirty state. | `git status` or `git diff`; always anchoring. | Insert-then-export leaves the file dirty, which would never anchor; index-refreshing commands can run repository-configured programs. |
| 18 | No pre-filled `issues/new` browser link. | Offering "Open in browser". | The owner asked for markdown instead of direct creation. It needs no credentials, so it could be added later. |
| 19 | No git at all in an untrusted workspace. | Running the read-only commands anyway, as git polling does. | Conservative for a feature that is optional there. |
| 20 | Protocol version is 2 (one bump for the whole epic). | Additive change under version 1. | An old server would answer the new requests with "unknown method"; the probe turns that into a clear mismatch error. |
