//! The comment lexer of comment-aware detection: which lines start inside a
//! block comment, and which comments on a line have a tag as their first token.
//! Pure functions over bytes; every limit is biased towards keeping a todo.

use crate::comments::CommentSyntax;
use memchr::memmem;

/// Offsets within the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Where the todo's match starts: the leader or block opener (for a decorated
    /// leader, its last repeat before the tag), the first non-blank byte of a block
    /// continuation line, or 0 for a Markdown list item.
    pub start: usize,
    pub tag: (usize, usize),
    /// The tag sits in a block comment that was open at the line start, with no
    /// opener of its own on this line.
    pub in_block: bool,
}

/// Given a line and an offset in it, the end of the tag that starts exactly there.
pub type TagAt<'a> = &'a dyn Fn(&[u8], usize) -> Option<usize>;

/// Whether each line starts inside a block comment. `line_starts` are ascending
/// byte offsets of line starts in `text`.
///
/// The text is lexed once, from its start to the last requested line, as code,
/// block comments, line comments and double-quoted strings. An opener with no
/// closer after it does not open a block, and the first closer ends a block:
/// nesting is not tracked.
pub fn block_starts(text: &[u8], syntax: &CommentSyntax, line_starts: &[usize]) -> Vec<bool> {
    let mut out = vec![false; line_starts.len()];
    let any_opener = syntax
        .block
        .iter()
        .any(|(open, close)| usable(open, close) && memmem::find(text, open.as_bytes()).is_some());
    if line_starts.is_empty() || !any_opener {
        return out;
    }

    // Only a byte that can begin an opener, a leader or a string needs a closer look.
    let strings = tracks_strings(syntax);
    let mut interesting = [false; 256];
    for (open, close) in &syntax.block {
        if usable(open, close) {
            interesting[usize::from(open.as_bytes()[0])] = true;
        }
    }
    for leader in &syntax.line {
        if let Some(&first) = leader.as_bytes().first() {
            interesting[usize::from(first)] = true;
        }
    }
    interesting[usize::from(b'"')] |= strings;

    // A pair whose closer was once not found has no closer further on either.
    let mut dead = vec![false; syntax.block.len()];
    let mut next = 0;
    let mut i = 0;
    while i < text.len() {
        while next < line_starts.len() && line_starts[next] <= i {
            next += 1;
        }
        if next == line_starts.len() {
            break;
        }
        if !interesting[usize::from(text[i])] {
            i += 1;
            continue;
        }
        let pair = syntax.block.iter().enumerate().find(|(n, (open, close))| {
            !dead[*n] && usable(open, close) && text[i..].starts_with(open.as_bytes())
        });
        if let Some((n, (open, close))) = pair {
            let body = i + open.len();
            match memmem::find(&text[body..], close.as_bytes()) {
                Some(found) => {
                    // A line that starts on the closer still starts inside the block.
                    let close_at = body + found;
                    while next < line_starts.len() && line_starts[next] <= close_at {
                        out[next] = true;
                        next += 1;
                    }
                    i = close_at + close.len();
                    continue;
                }
                None => dead[n] = true,
            }
        }
        if leader_at(syntax, text, i).is_some() {
            match memchr::memchr(b'\n', &text[i..]) {
                Some(newline) => i += newline + 1,
                None => break,
            }
            continue;
        }
        if strings && text[i] == b'"' {
            if let Some(end) = string_end(text, i, text.len()) {
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Appends to `out` one hit for every comment on `line` whose first token is a
/// tag, in line order. `line` has no terminator. `out` is not cleared: the caller
/// clears and reuses one buffer, so a line with no hit allocates nothing.
pub fn accept_line(
    line: &[u8],
    in_block: bool,
    syntax: &CommentSyntax,
    markdown: bool,
    tag_at: TagAt,
    out: &mut Vec<Hit>,
) {
    let before = out.len();
    lex_line(line, in_block, syntax, tag_at, out);
    if markdown && out.len() == before {
        if let Some(tag) = list_item_tag(line, tag_at) {
            out.push(Hit {
                start: 0,
                tag,
                in_block: false,
            });
        }
    }
}

fn lex_line(
    line: &[u8],
    in_block: bool,
    syntax: &CommentSyntax,
    tag_at: TagAt,
    out: &mut Vec<Hit>,
) {
    let strings = tracks_strings(syntax);
    let mut i = 0;
    // Code is lexed up to `bound`. While `resume` is set, the line began inside a
    // block whose closer starts at `bound` and ends at `resume`: the block state
    // may be wrong (a false block, opened by a glob in a single-quoted string), so
    // the text before the closer is searched for one comment start as if it were
    // code, and after it lexing goes on in code behind the closer.
    let mut bound = line.len();
    let mut resume = None;

    if in_block {
        let closer = first_closer(syntax, line);
        let limit = closer.map_or(line.len(), |(at, _)| at);
        let first = skip(line, 0, limit, is_blank);
        let token = skip(line, first, limit, |b| is_blank(b) || is_decoration(b));
        let tag = if token < limit {
            tag_at(line, token)
        } else {
            None
        };
        match (tag, closer) {
            (Some(end), _) => {
                out.push(Hit {
                    start: first,
                    tag: (token, end),
                    in_block: true,
                });
                match closer {
                    Some((_, close_end)) => i = close_end,
                    None => return,
                }
            }
            (None, Some((close_at, close_end))) => {
                bound = close_at;
                resume = Some(close_end);
            }
            (None, None) => {}
        }
    }

    loop {
        if i >= bound {
            match resume.take() {
                Some(after_closer) => {
                    i = after_closer;
                    bound = line.len();
                    continue;
                }
                None => return,
            }
        }
        // Block openers are tested before the quote, so Python's `"""` opens a block.
        if let Some((open, close)) = opener_at(syntax, line, i) {
            let body = i + open.len();
            let close_at = memmem::find(&line[body..], close).map(|at| body + at);
            judge(line, i, open, close_at.unwrap_or(line.len()), tag_at, out);
            let own_end = close_at.map(|at| at + close.len());
            match (own_end, resume.take()) {
                (Some(end), after_closer) => i = end.max(after_closer.unwrap_or(0)),
                (None, Some(after_closer)) => i = after_closer,
                // A block with no closer on the line ends the line.
                (None, None) => return,
            }
            bound = line.len();
            continue;
        }
        if let Some(leader) = leader_at(syntax, line, i) {
            // A line comment runs to the line end, tag or no tag. Only on a line
            // that began inside a block does lexing go on, behind the closer.
            judge(line, i, leader, bound, tag_at, out);
            match resume.take() {
                Some(after_closer) => {
                    i = after_closer;
                    bound = line.len();
                    continue;
                }
                None => return,
            }
        }
        if strings && line[i] == b'"' {
            // A quote with no closing quote is ordinary text.
            if let Some(end) = string_end(line, i, bound) {
                i = end;
                continue;
            }
        }
        i += 1;
    }
}

/// Judges the comment that `marker` (a line leader or a block opener) starts at
/// `start`: between the marker and the tag there may be only whitespace and
/// decoration characters, and nothing at or past `limit` (the block's closer, or
/// the line end) is looked at.
fn judge(
    line: &[u8],
    start: usize,
    marker: &[u8],
    limit: usize,
    tag_at: TagAt,
    out: &mut Vec<Hit>,
) {
    let text = start + marker.len();
    let repeat = marker[marker.len() - 1];
    let token = skip(line, text, limit, |b| {
        is_blank(b) || is_decoration(b) || b == repeat
    });
    if token >= limit {
        return;
    }
    let Some(end) = tag_at(line, token) else {
        return;
    };
    // The default regex starts at the last repeat of the leader that has only
    // whitespace between it and the tag, so the hit starts there too.
    let mut gap = token;
    while gap > text && is_blank(line[gap - 1]) {
        gap -= 1;
    }
    let start = if line[..gap].ends_with(marker) {
        gap - marker.len()
    } else {
        start
    };
    out.push(Hit {
        start,
        tag: (token, end),
        in_block: false,
    });
}

/// The tag of a Markdown list item: `^[ \t]*(-|\*|\+|\d+[.)])[ \t]+` then a tag.
fn list_item_tag(line: &[u8], tag_at: TagAt) -> Option<(usize, usize)> {
    let space = |b: u8| b == b' ' || b == b'\t';
    let marker = skip(line, 0, line.len(), space);
    let after_marker = match *line.get(marker)? {
        b'-' | b'*' | b'+' => marker + 1,
        b'0'..=b'9' => {
            let digits = skip(line, marker, line.len(), |b| b.is_ascii_digit());
            match *line.get(digits)? {
                b'.' | b')' => digits + 1,
                _ => return None,
            }
        }
        _ => return None,
    };
    let token = skip(line, after_marker, line.len(), space);
    if token == after_marker {
        return None;
    }
    tag_at(line, token).map(|end| (token, end))
}

/// The first index at or after `from`, below `limit`, whose byte fails `keep`.
fn skip(line: &[u8], from: usize, limit: usize, keep: impl Fn(u8) -> bool) -> usize {
    let limit = limit.min(line.len());
    let mut at = from;
    while at < limit && keep(line[at]) {
        at += 1;
    }
    at
}

fn is_blank(b: u8) -> bool {
    b.is_ascii_whitespace()
}

fn is_decoration(b: u8) -> bool {
    b == b'*' || b == b'!'
}

/// A word character for the leader boundary test: ASCII alphanumeric, `_`, or
/// any byte of a multi-byte character.
fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

fn usable(open: &str, close: &str) -> bool {
    !open.is_empty() && !close.is_empty()
}

/// Strings are not tracked when a line leader is the quote itself (Vim).
fn tracks_strings(syntax: &CommentSyntax) -> bool {
    !syntax.line.iter().any(|leader| leader == "\"")
}

fn opener_at<'s>(
    syntax: &'s CommentSyntax,
    text: &[u8],
    at: usize,
) -> Option<(&'s [u8], &'s [u8])> {
    syntax
        .block
        .iter()
        .find(|(open, close)| usable(open, close) && text[at..].starts_with(open.as_bytes()))
        .map(|(open, close)| (open.as_bytes(), close.as_bytes()))
}

/// The line leader that starts at `at`. A leader that begins with a word
/// character (a custom `REM`) is one only at the line start or after a non-word
/// byte, so the `REM` inside `LOREM` is not a leader.
fn leader_at<'s>(syntax: &'s CommentSyntax, text: &[u8], at: usize) -> Option<&'s [u8]> {
    syntax
        .line
        .iter()
        .map(|leader| leader.as_bytes())
        .find(|leader| {
            !leader.is_empty()
                && text[at..].starts_with(leader)
                && !(is_word(leader[0]) && at > 0 && is_word(text[at - 1]))
        })
}

/// The earliest closer of any block pair on the line, as (start, end).
fn first_closer(syntax: &CommentSyntax, line: &[u8]) -> Option<(usize, usize)> {
    syntax
        .block
        .iter()
        .filter(|(open, close)| usable(open, close))
        .filter_map(|(_, close)| {
            memmem::find(line, close.as_bytes()).map(|at| (at, at + close.len()))
        })
        .min()
}

/// The offset after the closing quote of the string that opens at `at`, when
/// that quote comes before `limit` and before the line ends. Backslash escapes
/// are honoured.
fn string_end(text: &[u8], at: usize, limit: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < limit {
        match text[i] {
            b'"' => return Some(i + 1),
            b'\n' => return None,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::LazyLock;

    fn syn(line: &[&str], block: &[(&str, &str)]) -> CommentSyntax {
        CommentSyntax {
            line: line.iter().map(|l| l.to_string()).collect(),
            block: block
                .iter()
                .map(|(o, c)| (o.to_string(), c.to_string()))
                .collect(),
        }
    }

    static C: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&["//"], &[("/*", "*/")]));
    static HASH: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&["#"], &[]));
    static PY: LazyLock<CommentSyntax> =
        LazyLock::new(|| syn(&["#"], &[("\"\"\"", "\"\"\""), ("'''", "'''")]));
    static HTML: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&[], &[("<!--", "-->")]));
    static PHP: LazyLock<CommentSyntax> =
        LazyLock::new(|| syn(&["//", "#"], &[("/*", "*/"), ("<!--", "-->")]));
    static SEMI: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&[";"], &[]));
    static VIM: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&["\""], &[]));
    static REM: LazyLock<CommentSyntax> = LazyLock::new(|| syn(&["REM"], &[]));

    /// Accepts `TODO`, `FIXME`, `BUG` and `[ ]` at exactly `at`, with no word boundaries.
    fn tags(line: &[u8], at: usize) -> Option<usize> {
        let rest = line.get(at..)?;
        ["TODO", "FIXME", "BUG", "[ ]"]
            .iter()
            .find(|t| rest.starts_with(t.as_bytes()))
            .map(|t| at + t.len())
    }

    fn all(s: &CommentSyntax, line: &str, in_block: bool) -> Vec<Hit> {
        let mut out = Vec::new();
        accept_line(line.as_bytes(), in_block, s, false, &tags, &mut out);
        out
    }

    fn hits(s: &CommentSyntax, line: &str, in_block: bool) -> Vec<(usize, usize)> {
        all(s, line, in_block)
            .iter()
            .map(|h| (h.start, h.tag.0))
            .collect()
    }

    fn hit(s: &CommentSyntax, line: &str, in_block: bool) -> Option<(usize, usize)> {
        hits(s, line, in_block).first().copied()
    }

    fn md(line: &str) -> Option<(usize, usize)> {
        let mut out = Vec::new();
        accept_line(line.as_bytes(), false, &HTML, true, &tags, &mut out);
        out.first().map(|h| (h.start, h.tag.0))
    }

    /// `block_starts` over the starts of the given 0-based lines.
    fn starts(s: &CommentSyntax, text: &str, lines: &[usize]) -> Vec<bool> {
        let mut offsets = vec![0];
        offsets.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let wanted: Vec<usize> = lines.iter().map(|&l| offsets[l]).collect();
        block_starts(text.as_bytes(), s, &wanted)
    }

    #[test]
    fn a_tag_counts_as_the_first_token_of_a_comment() {
        assert_eq!(hit(&C, "// TODO a", false), Some((0, 3)));
        assert_eq!(hit(&C, "x = 1; // TODO a", false), Some((7, 10)));
        assert_eq!(hit(&C, "/* TODO a */", false), Some((0, 3)));
        assert_eq!(hit(&C, "//TODO", false), Some((0, 2)));
        assert_eq!(hit(&C, "// see TODO", false), None);
        assert_eq!(hit(&C, "TODO = 1", false), None);
        assert_eq!(hit(&C, "# TODO a", false), None);
        assert_eq!(hit(&SEMI, "# TODO a", false), None);
    }

    #[test]
    fn decoration_characters_may_precede_the_tag() {
        // (start, tag start). The start is where the default regex starts when it matches:
        // the last leader repeat before the tag. `//!` and `/**` start at the comment start.
        for (s, line, want) in [
            (&C, "/// TODO", (1, 4)),
            (&C, "//// TODO", (2, 5)),
            (&C, "//! TODO", (0, 4)),
            (&C, "/** TODO", (0, 4)),
            (&HASH, "## TODO", (1, 3)),
            (&HASH, "# # TODO", (2, 4)),
            (&SEMI, ";;; TODO", (2, 4)),
            (&C, "x(); /// TODO", (6, 9)),
        ] {
            assert_eq!(hit(s, line, false), Some(want), "{line}");
        }
        assert_eq!(hit(&C, " * TODO a", true), Some((1, 3)));
        assert_eq!(hit(&C, "   TODO a", true), Some((3, 3)));
        assert_eq!(
            hit(&C, "// - TODO", false),
            None,
            "- is not a decoration character"
        );
    }

    #[test]
    fn leaders_inside_double_quoted_strings_are_not_comments() {
        assert_eq!(hit(&C, r#"s = "http://TODO";"#, false), None);
        assert_eq!(hit(&C, r#"s = "a" // TODO b"#, false), Some((8, 11)));
        assert_eq!(
            hit(&C, r#"s = "a\"b // x" // TODO c"#, false),
            Some((16, 19))
        );
        assert_eq!(
            hit(&C, r#"s = "open // TODO b"#, false),
            Some((10, 13)),
            "an unclosed quote is ignored"
        );
        assert_eq!(
            hit(&C, "let c = 'a'; // TODO d", false),
            Some((13, 16)),
            "single quotes are not strings"
        );
        assert_eq!(hit(&C, "fn f<'a>() {} // TODO e", false), Some((14, 17)));
        assert_eq!(
            hit(&VIM, "\" TODO x", false),
            Some((0, 2)),
            "a quote leader turns string tracking off"
        );
        assert_eq!(hit(&PY, r#"x = "a # TODO""#, false), None);
        assert_eq!(
            hit(&PY, r#""""TODO doc"#, false),
            Some((0, 3)),
            "the block opener is tested before the quote"
        );
    }

    #[test]
    fn every_qualifying_comment_on_a_line_counts() {
        assert_eq!(
            hits(&C, "/* TODO a */ x /* FIXME b */", false),
            [(0, 3), (15, 18)]
        );
        assert_eq!(
            hits(&C, "/* TODO a */ foo(); // FIXME b", false),
            [(0, 3), (20, 23)]
        );
        assert_eq!(
            hits(&C, " * TODO a */ // FIXME b", true),
            [(1, 3), (13, 16)]
        );
        // A line comment runs to the end of the line: nothing after its leader is a second comment.
        assert_eq!(hits(&PHP, "// TODO a # FIXME b", false), [(0, 3)]);
        assert_eq!(hits(&C, "// TODO a /* FIXME b */", false), [(0, 3)]);
        assert!(hits(&C, "// note // TODO b", false).is_empty());
        // `out` is appended to, not cleared.
        let mut out = vec![Hit {
            start: 9,
            tag: (9, 9),
            in_block: false,
        }];
        accept_line(b"// TODO a", false, &C, false, &tags, &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn a_false_block_does_not_hide_block_comments() {
        // `in_block` is true but wrong, as after `const a = '**/*.ts';`.
        assert_eq!(hit(&C, "/* TODO x */", true), Some((0, 3)));
        assert_eq!(hit(&C, "/** TODO x", true), Some((0, 4)));
        assert_eq!(hit(&C, "foo(); /* TODO x */", true), Some((7, 10)));
        assert_eq!(hit(&C, "// FIXME x", true), Some((0, 3)));
        // The rescued hit has its opener on the line, so it is not a continuation line.
        assert!(!all(&C, "/* TODO x */", true)[0].in_block);
        assert!(all(&C, " * TODO x */", true)[0].in_block);
        // The block state itself stays wrong; pinned so nobody "fixes" it by tracking single quotes.
        assert_eq!(
            starts(
                &C,
                "const a = '**/*.ts';\n// FIXME one\n/* TODO two */\nx\n",
                &[1, 2, 3]
            ),
            [true, true, false]
        );
    }

    #[test]
    fn a_closed_block_does_not_hide_a_later_comment() {
        assert_eq!(hit(&C, "/* a */ // TODO b", false), Some((8, 11)));
        assert_eq!(hit(&C, "/* a */ /* TODO b */", false), Some((8, 11)));
        assert_eq!(hit(&C, " */ // TODO x", true), Some((4, 7)));
        assert_eq!(hit(&C, "end */ TODO = 1", true), None);
        assert_eq!(
            hit(&C, "*/ TODO = 1", true),
            None,
            "decoration skipping stops at the closer"
        );
    }

    #[test]
    fn a_line_leader_is_honoured_inside_a_block() {
        assert_eq!(hit(&PY, "x = 1  # TODO y", true), Some((7, 9)));
        assert_eq!(hit(&PY, "plain words", true), None);
    }

    #[test]
    fn a_word_leader_needs_its_tag_as_first_token() {
        assert_eq!(hit(&REM, "REM TODO x", false), Some((0, 4)));
        assert_eq!(hit(&REM, "REMOVE TODO", false), None);
        assert_eq!(hit(&REM, "PREMIUM TODO", false), None);
        // The leader inside a longer word is not a leader, even with a tag right after it.
        assert_eq!(hit(&REM, "LOREM TODO x", false), None);
        assert_eq!(hit(&REM, "PREM TODO", false), None);
        assert_eq!(hit(&REM, "x = 1 REM TODO y", false), Some((6, 10)));
    }

    #[test]
    fn markdown_list_items_count_and_other_text_does_not() {
        assert_eq!(md("- [ ] write docs"), Some((0, 2)));
        assert_eq!(md("  - [ ] nested"), Some((0, 4)));
        assert_eq!(md("1. TODO a"), Some((0, 3)));
        assert_eq!(md("2) TODO a"), Some((0, 3)));
        assert_eq!(md("* FIXME a"), Some((0, 2)));
        assert_eq!(md("+ BUG a"), Some((0, 2)));
        assert_eq!(md("<!-- TODO x -->"), Some((0, 5)));
        assert_eq!(md("# BUG fixes"), None);
        assert_eq!(md("TODO plain"), None);
        assert_eq!(md("- see TODO"), None);
        assert_eq!(md("-TODO"), None, "a list marker needs a space");
        assert_eq!(hit(&HTML, "- [ ] not markdown", false), None);
    }

    #[test]
    fn block_state_carries_across_lines() {
        // starts("...", &[1, 3]) = block_starts over the starts of lines 1 and 3.
        assert_eq!(
            starts(&C, "/**\n * TODO a\n */\nint x; // TODO b\n", &[1, 3]),
            [true, false]
        );
        assert_eq!(
            starts(&C, "/**\r\n * TODO a\r\n */\r\nx\r\n", &[1, 3]),
            [true, false]
        );
        assert_eq!(
            starts(&HTML, "<!--\nTODO inner\n-->\nTODO outer\n", &[1, 3]),
            [true, false]
        );
        assert_eq!(
            starts(&PY, "\"\"\"\nTODO doc\n\"\"\"\nTODO = 1\n", &[1, 3]),
            [true, false]
        );
        assert_eq!(
            starts(&PHP, "<!--\nTODO a\n-->\n/*\nTODO b\n*/\n", &[1, 4]),
            [true, true]
        );
    }

    #[test]
    fn block_state_is_biased_towards_code() {
        assert_eq!(
            starts(&C, "/* open\nTODO = 1\n", &[1]),
            [false],
            "an unterminated opener is ignored"
        );
        assert_eq!(
            starts(&C, "s = \"/*\";\nTODO x\n*/\n", &[1]),
            [false],
            "an opener in a string"
        );
        assert_eq!(
            starts(&C, "// /* not a block\nTODO = 1\n*/\n", &[1]),
            [false],
            "an opener after a line leader"
        );
        assert_eq!(
            starts(&C, "/* a /* b */\nTODO x */\n", &[1]),
            [false],
            "nesting is not tracked"
        );
        assert_eq!(starts(&HASH, "# TODO\nx\n", &[1]), [false]);
        assert_eq!(starts(&C, "no opener here\nTODO\n", &[1]), [false]);
        assert!(block_starts(b"", &C, &[]).is_empty());
    }

    #[test]
    fn arbitrary_bytes_never_panic_and_hits_stay_in_the_line() {
        // A fixed pseudo-random walk over the bytes the lexer treats specially.
        let alphabet: &[&[u8]] = &[
            b"/",
            b"*",
            b"#",
            b"\"",
            b"'",
            b"\\",
            b" ",
            b"-",
            b"<",
            b"!",
            b">",
            b";",
            b"\n",
            b"\r",
            b"TODO",
            b"[ ]",
            b"REM",
            b"x",
            b"1.",
            "é".as_bytes(),
            b"\xff",
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        let mut out = Vec::new();
        for _ in 0..4000 {
            let mut text = Vec::new();
            for _ in 0..next() % 24 {
                text.extend_from_slice(alphabet[next() % alphabet.len()]);
            }
            let line_starts: Vec<usize> = std::iter::once(0)
                .chain(memchr::memchr_iter(b'\n', &text).map(|i| i + 1))
                .collect();
            for s in [&*C, &*HASH, &*PY, &*HTML, &*PHP, &*SEMI, &*VIM, &*REM] {
                assert_eq!(
                    block_starts(&text, s, &line_starts).len(),
                    line_starts.len()
                );
                for line in text.split(|&b| b == b'\n') {
                    for in_block in [false, true] {
                        out.clear();
                        accept_line(line, in_block, s, true, &tags, &mut out);
                        for h in &out {
                            assert!(
                                h.start <= h.tag.0 && h.tag.0 < h.tag.1 && h.tag.1 <= line.len()
                            );
                        }
                        assert!(out.windows(2).all(|w| w[0].tag.1 <= w[1].start), "{out:?}");
                    }
                }
            }
        }
    }
}
