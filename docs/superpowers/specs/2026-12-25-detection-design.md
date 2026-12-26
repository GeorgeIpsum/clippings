# Detection design: comment-aware matching, whole-word tags and custom comment syntax

Date: 2026-12-25. Extends `2026-09-23-clippings-design.md` (called "the base spec" below). The base spec's non-goal "no new features beyond todo-tree" is lifted for this work.

Part of the 2026-12-25 epic. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` gives the order of the seven plans; this one lands before compound-files and todo-actions, which build on its comment-syntax interface.

## 1. Summary

Three additions to how Clippings decides what is a todo. All three run in the Rust server; the extension host only forwards settings.

1. **Comment-aware detection.** With the default regex, a tag counts only when it is the first token of a real comment for the file's language, or of a Markdown list item. Off by default.
2. **Whole-word matching.** A global switch and a per-tag override, so `BUG` does not match inside `BUGGY` or `DEBUG`. Off by default.
3. **Custom comment syntax.** `clippings.languages.customPatterns` adds to, or replaces entries of, the fixed table in `crates/clippings-core/src/comments.rs`.

### Goals

- With every new setting at its default, scan results, labels, decorations and goldens are byte-identical to today.
- One detection path serves the workspace walk, open buffers, decorations and navigation, as the base spec section 5.4 requires. A file on disk and the same file in an open buffer never disagree.
- Files without a tag cost no more than today. No per-keystroke work on the extension host.

### Non-goals

- No parser or tree-sitter. Comment detection is a small lexer over leaders, block markers and double-quoted strings.
- No embedded-language regions (script blocks in HTML, code fences in Markdown). Mixed files get a merged syntax instead (section 4.3). Regions for Vue, Svelte, Astro and HTML are the compound-files spec's work (`2026-12-25-compound-files-design.md`), which lands after this one and reads its syntaxes through this spec's `SyntaxTable`.
- No multi-line "logical comment" todos. A comment-aware todo is one line, like a default-regex todo today.
- No change to custom regexes beyond `($TAGS)` expansion under whole-word matching.
- No new commands, menus, keybindings, context keys or protocol messages.

## 2. User-visible behaviour

### 2.1 Settings

All four are window scope. The three `clippings.regex.*` settings sit in the existing **Regex** group of the settings UI. `clippings.languages.customPatterns` sits in a new **Languages** group directly after Regex, which the compound-files spec's `clippings.languages.embeddedDocuments` joins later.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `clippings.regex.commentAware` | boolean | `false` | When true and `clippings.regex.regex` is the default, a tag counts only as the first token of a comment for the file's language, or of a Markdown list item. Files whose language is unknown, and any custom regex, are matched by the regex. |
| `clippings.regex.wholeWord` | boolean | `false` | Tags expanded from `($TAGS)` match whole words only. |
| `clippings.regex.wholeWordByTag` | object, tag to boolean | `{}` | Per-tag override of whole-word matching, e.g. `{ "BUG": true, "TODO": false }`. Keys are tags exactly as spelled in `clippings.general.tags`; other keys are ignored. |
| `clippings.languages.customPatterns` | array of objects | `[]` | Comment syntax for languages Clippings does not know, or corrections to ones it does. |

A `customPatterns` entry:

| Field | Type | Meaning |
|---|---|---|
| `languageIds` | string array | VS Code language ids, e.g. `"bicep"` |
| `extensions` | string array | file extensions, with or without the leading dot, case-insensitive; `d.ts` matches `a.d.ts` |
| `filenames` | string array | whole file names, case-insensitive, e.g. `"Justfile"` |
| `filenameGlobs` | string array | globs matched against the file name only, case-insensitive, e.g. `"Dockerfile.*"` |
| `lineComments` | string array | single-line leaders, e.g. `["//", "#"]` |
| `blockComments` | array of `[start, end]` pairs | block markers, e.g. `[["/*", "*/"]]` |

All fields are optional in the schema; an entry needs at least one of the four matchers and at least one leader or block pair. Field names for the comment tokens follow VS Code's `language-configuration.json`.

Example:

```json
"clippings.regex.commentAware": true,
"clippings.regex.wholeWordByTag": { "BUG": true },
"clippings.languages.customPatterns": [
  { "languageIds": ["bicep"], "extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]] },
  { "filenames": ["Justfile"], "filenameGlobs": ["*.just"], "lineComments": ["#"] }
]
```

### 2.2 Whole-word matching

- The effective value for a tag is `wholeWordByTag[tag]` if present, else `true` when comment-aware detection is active, else `wholeWord`.
- A whole-word tag gets a word boundary `\b` on each side where the tag itself starts or ends with a word character. `TODO` becomes `\bTODO\b`; `TODO:` becomes `\bTODO:`; `[ ]` is unchanged. "Word character" is the regex engine's Unicode `\w`.
- It applies wherever `($TAGS)` is expanded, including custom regexes. A regex without `($TAGS)` is not affected.
- Tag extraction uses the same alternation, so the tree, highlights and navigation agree.
- The search itself mostly runs without the `\b`s and checks them per match (section 5). That changes the speed, not the matches.

### 2.3 Comment-aware detection

Active when `regex.commentAware` is true and `regex.regex` equals the default string exactly. `regex.regexCaseSensitive` and `regex.subTagRegex` apply as usual; `regex.enableMultiLine` has no effect while it is active.

For a file with a known comment syntax, a tag counts when all of these hold:

1. It is inside a comment: after a single-line leader on its line, or inside a block comment (which may have opened on an earlier line). A leader that starts with a word character (a custom `REM`) counts only when the character before it is not a word character, so the `REM` in `LOREM` is not a leader.
2. It is the first token of the comment text on its line. Between the leader, block opener or line start and the tag there may be only whitespace (Unicode whitespace, as `\s` in the default regex, so a no-break space is fine) and decoration characters: `*`, `!`, and repeats of the last character of the leader or opener. So `/// TODO`, `//! TODO`, `/** TODO`, ` * TODO`, `## TODO` and `;;; TODO` all count; `// see TODO` does not.
3. It is whole-word (section 2.2), unless `wholeWordByTag` turns that off for the tag.
4. The leader or opener is not inside a double-quoted string on the same line, so `"http://TODO"` is not a comment. Single quotes and backticks do not count as strings here: `'// TODO x'` is a todo.

Every comment on a line is judged by these rules, so `/* TODO a */ foo(); // FIXME b` gives two todos, as the default regex does today. A single-line comment runs to the end of its line, so nothing after its leader starts a second comment.

A marker with no tag behind it may not be a comment at all, and must not hide a real comment later on the line. Lexing goes on behind it in these cases:

- **A line leader** that is glued to the byte before it (`https://`, `'#fff'`, `$#`), or that stands between two single quotes or two backticks of the same line (`'a # b'`). So `const u = 'https://a.com'; // TODO x` gives a todo. Any other line leader ends the line, tag or no tag.
- **A block opener** that nothing closes on the line, or that stands between two single quotes or backticks and is closed only behind them. So `glob('src/*'); // TODO x` and `app.get('/*', h); /* TODO x */` each give a todo. Any other block without a tag is skipped up to its closer.

Outside a comment, a marker with a tag behind it always counts, glued or quoted, except in a double-quoted string. The rule for line leaders also holds when the block state is computed (section 3.5 step 2).

In Markdown files a tag also counts as the first token of a list item: `^[ \t]*(-|\*|\+|\d+[.)])[ \t]+` followed by the tag. That covers `- [ ]`, `1. TODO` and `* FIXME`. Other Markdown text, such as the heading `# BUG fixes`, no longer matches. A list item and a comment behind it on the same line both count: `- [ ] a <!-- TODO b -->` gives two todos.

Whether a document is Markdown is decided in the order of section 3.6. Where a language id takes part (untitled documents and notebook cells), `markdown` and `mdx` are Markdown, and any other id that names a syntax is not. An id that names no syntax, such as `plaintext`, leaves the choice to the path, so an untitled `a.md` with the id `plaintext` is Markdown. By path, the extensions `.md`, `.markdown` and `.mdx` are Markdown. A custom entry for such an extension changes what a comment is there, not the list-item rule.

What changes for a user who turns it on:

- Gone: tags at the start of a code line (`TODO = 1`), after another language's leader (`#` in C or Markdown headings, `;` outside Lisp-family and `.asm` files), after a leader inside a double-quoted string, and second "comments" inside a comment (`// TODO a # FIXME b` gives one todo). Tags inside a longer word go too (`// TODOS`), because comment-aware detection implies whole-word matching (section 2.2).
- New: tags on continuation lines of block comments (` * TODO` in a `/** */` block, a tag on its own line inside `<!-- -->`), which the default regex misses today.
- Unchanged: the todo for `// TODO text` has the same range, tag, `before`, `after`, label and decorations as today. So has a decorated leader the default regex matches: `/// TODO`, `## TODO` and `;;; TODO` still start at the last leader repeat before the tag. Files with no known syntax (`.txt`, `.json`, unknown extensions) are matched by the default regex as today, except that tags are whole-word there too.

### 2.4 Custom patterns

- A file's syntax is the first hit of: a custom entry by `filenames`, then by `filenameGlobs`, then by `extensions`, then by `languageIds`; then the built-in table. Within one level the earlier entry in the array wins. For untitled documents and notebook cells the language id comes first (section 3.6).
- A custom entry **replaces** the built-in syntax for the files it matches; it is not merged with it.
- Custom patterns apply in both detection modes. With `commentAware` off they only affect label cleanup: leader stripping on the extra lines of multi-line todos and block-closer stripping (base spec section 5.6). With it on they also decide what a comment is.
- `languageIds` work for files on disk as well as open documents (section 3.3), through the file associations the extension host can see: extensions installed where Clippings runs, and `files.associations`. Clippings is a workspace extension, so in a remote window a language extension installed only on the local side is not seen; `extensions`, `filenames` and `filenameGlobs` are the reliable matchers there. The setting description and the README say so.

### 2.5 Commands, menus, keybindings

None. The feature is settings only.

## 3. Architecture

### 3.1 Split of work

| Work | Side |
|---|---|
| Regex expansion with word boundaries, candidate search, comment lexing, syntax resolution, validation of custom patterns | server (`clippings-core`) |
| Declaring settings, forwarding the `regex` and `languages` groups, building `languageAssociations` | extension host |

### 3.2 Protocol

No new messages. The configuration object (base spec section 6.3) grows:

- `regex.commentAware: boolean`, `regex.wholeWord: boolean`, `regex.wholeWordByTag: { [tag]: boolean }`.
- A new group `languages: { customPatterns: CustomPattern[] }`, with `CustomPattern { languageIds, extensions, filenames, filenameGlobs, lineComments: string[]; blockComments: [string, string][] }`, every field defaulting to empty.
- A new top-level field `languageAssociations: { [languageId]: { extensions: string[], filenames: string[], filenamePatterns: string[] } }`, next to `filesExclude`.

`textDocument/didOpen` already carries `languageId`; the server now keeps it on `Document`. `PROTOCOL_VERSION` goes from 1 to 2 on both sides, so a stale server set through `server.path` is rejected instead of silently ignoring the new fields.

### 3.3 Extension host

- `package.json`: the four settings, with a JSON schema for `customPatterns` entries, and the new Languages configuration group (order 7; Server moves to 8).
- `extension/src/config/configuration.ts`: `GROUPS` gains `languages`; `buildConfiguration` adds `languageAssociations`.
- New pure module `extension/src/config/languages.ts`: given the `languageIds` named in `customPatterns`, the `contributes.languages` of installed extensions, and `files.associations`, returns the association map for those ids only. With no `languageIds` configured it returns `{}` and reads nothing.
- `extension/src/config/read.ts`: supplies those sources; `affectsServer` also covers `files.associations`. `extension.ts` re-sends the configuration on `vscode.extensions.onDidChange` when any `languageIds` are configured (`usesLanguageIds` in `sync.ts`).
- `extension/src/importer/keys.ts`: the four keys join `NEW_KEYS`.
- `extension/src/protocol.ts`: mirror the new fields and version.

### 3.4 Server modules

- **`settings.rs`, `config.rs`**: new fields on `RegexSettings`, a `Languages` group, `language_associations`; `CoreConfig` gains `comment_aware`, `whole_word`, `whole_word_by_tag`, `custom_patterns` and `language_associations`. They are part of the `CoreConfig` comparison, so any change triggers a full rescan, and they join the "new style generation and decoration recompute" row of base spec section 6.3.
- **`comments.rs`**: `CommentSyntax` stays; a new `SyntaxTable` is built once per configuration from the built-in table, the custom entries and the associations. `SyntaxTable::resolve(path, language_id) -> Option<&CommentSyntax>` replaces the free function `syntax_for`. Under comment-aware detection the built-in table also has a language-id column and fuller syntaxes for some file types (section 4.3); otherwise it is the old table, so labels do not change. `SyntaxTable::is_markdown(path, language_id)` decides the list-item rule. Construction returns warnings for bad entries.
- **`pattern.rs`**: `tag_alternation` takes the whole-word decision per tag. `ScanPattern` gains `syntax: Arc<SyntaxTable>` and `comments: Option<CommentDetector>`, the latter present only when comment-aware detection is active. `CommentDetector` holds the candidate matcher, which is the bare tag alternation compiled with `grep-regex` (in line mode, unless a tag has a line break in it), and `tag_at`, which checks for a tag, word boundaries included, at one offset. With whole-word tags the main matcher is a `WholeWordMatcher`: it searches without the `\b`s and checks each match it finds, at its start, against the pattern that has them (section 5). Patterns that need fancy-regex (look-around, back-references) keep the `\b`s in the search.
- **New `detect.rs`**: the lexer and the acceptance rules of section 2.3. Pure functions over bytes. `block_starts(text, syntax, line_starts)` returns, for each line, the index in `syntax.block` of the pair it starts inside, or `None`; `accept_line` returns the hits on one line.
- **`scanner.rs`**: `scan_text` takes the language id as well as the path; `scan_file` resolves by path only (section 3.6). Per file: if a detector is present, resolve the syntax and run the comment path when it is known; otherwise run the regex path as today.
- **`extract.rs`**: `extract_at` takes the already-validated tag range on the comment path instead of searching for it again. Both paths strip a block closer by the file's resolved `CommentSyntax`. On a block continuation line only the closer of the pair that is open is stripped (the index from `block_starts`), so ` * TODO see <!-- slot -->` in a `/* */` block keeps its whole label.
- **`navigate.rs`**: under comment-aware detection it does not search the text. The server passes it the todos of its own scan of the document, so navigation never chooses a comment syntax. Without comment-aware detection it uses the main matcher, as before.
- **`server/mod.rs`**: stores `language_id` on `Document`. `scan_buffer` is the one place that decides how an open document is scanned, and the tree, the decorations and comment-aware navigation all go through it; it passes the language id on only for `untitled` and `vscode-notebook-cell` documents (section 3.6). The server also adds table warnings (kept on the server, rebuilt from the current configuration) to `clippings/status.warnings`.
- **`crates/clippings` CLI**: `scan` and `watch` gain `--comment-aware` and `--whole-word`. A flag turns its setting on over the `--config` file, never off. Both commands print a `warning:` line to stderr for each `customPatterns` entry they skip, and go on. The CLI has no editor to ask, so `languageIds` match no file unless the `--config` file has its own `languageAssociations`.

### 3.5 Comment path, step by step

1. **Candidates.** Search the file with the candidate matcher through the existing `grep-searcher` setup. No hit, which is most files, ends the work here.
2. **Block state.** Only if the syntax has block pairs and the text contains a block opener (one `memmem` per opener): lex the text once from the start to the last candidate line, tracking code, line comments, block comments and double-quoted strings, and record for each candidate line which block pair it starts inside, if any. A line that starts on the closer still starts inside. An opener with no closer after it is ignored. A line comment hides an opener behind its leader, unless that leader is glued to the byte before it or stands between two single quotes or backticks (section 2.3).
3. **Line lex.** For each candidate line, find every comment start: a line leader or block opener outside a double-quoted string, or the line start when the line begins inside a block. After a block comment closes, lexing goes on, so a later comment on the line is found too. A line comment ends the line, and so does a block with a tag and no closer on the line. A marker with no tag that is probably not a comment (section 2.3) ends nothing: lexing goes on behind it. On a line that starts inside a block, a line leader or block opener before the closer is honoured as well, so a wrong block state (section 4.2) cannot hide `# TODO`, `/* TODO x */` or `/** TODO x`; there a line comment ends only the part before the closer. When a pair's opener and closer are the same text (Python's quotes), such a closer with a tag behind it is taken as an opener.
4. **Accept or reject** each comment by the rules in section 2.3.
5. **Build the todo** with today's shape: the match runs from the leader (or opener, or first non-blank byte of a block continuation line, or line start for a Markdown list item) to the tag end. For a decorated leader the match starts at the last leader of the default regex that has only whitespace between it and the tag, never before the comment itself. That is where the default regex starts today: `/// TODO` starts at the second slash, `//* TODO` at the `/*`. A leader the regex does not know follows the same rule with its own last repeat (`---- TODO` in SQL starts at the second `--`). When neither ends right before the tag (`//! TODO`, `/** TODO`) the match starts at the leader or opener. Extraction, `before`, `after`, sub-tags and positions are the existing code. So is the 1,000-byte window, except that it always reaches at least to the end of the tag.

### 3.6 Syntax resolution

- For `untitled` and `vscode-notebook-cell` documents, which the walk never reads from disk, the language id decides first: custom `languageIds`, then, under comment-aware detection, the built-in language-id column. When the id names no syntax (`plaintext`, for example), the path rules below apply, so an untitled document that carries a path (`untitled:/w/new.ts`) keeps the syntax of its extension, as today.
- For every other document and every file on disk, only the path decides. A custom entry's `languageIds` are turned into path matchers through `languageAssociations`, at the lowest custom priority. This is what keeps disk scans and open buffers in agreement.

## 4. Edge cases and error handling

### 4.1 Settings errors

- A value of the wrong type anywhere in the new settings is handled by the existing rule: the server keeps the previous configuration (or defaults at startup) and `clippings/status` carries a warning naming the path, e.g. `languages.customPatterns[1].lineComments: invalid type`.
- A well-typed but unusable entry is skipped with a status warning and the rest apply: no matcher (an empty matcher string counts as absent), no leader or block pair, an empty leader, an empty block marker, or a glob that does not compile. The CLI prints the same warnings to stderr (section 3.4). Example: `languages.customPatterns[2]: no lineComments or blockComments`.
- `commentAware` on with a custom regex is not an error. The server logs one info line, `regex.commentAware has no effect: regex.regex is not the default`, and matches by the regex. The line is logged when the condition becomes true (at startup or on a configuration change), not on every rescan.
- Custom-pattern warnings always describe the current configuration. They are recomputed on every configuration change, also when the regex does not compile and the server keeps scanning with the previous pattern.
- A language id in `languageIds` that no installed extension contributes simply has no path matchers; it still applies to untitled and notebook documents. The same holds in a remote window for an id contributed only by an extension on the local side (section 2.4). No warning is raised.

### 4.2 Lexer limits, all biased towards keeping a todo rather than losing one

- Only double-quoted strings on one line are tracked, with backslash escapes. A quote with no closing quote on the line is ignored. Single quotes and backticks are not strings, because apostrophes and Rust lifetimes would hide real comments. A pair of them on one line has one effect only: a marker between them that has no tag does not hide a comment behind it (section 2.3). Template literals, heredocs, raw strings and regex literals are not tracked.
- A consequence: a block opener inside a single-quoted string, most often a glob such as `'**/*.ts'`, opens a false block that runs to the next closer anywhere later in the file. On a line that starts inside a block, a line leader or block opener before the closer still starts a comment, so `// TODO`, `/* TODO x */` and `/** TODO x` on such lines are kept. The cost: a code line in a false block that starts with a tag (`TODO = 1`) counts.
- Going on behind a marker that is probably not a comment has a cost too: after a real comment that is glued to code, a second leader counts, so `foo();// see // TODO x` gives a todo where `foo(); // see // TODO x` gives none.
- Syntaxes whose line leader is `"` (Vim) skip string tracking.
- Python's `"""` and `'''` pairs stay in the table as block comments, so docstring todos count.
- Nested block comments are not tracked; the first closer ends the block.
- Files over the 64 MiB heap limit are streamed line by line and have no whole-file block state: each candidate line is judged as if it began outside a block.
- An unterminated block opener in a buffer being edited does not turn the rest of the file into a comment.
- Lexing a line takes time linear in its length, also when the line is full of escaped quotes or unclosed openers.

### 4.3 Mixed files and fuller syntaxes

The old table exists to clean up labels, and lacks some comment kinds. Under comment-aware detection a missing kind would lose todos, so these file types get their own built-in syntax there:

| Extensions | Language ids | Line leaders | Block pairs |
|---|---|---|---|
| `html`, `htm`, `vue`, `svelte` | `html`, `vue`, `svelte` | `//` | `<!-- -->`, `/* */` |
| `php` | `php` | `//`, `#` | `/* */`, `<!-- -->` |
| `mdx` | `mdx` | none | `<!-- -->`, `/* */` |
| `sql` | `sql` | `--` | `/* */` |
| `tf` | `terraform` | `#`, `//` | `/* */` |
| `m` (MATLAB or Objective-C) | none | `%`, `//` | `/* */` |

The language id `matlab` has `%` only. When comment-aware detection is not active, these files keep the old table's syntax for label cleanup (`mdx` has none). A user can narrow or widen any of these with a custom entry.

### 4.4 Other

- `capture-groups:n,m` highlights use the default regex's groups at the todo's start. A comment-path todo starts where the default regex starts whenever that regex matches the line (section 3.5 step 5), so plain and decorated leaders (`// TODO`, `/// TODO`, `## TODO`) keep their capture-group ranges. Where the regex does not match (a block continuation line, `//! TODO`, `/** TODO`, a leader the regex does not know such as `--`), the todo gets no capture-group ranges, as any non-matching position does today.
- On the regex path, the tag regex used by extraction runs on the text window, where a leading `\b` at offset 0 is always true. That is safe: the main matcher has already checked the boundary of this match against the whole line.
- Two tags where one is a prefix of the other (`TODO`, `TODOS`): longest-first ordering is unchanged, and with whole-word on, `TODOS` no longer needs to be listed to keep `TODO` from matching inside it.
- Notebook cells resolve by the cell's language id, so a Python cell in an `.ipynb` uses `#`.

### 4.5 Known limits

Todos that comment-aware detection loses although the default regex finds them. A custom entry (section 2.4) fixes the ones that come from the table.

- **A leader used as an operator or as text.** With a space before it and no quotes around it, it is taken as a comment that ends the line. In a `.m` file `a % b; // TODO x` loses the todo, because `%` is a leader there; in HTML and Vue markup `<p>a // b</p> <!-- TODO x -->` loses it.
- **A lone double quote in single quotes.** `if (c == '"') {} // TODO say "hi"` loses the todo: the quote in `'"'` and the next one on the line look like a string around the `//`. Without a second double quote on the line the todo is kept.
- **Comment kinds the built-in table lacks.** `.ini`, `.cfg` and `.conf` files know `#` but not `;`. `.nix` files know `#` but not `/* */`. `.asm` files know `;` but not `#`, `//` or `/* */`. PowerShell's `<# #>` and Ruby's `=begin` and `=end` are not block pairs either, so a tag on a line of its own inside them is lost; `<# TODO x #>` on one line counts, through the `#`.
- **Nested block comments.** In `/* a /* b */` the block ends at the first closer, so a tag that starts a later line of the outer comment is lost.

Todos that are not in a comment and are still found:

- a leader and tag in a single-quoted string, a template literal, a heredoc or a raw string that spans lines (section 4.2);
- an unquoted `http://TODO`, and `// TODO` in the markup of HTML and Vue files or in plain CSS, where `//` is not a comment.

Block state is not known in files over the 64 MiB heap limit (section 4.2), so tags on block continuation lines are not found there.

## 5. Performance

- With the defaults nothing new runs: the alternation is unchanged, the `SyntaxTable` is the built-in table, no detector is built, no whole-word check runs, and the syntax is looked up only when a match is turned into a todo, as today.
- Whole-word keeps `\b` out of the main search. The regex engine's fast DFA stops at a non-ASCII byte when the pattern has a Unicode `\b`, which made a scan of one long line with a few such bytes about seven times slower. So the search runs the pattern without the `\b`s, and each match is checked at its start against the pattern with them. Leaving the assertions out only adds candidates, so the matches are the same; a rejected candidate rules out only its own start, and the search goes on from the next byte. After 16 rejected candidates in a row on a line the search falls back to the pattern with `\b`, which bounds the cost for patterns such as `.*($TAGS)`. In line mode the check stays on its line: `\r` and `\n` are taken out of the pattern's classes, as `grep-regex` does, so a tail such as `[^x]*` does not read on to the end of the text at every match. Patterns with look-around or back-references keep `\b` in the search, because under a negative look-around leaving it out could lose matches. The literal prefilter on the tags is kept.
- Comment-aware: the candidate search is a pure literal alternation, at least as cheap as the default regex. Lexing runs only on files with a candidate, and the whole-file pass only when the syntax has block pairs and an opener is present. Target: a cold scan with `--comment-aware` within 1.10 times the regex-mode time on every scan set of base spec section 13, and the existing per-file and decoration targets still met. Results are in `docs/benchmarks/2026-12-detection.md`, which names the commit it timed; the lexer changed after that and was not timed again.
- Syntax resolution is at most once per file, not per match, and does not allocate, except for a file name longer than 256 bytes and when a custom glob matches: exact file name and extension are hash lookups; globs are one `GlobSet` and are consulted only when custom globs exist. On the regex path it runs lazily, on the file's first match. On the comment path it runs before the search, because the result picks the path.
- `languageAssociations` is built only for the ids the user names, on configuration change, never per document or keystroke.

## 6. Testing

- **Rust unit tests**, written first. `pattern.rs`: boundary placement per tag shape, per-tag override, the effective-value formula, all three engines. `comments.rs`: resolution order, replace-not-merge, case rules, associations, each warning. `detect.rs`: a table of lines per syntax covering every rule in sections 2.3 and 4.2, block state across lines, Markdown list items. `settings.rs`: new fields deserialize, defaults equal `CoreConfig::default()`, and each new field classifies as rescan plus styles.
- **Equivalence test.** For a corpus of plain and decorated `leader TAG text` lines, and lines with two comments, the comment path and the regex path produce equal `Todo` values.
- **Golden tests.** A fixture of its own, built in code by `build_detection_fixture` in `crates/clippings-core/tests/support/mod.rs`, so that the existing goldens and the extension's fixture do not move (a Javadoc block, a Vue file, a Markdown file with headings and task items, a string containing `//`, a custom-syntax file). Existing goldens must not change; new goldens cover this fixture in regex mode, comment-aware and whole-word.
- **Timing tests** in `tests/perf.rs`, ignored by default: whole-word on one long non-ASCII line, whole-word navigation with an open-ended regex, and the comment lexer on long lines of quotes and markers.
- **Parity oracle.** Runs with defaults only, so it is unaffected.
- **Protocol tests.** A `clippings/configure` that turns `commentAware` on rescans and changes the tree; an untitled document resolves by `languageId`; a bad custom entry produces a status warning and the others apply; a version-1 client is rejected.
- **Extension tests.** Unit: `languages.ts`, `buildConfiguration`, manifest schema and key lists, protocol mirror. Integration: one smoke test that sets `commentAware` and sees a tree label disappear.
- **Docs.** The new settings are described in `README.md` and `extension/README.md`, kept identical.

## 7. Decisions

| # | Decision | Alternative rejected | Why |
|---|---|---|---|
| 1 | `regex.commentAware` defaults to `false`. | Default `true`, as better-todo-tree does for the default regex. | It removes and adds matches for existing users and would change every golden and the parity oracle. Opt-in keeps today's results. |
| 2 | A boolean switch. | An enum such as `regex.detection: "regex" / "comments"`. | There are two modes and no third in sight; a boolean matches `regexCaseSensitive` and `enableMultiLine`. |
| 3 | Comment-aware applies only when `regex.regex` is exactly the default. | Apply it as a post-filter to any regex. | A custom regex already says where tags may appear; filtering it would break working setups. The brief asks for custom regexes to keep today's behaviour. |
| 4 | The tag must be the first token of the comment line. | Accept a tag anywhere in a comment. | First-token is what the default regex means today and what better-todo-tree does; "anywhere" would flood the tree with prose mentions. |
| 5 | Comment-aware implies whole-word, unless `wholeWordByTag` says otherwise. | Keep the two fully independent. | The brief asks for token-bounded tags in this mode; one formula covers both settings. |
| 6 | Per-tag override is a separate map, `regex.wholeWordByTag`. | A `wholeWord` attribute in `highlights.customHighlight`, as vscode-todo-highlight puts it on the keyword. | `customHighlight` keys are groups when a tag is grouped, and highlight changes never rescan today. Matching settings belong in `regex.*`. |
| 7 | `\b` only on sides where the tag has a word character. | Look-around `(?<!\w)…(?!\w)` on every tag. | Look-around forces the slower fancy-regex engine, and would stop `[ ]` matching after a letter for no benefit. |
| 8 | `customPatterns` is an array of entries with explicit matcher fields. | An object keyed by one overloaded string. | A bare key such as `makefile` is ambiguous between a language id and a file name. |
| 9 | Token fields are `lineComments` and `blockComments` pairs. | better-todo-tree's `singleLineComments` / `multiLineComments` objects with `middle`, `startRegex`, `apidoc`. | VS Code users know the language-configuration shape; the extra fields are not needed, since decoration characters are handled generically. |
| 10 | A custom entry replaces the built-in syntax. | Merge with it. | Replacing lets a user remove a wrong leader; merging cannot. |
| 11 | `languageIds` reach disk files through a client-sent association map. | Apply `languageIds` to open documents only. | Otherwise opening a file could change its todos, breaking the rule that disk and buffer agree. The map is small and built off the hot path. |
| 12 | A light lexer that tracks only double-quoted strings. Single quotes and backticks only stop a marker without a tag from hiding a later comment. | A full per-language lexer; or no string handling. | A full lexer is a large table of special cases. No handling leaves `"http://TODO"`. Double quotes are the safe subset; single quotes cause missed todos. |
| 13 | Mixed files get merged syntaxes. | Embedded-region parsing as in better-todo-tree's `embeddedDocuments`. | Region parsing is a feature of its own; merged leaders keep `// TODO` in Vue and Svelte scripts working. |
| 14 | Unknown-language files fall back to the regex. | Match nothing in them. | Plain-text todo lists and unknown extensions must keep working. |
| 15 | No continuation lines on comment-aware todos. | Gather the rest of the comment as extra lines. | It would change labels and exports for the common case; it can be added later behind its own setting. |
| 16 | Invalid custom entries are skipped with a status warning. | Reject the whole configuration. | One typo should not turn off the other entries or freeze unrelated settings. |
| 17 | `PROTOCOL_VERSION` becomes 2. | Leave it, since the fields are additive. | A stale `server.path` binary would silently match differently; the version check exists for this. |
| 18 | `languages.customPatterns` sits in a new Languages group after Regex; the three `regex.*` settings stay in Regex. | Putting all four in the Regex group. | Alone, one setting would not earn a group. But the compound-files spec of the same epic adds `languages.embeddedDocuments` and a Languages group for it, and two `clippings.languages.*` settings in two different groups would be harder to find. (Changed when the epic's plans were reconciled; the first draft chose the Regex group.) |
