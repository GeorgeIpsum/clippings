//! Scanning one file's contents into todos (spec section 5.5).

use crate::comments::{strip_line_comment, CommentSyntax};
use crate::detect::{accept_line, block_starts, Hit};
use crate::extract::{extract, extract_at};
use crate::fs::Fs;
use crate::model::{ExtraLine, Todo};
use crate::pattern::{CommentDetector, Engine, Lossy, ScanPattern};
use crate::position::LineIndex;
use grep_matcher::{LineTerminator, Matcher};
use grep_searcher::{BinaryDetection, MmapChoice, Searcher, SearcherBuilder, Sink, SinkMatch};
use std::io;
use std::path::Path;

/// Files larger than this are streamed in line mode and skipped in multi-line mode.
pub const HEAP_LIMIT: usize = 64 * 1024 * 1024;
/// Label text is capped this many bytes after the match start.
pub const WINDOW_CAP: usize = 1000;

/// Decodes file bytes to UTF-8: transcodes UTF-16 with a BOM, strips a UTF-8
/// BOM. Returns `None` for binary content (a NUL byte anywhere).
pub fn decode(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let text = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let enc = if bytes[0] == 0xFF {
            encoding_rs::UTF_16LE
        } else {
            encoding_rs::UTF_16BE
        };
        enc.decode_with_bom_removal(&bytes)
            .0
            .into_owned()
            .into_bytes()
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes[3..].to_vec()
    } else {
        bytes
    };
    memchr::memchr(0, &text).is_none().then_some(text)
}

fn floor_char_boundary(b: &[u8], mut i: usize) -> usize {
    i = i.min(b.len());
    while i > 0 && i < b.len() && (b[i] & 0b1100_0000) == 0b1000_0000 {
        i -= 1;
    }
    i
}

fn ceil_char_boundary(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && (b[i] & 0b1100_0000) == 0b1000_0000 {
        i += 1;
    }
    i
}

/// A file's comment syntax, resolved on the file's first todo: a file
/// without one never pays for the lookup.
struct LazySyntax<'a> {
    path: &'a str,
    language_id: Option<&'a str>,
    /// `None` until resolved; then the syntax, if the file has a known one.
    resolved: Option<Option<&'a CommentSyntax>>,
}

impl<'a> LazySyntax<'a> {
    fn new(path: &'a str, language_id: Option<&'a str>) -> Self {
        Self {
            path,
            language_id,
            resolved: None,
        }
    }

    /// A lookup that was already made, with its result.
    fn known(syntax: Option<&'a CommentSyntax>) -> Self {
        Self {
            path: "",
            language_id: None,
            resolved: Some(syntax),
        }
    }

    fn get(&mut self, p: &'a ScanPattern) -> Option<&'a CommentSyntax> {
        *self
            .resolved
            .get_or_insert_with(|| p.syntax.resolve(self.path, self.language_id))
    }
}

/// A tag the comment path has already found: its byte range and, when it
/// sits in a block comment that an earlier line opened, the index of that
/// block's pair in the syntax.
#[derive(Clone, Copy)]
struct FoundTag {
    range: (usize, usize),
    open_block: Option<usize>,
}

/// The todo for the match from `s` to `e` in `bytes`, which start at a line
/// start; `li` indexes them and `first_line` is their 0-based line number.
/// Without `tag`, extraction searches the match's line for the tag.
fn todo_at(
    p: &ScanPattern,
    bytes: &[u8],
    li: &LineIndex,
    first_line: u32,
    (s, e): (usize, usize),
    tag: Option<FoundTag>,
    syntax: Option<&CommentSyntax>,
) -> Todo {
    let shift = |mut pos: crate::position::Position| {
        pos.line += first_line;
        pos
    };
    let start_line = li.line_of(s);
    let end_line = li.line_of(e - 1);
    let (_, first_end) = li.line_range(start_line);
    let win_end = floor_char_boundary(bytes, first_end.max(s).min(s + WINDOW_CAP));
    // A tag that is already found stays in the window, however far behind
    // the start it is. Its end is a character boundary.
    let win_end = tag.map_or(win_end, |t| win_end.max(t.range.1));
    let window = &bytes[s..win_end];
    // Lossy conversion may change offsets; `lossy` maps them back.
    let (text, lossy) = match std::str::from_utf8(window) {
        Ok(t) => (t, None),
        Err(_) => ("", Some(Lossy::new(window))),
    };
    let text = lossy.as_ref().map_or(text, |l| l.text.as_str());
    let to_str = |i: usize| lossy.as_ref().map_or(i, |l| l.to_str(i));
    let ex = match tag {
        Some(t) => {
            let range = (to_str(t.range.0 - s), to_str(t.range.1 - s));
            extract_at(p, text, range, syntax, t.open_block)
        }
        None => extract(p, text, to_str(e.min(win_end) - s), syntax),
    };

    let (line_start, _) = li.line_range(start_line);
    let before_start = ceil_char_boundary(bytes, s.saturating_sub(WINDOW_CAP).max(line_start));
    let before = String::from_utf8_lossy(&bytes[before_start..s])
        .trim()
        .to_string();

    let extra_lines = if end_line > start_line {
        (start_line + 1..=end_line)
            .filter_map(|l| {
                let (a, b) = li.line_range(l);
                let b = floor_char_boundary(bytes, b.min(a + WINDOW_CAP));
                let text = strip_line_comment(&String::from_utf8_lossy(&bytes[a..b]), syntax);
                (!text.is_empty() && text != ex.tag).then(|| ExtraLine {
                    line: l as u32 + first_line,
                    text,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let to_byte = |i: usize| lossy.as_ref().map_or(i, |l| l.to_byte(i));
    let tag_pos = ex.tag_range.map(|(a, b)| {
        (
            shift(li.position(s + to_byte(a))),
            shift(li.position(s + to_byte(b))),
        )
    });
    Todo {
        start: shift(li.position(s)),
        end: shift(li.position(e)),
        text_end: shift(li.position(first_end.max(s))),
        tag_start: tag_pos.map(|t| t.0),
        tag_end: tag_pos.map(|t| t.1),
        tag: ex.tag,
        sub_tag: ex.sub_tag,
        before,
        after: ex.after,
        extra_lines,
    }
}

/// Builds todos from one searcher match: `bytes` starts at a line start,
/// `first_line` is its 0-based line number.
fn todos_from_lines<'a>(
    p: &'a ScanPattern,
    bytes: &[u8],
    first_line: u32,
    syntax: &mut LazySyntax<'a>,
    out: &mut Vec<Todo>,
) {
    let li = LineIndex::new(bytes);
    let _ = p.matcher.find_iter(bytes, |m| {
        let (s, e) = (m.start(), m.end());
        if s == e || (!p.multi_line && bytes[s..e].contains(&b'\n')) {
            return true;
        }
        let syntax = syntax.get(p);
        out.push(todo_at(p, bytes, &li, first_line, (s, e), None, syntax));
        true
    });
}

/// One line of text without its `\n` or `\r\n`.
fn without_terminator(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// The comment path's judgement of candidate lines (detection spec 3.5): the
/// comments on a line whose first token is a tag become todos.
struct CommentJudge<'a> {
    pattern: &'a ScanPattern,
    detector: &'a CommentDetector,
    syntax: &'a CommentSyntax,
    markdown: bool,
    /// Reused for every line.
    hits: Vec<Hit>,
    todos: Vec<Todo>,
}

impl<'a> CommentJudge<'a> {
    fn new(
        pattern: &'a ScanPattern,
        detector: &'a CommentDetector,
        syntax: &'a CommentSyntax,
        markdown: bool,
    ) -> Self {
        Self {
            pattern,
            detector,
            syntax,
            markdown,
            hits: Vec::new(),
            todos: Vec::new(),
        }
    }

    /// Judges one line, given with or without its terminator. `number` is
    /// its 0-based line number; `open_block` is the pair of the block comment
    /// it starts inside, as an index in the syntax's block pairs.
    fn line(&mut self, line: &[u8], number: u32, open_block: Option<usize>) {
        let detector = self.detector;
        self.hits.clear();
        accept_line(
            without_terminator(line),
            open_block.is_some(),
            self.syntax,
            self.markdown,
            &|l, at| detector.tag_at(l, at),
            &mut self.hits,
        );
        if self.hits.is_empty() {
            return;
        }
        let li = LineIndex::new(line);
        for hit in &self.hits {
            let tag = FoundTag {
                range: hit.tag,
                open_block: open_block.filter(|_| hit.in_block),
            };
            self.todos.push(todo_at(
                self.pattern,
                line,
                &li,
                number,
                (hit.start, hit.tag.1),
                Some(tag),
                Some(self.syntax),
            ));
        }
    }
}

/// The lines of one searcher match, each with its 0-based line number and
/// its byte offset in the searched text. A match is one line, except when a
/// tag with a line break in it has made the pattern multi-line.
fn match_lines<'m>(m: &'m SinkMatch<'_>) -> impl Iterator<Item = (&'m [u8], u32, usize)> {
    let first = m.line_number().unwrap_or(1).saturating_sub(1) as u32;
    let mut offset = m.absolute_byte_offset() as usize;
    m.lines().zip(first..).map(move |(line, number)| {
        let at = offset;
        offset += line.len();
        (line, number, at)
    })
}

/// Collects the lines of in-memory text that hold a tag candidate, each once:
/// its byte range, terminator included, and its 0-based line number.
#[derive(Default)]
struct CandidateSink {
    lines: Vec<(std::ops::Range<usize>, u32)>,
}

impl Sink for CandidateSink {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, m: &SinkMatch<'_>) -> Result<bool, io::Error> {
        for (line, number, at) in match_lines(m) {
            if self.lines.last().is_none_or(|(_, last)| *last < number) {
                self.lines.push((at..at + line.len(), number));
            }
        }
        Ok(true)
    }
}

/// Judges the candidate lines of a streamed file as they arrive. There is no
/// whole-file block state: every line is taken to start outside a block.
struct StreamSink<'a> {
    judge: CommentJudge<'a>,
    binary: bool,
}

impl Sink for StreamSink<'_> {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, m: &SinkMatch<'_>) -> Result<bool, io::Error> {
        for (line, number, _) in match_lines(m) {
            self.judge.line(line, number, None);
        }
        Ok(true)
    }

    fn binary_data(&mut self, _: &Searcher, _: u64) -> Result<bool, io::Error> {
        self.binary = true;
        Ok(false)
    }
}

/// The comment path for text held in memory.
fn comment_scan_text(s: &mut Searcher, mut judge: CommentJudge<'_>, text: &[u8]) -> Vec<Todo> {
    let mut sink = CandidateSink::default();
    let _ = s.search_slice(&judge.detector.candidates, text, &mut sink);
    if sink.lines.is_empty() {
        return Vec::new();
    }
    let starts: Vec<usize> = sink.lines.iter().map(|(range, _)| range.start).collect();
    let open = block_starts(text, judge.syntax, &starts);
    for ((range, number), open_block) in sink.lines.into_iter().zip(open) {
        judge.line(&text[range], number, open_block);
    }
    judge.todos
}

struct TodoSink<'a> {
    pattern: &'a ScanPattern,
    syntax: LazySyntax<'a>,
    todos: Vec<Todo>,
    binary: bool,
}

impl Sink for TodoSink<'_> {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, m: &SinkMatch<'_>) -> Result<bool, io::Error> {
        let first_line = m.line_number().unwrap_or(1).saturating_sub(1) as u32;
        todos_from_lines(
            self.pattern,
            m.bytes(),
            first_line,
            &mut self.syntax,
            &mut self.todos,
        );
        Ok(true)
    }

    fn binary_data(&mut self, _: &Searcher, _: u64) -> Result<bool, io::Error> {
        self.binary = true;
        Ok(false)
    }
}

/// A searcher configured for `p`. Build one per thread and reuse it
/// across files with [`scan_file_with`].
pub fn searcher(p: &ScanPattern) -> Searcher {
    let term = match (p.multi_line, p.engine) {
        (true, _) | (false, Engine::Fancy) => LineTerminator::byte(b'\n'),
        (false, Engine::Grep) => LineTerminator::crlf(),
    };
    SearcherBuilder::new()
        .line_number(true)
        .multi_line(p.multi_line)
        .line_terminator(term)
        .memory_map(MmapChoice::never())
        .binary_detection(BinaryDetection::quit(b'\x00'))
        .heap_limit(Some(HEAP_LIMIT))
        .build()
}

fn scan_text_with(
    s: &mut Searcher,
    p: &ScanPattern,
    text: &[u8],
    path: &str,
    language_id: Option<&str>,
) -> Vec<Todo> {
    // Binary detection was done by `decode`; the searcher only sees text.
    s.set_binary_detection(BinaryDetection::none());
    // Under comment-aware detection the syntax picks the path, so it is
    // resolved up front; the regex path resolves it on its first match.
    let syntax = match &p.comments {
        Some(detector) => match p.syntax.resolve(path, language_id) {
            Some(syntax) => {
                let markdown = p.syntax.is_markdown(path, language_id);
                let judge = CommentJudge::new(p, detector, syntax, markdown);
                return comment_scan_text(s, judge, text);
            }
            None => LazySyntax::known(None),
        },
        None => LazySyntax::new(path, language_id),
    };
    let mut sink = TodoSink {
        pattern: p,
        syntax,
        todos: Vec::new(),
        binary: false,
    };
    let _ = s.search_slice(&p.matcher, text, &mut sink);
    sink.todos
}

/// Scans decoded UTF-8 text held in memory, such as an open buffer.
/// `language_id` is the editor's language for the document, when the caller
/// has one; it comes before `path` in choosing the comment syntax.
pub fn scan_text(p: &ScanPattern, text: &[u8], path: &str, language_id: Option<&str>) -> Vec<Todo> {
    scan_text_with(&mut searcher(p), p, text, path, language_id)
}

/// Scans a file on disk; only its path chooses the comment syntax.
/// `Ok(None)` means binary or skipped.
pub fn scan_file(fs: &dyn Fs, p: &ScanPattern, path: &Path) -> io::Result<Option<Vec<Todo>>> {
    scan_file_with(&mut searcher(p), fs, p, path)
}

/// [`scan_file`] with a reused searcher, which must come from
/// [`searcher`] for the same pattern.
pub fn scan_file_with(
    s: &mut Searcher,
    fs: &dyn Fs,
    p: &ScanPattern,
    path: &Path,
) -> io::Result<Option<Vec<Todo>>> {
    let path_str = path.to_string_lossy();
    let len = fs.len(path)? as usize;
    if len <= HEAP_LIMIT {
        return Ok(decode(fs.read(path)?).map(|text| scan_text_with(s, p, &text, &path_str, None)));
    }
    if p.multi_line {
        tracing::debug!("skipping {path_str}: larger than the multi-line heap limit");
        return Ok(None);
    }
    let reader = fs.open(path)?;
    s.set_binary_detection(BinaryDetection::quit(b'\x00'));
    let syntax = match &p.comments {
        Some(detector) => match p.syntax.resolve(&path_str, None) {
            Some(syntax) => {
                let markdown = p.syntax.is_markdown(&path_str, None);
                let mut sink = StreamSink {
                    judge: CommentJudge::new(p, detector, syntax, markdown),
                    binary: false,
                };
                if let Err(e) = s.search_reader(&detector.candidates, reader, &mut sink) {
                    tracing::debug!("skipping {path_str}: {e}");
                    return Ok(None);
                }
                return Ok((!sink.binary).then_some(sink.judge.todos));
            }
            None => LazySyntax::known(None),
        },
        None => LazySyntax::new(&path_str, None),
    };
    let mut sink = TodoSink {
        pattern: p,
        syntax,
        todos: Vec::new(),
        binary: false,
    };
    if let Err(e) = s.search_reader(&p.matcher, reader, &mut sink) {
        tracing::debug!("skipping {path_str}: {e}");
        return Ok(None);
    }
    Ok((!sink.binary).then_some(sink.todos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CoreConfig;
    use crate::pattern::build;
    use crate::position::Position;

    fn scan(cfg: CoreConfig, text: &str, path: &str) -> Vec<Todo> {
        scan_text(&build(&cfg).unwrap(), text.as_bytes(), path, None)
    }

    #[test]
    fn two_tags_on_one_line_give_two_todos() {
        let t = scan(CoreConfig::default(), "a // TODO one # FIXME two\n", "a.py");
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].tag.as_str(), t[1].tag.as_str()), ("TODO", "FIXME"));
        assert_eq!(
            t[1].start,
            Position {
                line: 0,
                character: 14
            }
        );
    }

    #[test]
    fn positions_and_before_after() {
        let t = scan(
            CoreConfig::default(),
            "x\nlet y = 1; // TODO rename y\n",
            "a.ts",
        );
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].start,
            Position {
                line: 1,
                character: 11
            }
        );
        assert_eq!(
            t[0].tag_start,
            Some(Position {
                line: 1,
                character: 14
            })
        );
        assert_eq!(t[0].before, "let y = 1;");
        assert_eq!(t[0].after, "rename y");
    }

    #[test]
    fn crlf_is_not_part_of_after() {
        let t = scan(CoreConfig::default(), "// TODO a\r\n// TODO b\r\n", "a.ts");
        assert_eq!(
            t.iter().map(|t| t.after.as_str()).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn non_ascii_before_tag_uses_utf16_columns() {
        let t = scan(CoreConfig::default(), "ééé // TODO utf\n", "a.ts");
        assert_eq!(
            t[0].start,
            Position {
                line: 0,
                character: 4
            }
        );
        assert_eq!(
            t[0].tag_start,
            Some(Position {
                line: 0,
                character: 7
            })
        );
    }

    #[test]
    fn long_lines_are_capped() {
        let text = format!("// TODO {}\n", "x".repeat(5000));
        let t = scan(CoreConfig::default(), &text, "a.ts");
        assert!(t[0].after.len() <= WINDOW_CAP);
        assert!(t[0].after.starts_with("xxx"));
    }

    #[test]
    fn multi_line_match_has_extra_lines() {
        let cfg = CoreConfig {
            regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
            ..Default::default()
        };
        let t = scan(
            cfg,
            "// TODO first\n//   second\n//   third\ncode\n",
            "a.ts",
        );
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].after, "first");
        assert_eq!(
            t[0].extra_lines,
            vec![
                ExtraLine {
                    line: 1,
                    text: "second".into()
                },
                ExtraLine {
                    line: 2,
                    text: "third".into()
                },
            ]
        );
    }

    #[test]
    fn a_custom_pattern_cleans_labels_in_regex_mode() {
        let mut cfg = CoreConfig {
            regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
            ..Default::default()
        };
        cfg.custom_patterns = vec![serde_json::from_value(serde_json::json!(
            {"extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]]}
        ))
        .unwrap()];
        let t = scan(cfg.clone(), "// TODO first\n//   second\n", "a.bicep");
        assert_eq!(t[0].extra_lines[0].text, "second");
        cfg.regex = crate::config::DEFAULT_REGEX.into();
        assert_eq!(scan(cfg, "/* TODO x */\n", "a.bicep")[0].after, "x");
        assert_eq!(
            scan(CoreConfig::default(), "/* TODO x */\n", "a.bicep")[0].after,
            "x */"
        );
    }

    #[test]
    fn the_language_id_reaches_the_syntax_lookup() {
        let cfg = CoreConfig {
            custom_patterns: vec![serde_json::from_value(serde_json::json!(
                {"languageIds": ["bicep"], "blockComments": [["/*", "*/"]]}
            ))
            .unwrap()],
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        let after = |id| {
            scan_text(&p, b"/* TODO x */\n", "untitled:Untitled-1", id)[0]
                .after
                .clone()
        };
        assert_eq!(after(Some("bicep")), "x");
        assert_eq!(after(None), "x */");
    }

    #[test]
    fn fancy_multi_line_match_reaches_across_lines() {
        // Look-behind needs fancy-regex; the match spans three lines.
        let cfg = CoreConfig {
            regex: r"(?<=// )($TAGS).*(\n\s*//\s{2,}.*)*".into(),
            ..Default::default()
        };
        let t = scan(
            cfg,
            "// TODO first\n//   second\n//   third\ncode\n",
            "a.ts",
        );
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].end.line, 2);
        assert_eq!(t[0].extra_lines.len(), 2);
    }

    #[test]
    fn adjacent_multi_line_matches_stay_separate() {
        let cfg = CoreConfig {
            regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
            ..Default::default()
        };
        let t = scan(cfg, "// TODO a\n//   a2\n// FIXME b\n//   b2\n", "a.ts");
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].start.line, 2);
        assert_eq!(t[1].extra_lines[0].text, "b2");
    }

    #[test]
    fn decode_detects_binary_anywhere() {
        let mut b = vec![b'a'; 70_000];
        b.extend_from_slice(b"\0 // TODO");
        assert!(decode(b).is_none());
        assert!(decode(b"// TODO".to_vec()).is_some());
    }

    #[test]
    fn decode_transcodes_utf16_and_strips_bom() {
        let mut b = vec![0xFF, 0xFE];
        for u in "// TODO wide".encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode(b).unwrap(), b"// TODO wide");
        assert_eq!(decode(b"\xEF\xBB\xBF// TODO".to_vec()).unwrap(), b"// TODO");
    }

    #[test]
    fn markdown_checkbox_tag() {
        let t = scan(
            CoreConfig::default(),
            "- [ ] write docs\n- [x] done\n",
            "a.md",
        );
        assert_eq!(
            t.iter()
                .map(|t| (t.tag.as_str(), t.after.as_str()))
                .collect::<Vec<_>>(),
            vec![("[ ]", "write docs"), ("[x]", "done")]
        );
    }

    #[test]
    fn latin1_bytes_do_not_hide_todos() {
        let p = build(&CoreConfig::default()).unwrap();
        let t = scan_text(&p, b"caf\xe9 // TODO latin1\n", "a.c", None);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].after, "latin1");
    }

    #[test]
    fn invalid_utf8_after_the_tag_keeps_tag_positions() {
        let p = build(&CoreConfig::default()).unwrap();
        let t = scan_text(&p, b"// TODO caf\xe9\n", "a.c", None);
        assert_eq!(t.len(), 1);
        assert_eq!(
            (t[0].tag_start, t[0].tag_end),
            (
                Some(Position {
                    line: 0,
                    character: 3
                }),
                Some(Position {
                    line: 0,
                    character: 7
                })
            )
        );
    }

    #[test]
    fn tag_at_end_of_file_without_newline() {
        let t = scan(CoreConfig::default(), "x\n// TODO last", "a.ts");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].after, "last");
        assert!(scan(CoreConfig::default(), "", "a.ts").is_empty());
    }

    #[test]
    fn empty_matching_regex_terminates() {
        let cfg = CoreConfig {
            regex: "($TAGS)?".into(),
            ..Default::default()
        };
        let t = scan(cfg, "abc\n// TODO x\n", "a.ts");
        assert_eq!(
            t.iter().map(|t| t.tag.as_str()).collect::<Vec<_>>(),
            vec!["TODO"]
        );
    }

    #[test]
    fn a_reused_searcher_scans_like_a_fresh_one() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.txt");
        let mut body = "// TODO first\n".to_string();
        while body.len() <= HEAP_LIMIT {
            body.push_str(&format!("{}\n", "a".repeat(1023)));
        }
        body.push_str("\0\n// FIXME after nul\n");
        std::fs::write(&big, &body).unwrap();
        let small = dir.path().join("a.ts");
        std::fs::write(&small, "// TODO a\0").unwrap();
        let text = dir.path().join("b.ts");
        std::fs::write(&text, "x\n// TODO b\n").unwrap();
        let p = build(&CoreConfig::default()).unwrap();
        let fs = crate::fs::NativeFs;
        let mut s = searcher(&p);
        for path in [&text, &big, &small, &text, &big] {
            assert_eq!(
                scan_file_with(&mut s, &fs, &p, path).unwrap(),
                scan_file(&fs, &p, path).unwrap(),
                "{}",
                path.display()
            );
        }
        assert!(scan_file(&fs, &p, &big).unwrap().is_none(), "binary");
    }

    #[test]
    fn files_over_the_heap_limit_are_streamed_in_line_mode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.txt");
        let mut body = "// TODO first\n".to_string();
        let filler = format!("{}\n", "a".repeat(1023));
        while body.len() <= HEAP_LIMIT {
            body.push_str(&filler);
        }
        body.push_str("// FIXME last\n");
        std::fs::write(&path, &body).unwrap();
        let p = build(&CoreConfig::default()).unwrap();
        let t = scan_file(&crate::fs::NativeFs, &p, &path).unwrap().unwrap();
        assert_eq!(
            t.iter().map(|t| t.tag.as_str()).collect::<Vec<_>>(),
            vec!["TODO", "FIXME"]
        );
        assert_eq!(t[1].start.line as usize, body.lines().count() - 1);
        let multi = build(&CoreConfig {
            enable_multi_line: true,
            ..Default::default()
        })
        .unwrap();
        assert!(scan_file(&crate::fs::NativeFs, &multi, &path)
            .unwrap()
            .is_none());
    }

    fn aware() -> CoreConfig {
        CoreConfig {
            comment_aware: true,
            ..Default::default()
        }
    }

    fn afters(t: &[Todo]) -> Vec<&str> {
        t.iter().map(|t| t.after.as_str()).collect()
    }

    #[test]
    fn comment_path_equals_regex_path_for_plain_leader_lines() {
        let sub = |c: CoreConfig| CoreConfig {
            sub_tag_regex: r"^\s*\((.*?)\)".into(),
            ..c
        };
        for (path, text) in [
            ("a.ts", "// TODO one\n"),
            ("a.ts", "let y = 1; // FIXME two\n"),
            ("a.py", "# BUG three\n"),
            ("a.c", "/* HACK four */\n"),
            ("a.md", "<!-- TODO five -->\n"),
            ("a.md", "- [ ] six\n"),
            ("a.md", "  - [x] seven\n"),
            ("a.el", "; XXX eight\n"),
            ("a.ts", "// TODO(alice) nine\n"),
            ("a.ts", "ééé // TODO utf\n"),
            ("a.ts", "// TODO a\r\n// TODO b\r\n"),
            ("a.ts", "x\n\n  // TODO last line no newline"),
            // Decorated leaders start where the regex starts (Decision 9).
            ("a.rs", "/// TODO doc\n"),
            ("a.py", "## TODO hashes\n"),
            ("a.el", ";;; TODO semis\n"),
            ("a.ts", "  //// FIXME four slashes\n"),
            // Two comments on one line give two todos in both modes (Decision 8).
            ("a.c", "/* TODO a */ x /* FIXME b */\n"),
            ("a.c", "/* TODO a */ foo(); // FIXME b\n"),
            // A list item with a comment behind it is two todos in both modes.
            ("a.md", "- [ ] Write docs <!-- TODO: ask Bob -->\n"),
            // An earlier marker that is not a comment does not hide the comment.
            ("a.ts", "const u = 'https://api.example.com'; // TODO t1\n"),
            ("a.ts", "const u = `https://${host}/x`; // TODO t1\n"),
            ("a.ts", "const g = glob('src/*'); // TODO t2\n"),
            ("a.ts", "app.get('/*', h); // TODO t3\n"),
            ("a.php", "$c = '#fff'; // TODO p1\n"),
            ("a.py", "s = '#fff' # TODO py1\n"),
            ("a.sh", "n=${#arr[@]} # TODO s1\n"),
            ("a.sh", "[ $# -lt 2 ] # TODO s3\n"),
            ("a.html", "<p>See https://a.com</p> <!-- TODO h1 -->\n"),
            ("a.vue", "<p>See https://a.com</p> <!-- TODO h1 -->\n"),
        ] {
            assert_eq!(
                scan(sub(aware()), text, path),
                scan(sub(CoreConfig::default()), text, path),
                "{path}: {text}"
            );
            assert!(!scan(aware(), text, path).is_empty(), "{path}: {text}");
        }
    }

    #[test]
    fn comment_aware_drops_code_and_foreign_leaders() {
        let text =
            "TODO = 1;\n# TODO hash\ns = \"http://TODO\";\n// see TODO\n// TODO a # FIXME b\n";
        assert_eq!(afters(&scan(aware(), text, "a.c")), ["a # FIXME b"]);
        assert_eq!(scan(CoreConfig::default(), text, "a.c").len(), 5);
    }

    #[test]
    fn two_comments_on_one_line_give_two_todos() {
        let t = scan(aware(), "/* TODO a */ foo(); // FIXME b\n", "a.c");
        assert_eq!((t[0].tag.as_str(), t[1].tag.as_str()), ("TODO", "FIXME"));
        assert_eq!(
            t[1].start,
            Position {
                line: 0,
                character: 20
            }
        );
        assert_eq!(t[1].after, "b");
        assert_eq!(scan(aware(), "// TODO a # FIXME b\n", "a.php").len(), 1);
    }

    #[test]
    fn a_decorated_leader_keeps_the_regex_start_and_before() {
        let t = scan(aware(), "/// TODO doc\n", "a.rs");
        assert_eq!(
            t[0].start,
            Position {
                line: 0,
                character: 1
            }
        );
        assert_eq!((t[0].before.as_str(), t[0].after.as_str()), ("/", "doc"));
        // The default regex does not match `//!` or `/**`; these start at the comment start.
        let t = scan(aware(), "//! TODO inner\n/** FIXME open\n */\n", "a.rs");
        assert_eq!(afters(&t), ["inner", "open"]);
        assert_eq!((t[0].start.character, t[1].start.character), (0, 0));
    }

    #[test]
    fn a_false_block_from_a_single_quoted_glob_keeps_real_comments() {
        // The `/*` in the first glob opens a block that the `*/` on line 2 closes.
        let text = "const a = '**/*.ts';\n// FIXME one\n/* TODO two */\n/** HACK three\n */\nconst b = '**/*.js';\n";
        let t = scan(aware(), text, "eslint.config.js");
        assert_eq!(afters(&t), ["one", "two", "three"]);
        assert_eq!(
            t.iter().map(|t| t.start.line).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        // The price of the bias: a code line that starts with a tag inside the false block counts.
        let t = scan(
            aware(),
            "const a = '**/*.ts';\nTODO = 1;\n/* FIXME x */\n",
            "a.js",
        );
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn comment_aware_finds_block_continuation_lines() {
        let t = scan(
            aware(),
            "/**\n * TODO javadoc\n * FIXME closes here */\nint x;\n",
            "A.java",
        );
        assert_eq!(afters(&t), ["javadoc", "closes here"]);
        assert_eq!(
            t[0].start,
            Position {
                line: 1,
                character: 1
            }
        );
        assert_eq!(
            t[0].tag_start,
            Some(Position {
                line: 1,
                character: 3
            })
        );
        assert_eq!(
            t[0].end,
            Position {
                line: 1,
                character: 7
            }
        );
        assert_eq!(
            t[0].text_end,
            Position {
                line: 1,
                character: 15
            }
        );
        assert_eq!(t[0].before, "");
        assert_eq!(
            afters(&scan(aware(), "<!--\nTODO inner\n-->\n", "a.html")),
            ["inner"]
        );
        assert!(scan(
            CoreConfig::default(),
            "/**\n * TODO javadoc\n */\n",
            "A.java"
        )
        .is_empty());
    }

    #[test]
    fn a_continuation_line_keeps_the_closer_of_another_block_kind() {
        let text = "<script>\n/*\n * TODO keep <!-- slot -->\n * FIXME both --> */\n</script>\n\
                    <!--\n TODO markup */\n HACK ends -->\n";
        for path in ["App.vue", "a.php"] {
            assert_eq!(
                afters(&scan(aware(), text, path)),
                ["keep <!-- slot -->", "both -->", "markup */", "ends"],
                "{path}"
            );
        }
    }

    #[test]
    fn markdown_headings_stop_matching_and_list_items_stay() {
        let text = "# BUG fixes\nTODO plain\n- [ ] task\n1. TODO numbered\n<!-- FIXME note -->\n";
        assert_eq!(
            afters(&scan(aware(), text, "docs/a.md")),
            ["task", "numbered", "note"]
        );
    }

    #[test]
    fn mixed_files_use_the_merged_syntax() {
        let text = "<!-- TODO markup -->\n<script>\n// FIXME script\n/* HACK block */\n</script>\n";
        assert_eq!(
            afters(&scan(aware(), text, "App.vue")),
            ["markup", "script", "block"]
        );
    }

    #[test]
    fn every_comment_kind_of_sql_terraform_and_dot_m_counts() {
        for (path, text, want) in [
            ("a.sql", "/* TODO a */\n-- TODO b\n", &["a", "b"][..]),
            (
                "a.tf",
                "// TODO a\n/* TODO b */\n# TODO c\n",
                &["a", "b", "c"],
            ),
            (
                "a.m",
                "// TODO a\n/* TODO b */\n% TODO c\n",
                &["a", "b", "c"],
            ),
        ] {
            assert_eq!(afters(&scan(aware(), text, path)), want, "{path}");
        }
    }

    #[test]
    fn unknown_languages_fall_back_to_the_regex() {
        assert_eq!(
            afters(&scan(aware(), "TODO plain\n", "notes.txt")),
            ["plain"]
        );
        assert_eq!(
            afters(&scan(aware(), "# TODO any leader\n", "x.unknown")),
            ["any leader"]
        );
    }

    #[test]
    fn a_custom_regex_turns_comment_aware_off() {
        let cfg = CoreConfig {
            regex: r"($TAGS)".into(),
            ..aware()
        };
        assert_eq!(scan(cfg, "x TODO y\n", "a.ts").len(), 1);
    }

    #[test]
    fn comment_aware_implies_whole_word_unless_overridden() {
        assert!(scan(aware(), "// TODOS\n", "a.ts").is_empty());
        assert!(
            scan(aware(), "TODOS\n", "notes.txt").is_empty(),
            "the regex fallback uses the same alternation"
        );
        let mut cfg = aware();
        cfg.whole_word_by_tag.insert("TODO".into(), false);
        assert_eq!(afters(&scan(cfg, "// TODOS\n", "a.ts")), ["S"]);
    }

    #[test]
    fn a_custom_pattern_decides_what_a_comment_is() {
        let mut cfg = aware();
        cfg.custom_patterns = vec![serde_json::from_value(serde_json::json!(
            {"extensions": ["bicep"], "lineComments": ["//"], "blockComments": [["/*", "*/"]]}))
        .unwrap()];
        assert_eq!(
            afters(&scan(
                cfg,
                "# TODO no\n// TODO yes\n/*\n TODO block\n*/\n",
                "main.bicep"
            )),
            ["yes", "block"]
        );
    }

    #[test]
    fn a_language_id_picks_the_syntax_for_a_pathless_document() {
        let p = build(&aware()).unwrap();
        let t = scan_text(
            &p,
            b"# TODO py\n// TODO not python\n",
            "untitled:Untitled-1",
            Some("python"),
        );
        assert_eq!(afters(&t), ["py"]);
    }

    #[test]
    fn an_unterminated_block_opener_does_not_swallow_the_file() {
        assert_eq!(
            afters(&scan(aware(), "/* open\nTODO = 1\n// TODO real\n", "a.ts")),
            ["real"]
        );
        assert_eq!(
            afters(&scan(
                aware(),
                "x = \"\"\"\nTODO = 1\n# TODO real\n",
                "a.py"
            )),
            ["real"]
        );
    }

    #[test]
    fn crlf_comment_lines_keep_clean_afters() {
        let t = scan(aware(), "/*\r\n * TODO a */\r\n// FIXME b\r\n", "a.ts");
        assert_eq!(afters(&t), ["a", "b"]);
        assert_eq!(
            t[1].start,
            Position {
                line: 2,
                character: 0
            }
        );
    }

    #[test]
    fn invalid_utf8_and_non_ascii_before_the_tag_keep_positions() {
        let (on, off) = (
            build(&aware()).unwrap(),
            build(&CoreConfig::default()).unwrap(),
        );
        for text in [
            &b"caf\xe9 // TODO latin1\n"[..],
            b"// TODO caf\xe9\n",
            "ééé /* TODO é */\n".as_bytes(),
        ] {
            let t = scan_text(&on, text, "a.c", None);
            assert_eq!(t, scan_text(&off, text, "a.c", None));
            assert_eq!(t.len(), 1);
        }
        // A block continuation line with invalid bytes must not panic.
        let t = scan_text(
            &on,
            b"/*\n \xff\xfe TODO x\n * TODO y \xe9\n*/\n",
            "a.c",
            None,
        );
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].tag_start,
            Some(Position {
                line: 2,
                character: 3
            })
        );
    }

    #[test]
    fn case_insensitive_comment_aware_uses_the_configured_spelling() {
        let cfg = CoreConfig {
            regex_case_sensitive: false,
            ..aware()
        };
        let t = scan(cfg, "// todo lower\n", "a.ts");
        assert_eq!((t[0].tag.as_str(), t[0].after.as_str()), ("TODO", "lower"));
    }

    #[test]
    fn a_tag_far_behind_its_leader_keeps_its_todo() {
        // The text window is capped 1,000 bytes after the start; the tag is past that.
        let text = format!("//{}TODO far\n", " ".repeat(WINDOW_CAP + 50));
        let t = scan(aware(), &text, "a.ts");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].tag, "TODO");
        assert_eq!(t[0].tag_end, Some(t[0].end));
    }

    #[test]
    fn a_tag_with_a_line_break_does_not_disturb_the_comment_path() {
        // Such a tag makes the pattern multi-line. It cannot be the first token
        // of a comment on one line; the regex fallback still matches it.
        let cfg = CoreConfig {
            tags: vec!["TODO".into(), "A\nB".into()],
            ..aware()
        };
        assert!(build(&cfg).unwrap().multi_line);
        let text = "// TODO x\r\n// TODO y /* FIXME z */\n// A\nB\n// TODO w";
        let t = scan(cfg.clone(), text, "a.ts");
        assert_eq!(afters(&t), ["x", "y /* FIXME z */", "w"]);
        assert_eq!(
            t.iter().map(|t| t.start.line).collect::<Vec<_>>(),
            [0, 1, 4]
        );
        // A file with no known syntax is matched as in regex mode.
        let regex_mode = CoreConfig {
            comment_aware: false,
            whole_word: true,
            ..cfg.clone()
        };
        assert_eq!(
            scan(cfg, text, "notes.txt"),
            scan(regex_mode, text, "notes.txt")
        );
    }

    #[test]
    fn a_file_without_a_candidate_yields_nothing() {
        assert!(scan(aware(), "/* a */\nint x; // nothing here\n", "a.c").is_empty());
        assert!(scan(aware(), "", "a.c").is_empty());
    }

    #[test]
    fn streamed_files_judge_each_line_outside_a_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.ts");
        let mut body = "/*\n * TODO in block\n*/\n// TODO first\n".to_string();
        let filler = format!("{}\n", "a".repeat(1023));
        while body.len() <= HEAP_LIMIT {
            body.push_str(&filler);
        }
        body.push_str("TODO = 1\n// FIXME last\n");
        std::fs::write(&path, &body).unwrap();
        let p = build(&aware()).unwrap();
        let t = scan_file(&crate::fs::NativeFs, &p, &path).unwrap().unwrap();
        // The continuation line is not seen without whole-file block state, and
        // the code line is still rejected.
        assert_eq!(
            t.iter()
                .map(|t| (t.tag.as_str(), t.after.as_str()))
                .collect::<Vec<_>>(),
            [("TODO", "first"), ("FIXME", "last")]
        );
        assert_eq!(
            t[0].start,
            Position {
                line: 3,
                character: 0
            }
        );
        assert_eq!(t[1].start.line as usize, body.lines().count() - 1);
        // A streamed file with a NUL byte is binary on the comment path too.
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(b"\0\n// TODO after nul\n").unwrap();
        drop(file);
        assert!(scan_file(&crate::fs::NativeFs, &p, &path)
            .unwrap()
            .is_none());
    }
}
