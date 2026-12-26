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

/// For each line, the block comment it starts inside: the index in
/// `syntax.block` of the open pair, or `None`. `line_starts` are ascending byte
/// offsets of line starts in `text`.
///
/// The text is lexed once, from its start to the last requested line, as code,
/// block comments, line comments and double-quoted strings. An opener with no
/// closer after it does not open a block, and the first closer ends a block:
/// nesting is not tracked. A line leader that is [`doubtful`] does not hide an
/// opener behind it.
pub fn block_starts(
    text: &[u8],
    syntax: &CommentSyntax,
    line_starts: &[usize],
) -> Vec<Option<usize>> {
    let mut out = vec![None; line_starts.len()];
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
    let mut string_ends = StringEnds::default();
    let mut quotes = Quotes::new(strings);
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
                        out[next] = Some(n);
                        next += 1;
                    }
                    let end = close_at + close.len();
                    if quotes.around(text, i).is_none() {
                        quotes.restart(end);
                    }
                    i = end;
                    continue;
                }
                None => dead[n] = true,
            }
        }
        if let Some(leader) = leader_at(syntax, text, i) {
            if doubtful(text, i, &mut quotes) {
                i += leader.len();
                continue;
            }
            match memchr::memchr(b'\n', &text[i..]) {
                Some(newline) => i += newline + 1,
                None => break,
            }
            continue;
        }
        if strings && text[i] == b'"' {
            if let Some(end) = string_ends.find(text, i, text.len()) {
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
/// clears and reuses one buffer.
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
    if !markdown {
        return;
    }
    if let Some(tag) = list_item_tag(line, tag_at) {
        // The item's tag comes before any comment behind it. When the lexer has
        // it already, as in a block comment, the lexer's hit stands.
        if out.get(before).is_none_or(|first| first.tag.0 >= tag.1) {
            out.insert(
                before,
                Hit {
                    start: 0,
                    tag,
                    in_block: false,
                },
            );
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
    let mut string_ends = StringEnds::default();
    let mut quotes = Quotes::new(strings);
    let mut closers = Closers::default();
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
        let first = skip_blank(line, 0, limit, |_| false);
        let token = skip_blank(line, first, limit, is_decoration);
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
                    Some((_, close_end)) => {
                        i = close_end;
                        quotes.restart(i);
                    }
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
            let Some(after_closer) = resume.take() else {
                return;
            };
            // No comment start before the closer. When the pair's opener is its
            // closer (Python's quotes), a wrong block state makes this "closer" an
            // opener, so it is judged as one. With a tag behind it, it was an
            // opener: lexing goes on behind its own closer. With none, it was the
            // closer, and code follows it.
            if let Some(close) = symmetric_closer(syntax, line, bound, after_closer) {
                let own_close =
                    memmem::find(&line[after_closer..], close).map(|at| after_closer + at);
                let limit = own_close.unwrap_or(line.len());
                if judge(line, bound, close, limit, tag_at, out).is_ok() {
                    match own_close {
                        Some(at) => i = at + close.len(),
                        None => return,
                    }
                    bound = line.len();
                    quotes.restart(i);
                    continue;
                }
            }
            i = after_closer;
            bound = line.len();
            quotes.restart(i);
            continue;
        }
        // Block openers are tested before the quote, so Python's `"""` opens a block.
        if let Some((n, open, close)) = opener_at(syntax, line, i) {
            let close_at = closers.find(line, n, close, i + open.len());
            let judged = judge(line, i, open, close_at.unwrap_or(line.len()), tag_at, out);
            let quoted = quotes.around(line, i);
            if let Err(token) = judged {
                // With no tag, an opener that nothing closes on this line, or
                // only something behind the quotes it stands in, may be text
                // such as the glob `'src/*'`: a comment behind it still counts.
                if close_at.is_none_or(|at| quoted.is_some_and(|end| end <= at)) {
                    i = token;
                    continue;
                }
            }
            let own_end = close_at.map(|at| at + close.len());
            match (own_end, resume.take()) {
                (Some(end), after_closer) => i = end.max(after_closer.unwrap_or(0)),
                (None, Some(after_closer)) => i = after_closer,
                // A block with no closer on the line ends the line.
                (None, None) => return,
            }
            bound = line.len();
            if quoted.is_none() {
                quotes.restart(i);
            }
            continue;
        }
        if let Some(leader) = leader_at(syntax, line, i) {
            if let Err(token) = judge(line, i, leader, bound, tag_at, out) {
                if doubtful(line, i, &mut quotes) {
                    i = token;
                    continue;
                }
            }
            // A line comment runs to the line end, tag or no tag. Only on a line
            // that began inside a block does lexing go on, behind the closer.
            match resume.take() {
                Some(after_closer) => {
                    i = after_closer;
                    bound = line.len();
                    quotes.restart(i);
                    continue;
                }
                None => return,
            }
        }
        if strings && line[i] == b'"' {
            // A quote with no closing quote is ordinary text.
            if let Some(end) = string_ends.find(line, i, bound) {
                i = end;
                continue;
            }
        }
        i += 1;
    }
}

/// The leaders of the default regex (`config::DEFAULT_REGEX`) that are text.
const REGEX_LEADERS: [&[u8]; 5] = [b"//", b"#", b"<!--", b";", b"/*"];

/// Judges the comment that `marker` (a line leader or a block opener) starts at
/// `start`, and pushes its hit: between the marker and the tag there may be only
/// whitespace and decoration characters, and nothing at or past `limit` (the
/// block's closer, or the line end) is looked at. Without a hit, the error is
/// the offset behind those characters, where lexing may go on.
fn judge(
    line: &[u8],
    start: usize,
    marker: &[u8],
    limit: usize,
    tag_at: TagAt,
    out: &mut Vec<Hit>,
) -> Result<(), usize> {
    let text = start + marker.len();
    let repeat = marker[marker.len() - 1];
    let token = skip_blank(line, text, limit, |b| is_decoration(b) || b == repeat);
    if token >= limit {
        return Err(token);
    }
    let Some(end) = tag_at(line, token) else {
        return Err(token);
    };
    // The hit starts where the default regex starts when it matches here: at the
    // regex leader that has only whitespace between it and the tag, which may be
    // a repeat of the marker (`/// TODO`) or another leader that the decoration
    // run ends in (`//* TODO`), but never before the comment. A marker the regex
    // does not know follows the same rule with its own last repeat.
    let mut gap = token;
    loop {
        match blank_before(line, gap, text) {
            0 => break,
            n => gap -= n,
        }
    }
    let run = &line[..gap];
    let fits = |leader: &[u8]| {
        (run.ends_with(leader) && gap - leader.len() >= start).then(|| gap - leader.len())
    };
    let start = REGEX_LEADERS
        .iter()
        .filter_map(|leader| fits(leader))
        .min()
        .or_else(|| fits(marker))
        .unwrap_or(start);
    out.push(Hit {
        start,
        tag: (token, end),
        in_block: false,
    });
    Ok(())
}

/// Whether the line leader at `at` is probably not a comment: it is glued to
/// the text before it (`http://`, `'#fff'`, `$#`), or it stands between two
/// single quotes or backticks of its line. Such a leader still counts when a tag
/// follows it, but without one it does not hide a comment behind it.
fn doubtful(text: &[u8], at: usize, quotes: &mut Quotes) -> bool {
    (at > 0 && blank_before(text, at, 0) == 0) || quotes.around(text, at).is_some()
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

/// The first index at or after `from`, below `limit`, that starts neither a
/// whitespace character nor a byte that `extra` accepts.
fn skip_blank(line: &[u8], from: usize, limit: usize, extra: impl Fn(u8) -> bool) -> usize {
    let limit = limit.min(line.len());
    let mut at = from;
    while at < limit {
        match blank_at(line, at, limit) {
            0 if extra(line[at]) => at += 1,
            0 => break,
            n => at += n,
        }
    }
    at
}

/// The byte length of the whitespace character that starts at `at` and ends at
/// or before `limit`, or 0 when there is none. Whitespace is what `\s` of the
/// default regex matches, the Unicode `White_Space` set, in UTF-8: a no-break
/// space after a leader must not cost the todo.
fn blank_at(line: &[u8], at: usize, limit: usize) -> usize {
    match line.get(at..limit).unwrap_or_default() {
        [0x09..=0x0d | b' ', ..] => 1,
        // U+0085, U+00A0
        [0xc2, 0x85 | 0xa0, ..] => 2,
        // U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000
        [0xe1, 0x9a, 0x80, ..]
        | [0xe2, 0x80, 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf, ..]
        | [0xe2, 0x81, 0x9f, ..]
        | [0xe3, 0x80, 0x80, ..] => 3,
        _ => 0,
    }
}

/// The byte length of the whitespace character that ends at `at` and starts at
/// or after `floor`, or 0.
fn blank_before(line: &[u8], at: usize, floor: usize) -> usize {
    (1..=3)
        .find(|&n| at >= floor + n && blank_at(line, at - n, at) == n)
        .unwrap_or(0)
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

/// The block opener that starts at `at`: its pair's index, opener and closer.
fn opener_at<'s>(
    syntax: &'s CommentSyntax,
    text: &[u8],
    at: usize,
) -> Option<(usize, &'s [u8], &'s [u8])> {
    syntax
        .block
        .iter()
        .enumerate()
        .find(|(_, (open, close))| usable(open, close) && text[at..].starts_with(open.as_bytes()))
        .map(|(n, (open, close))| (n, open.as_bytes(), close.as_bytes()))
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

/// The closer at `at..end`, when it belongs to a pair whose opener is the same text.
fn symmetric_closer<'s>(
    syntax: &'s CommentSyntax,
    line: &[u8],
    at: usize,
    end: usize,
) -> Option<&'s [u8]> {
    syntax
        .block
        .iter()
        .filter(|(open, close)| usable(open, close) && open == close)
        .map(|(_, close)| close.as_bytes())
        .find(|close| line.get(at..end) == Some(*close))
}

/// Finds closing quotes, and remembers where a search for one failed, so that a
/// line full of escaped quotes is not searched to its end from each of them.
/// Calls come with the same text and ascending offsets.
#[derive(Default)]
struct StringEnds {
    /// Per quote character, the offset up to which there is no closing quote.
    none_before: [usize; 3],
}

impl StringEnds {
    /// The offset after the closing quote of the string that the quote at `at`
    /// opens, when that quote comes before `limit` and before the line ends.
    /// Backslash escapes are honoured.
    fn find(&mut self, text: &[u8], at: usize, limit: usize) -> Option<usize> {
        let quote = text[at];
        let none_before = &mut self.none_before[match quote {
            b'"' => 0,
            b'\'' => 1,
            _ => 2,
        }];
        // A quote that the failed search passed was an escaped one to it, so a
        // search from here would see the same escapes and fail at the same place.
        if at < *none_before {
            return None;
        }
        let mut i = at + 1;
        while i < limit {
            match text[i] {
                b if b == quote => return Some(i + 1),
                b'\n' => break,
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
        *none_before = i.min(limit);
        None
    }
}

/// Which offsets of a line stand between two single quotes or two backticks.
/// Such quotes are not strings to the lexer, since an apostrophe or a Rust
/// lifetime looks the same; they only make a marker between them [`doubtful`].
struct Quotes {
    /// Double-quoted strings are skipped.
    strings: bool,
    ends: StringEnds,
    /// Quotes before this offset are paired.
    at: usize,
    /// The end of the last pair.
    end: usize,
}

impl Quotes {
    fn new(strings: bool) -> Self {
        Self {
            strings,
            ends: StringEnds::default(),
            at: 0,
            end: 0,
        }
    }

    /// The end of the pair of quotes around `at`. Offsets must ascend from call
    /// to call. Reads the text from the line start, or from where it last stopped.
    fn around(&mut self, text: &[u8], at: usize) -> Option<usize> {
        if let Some(newline) = memchr::memrchr(b'\n', text.get(self.at..at).unwrap_or_default()) {
            self.at += newline + 1;
        }
        while self.at < at {
            let quote = text[self.at];
            let pair = quote == b'\'' || quote == b'`';
            if pair || (self.strings && quote == b'"') {
                if let Some(end) = self.ends.find(text, self.at, text.len()) {
                    if pair {
                        self.end = end;
                    }
                    self.at = end;
                    continue;
                }
            }
            self.at += 1;
        }
        (self.end > at).then_some(self.end)
    }

    /// Pairs quotes anew from `at`, behind a comment whose quotes do not count.
    fn restart(&mut self, at: usize) {
        self.at = at;
        self.end = 0;
    }
}

/// The next closer of each block pair on one line, remembered so that a line
/// full of openers is not searched to its end from each of them.
#[derive(Default)]
struct Closers(Vec<(usize, Option<usize>)>);

impl Closers {
    /// The first `close`, of pair `n`, at or after `from`, which ascends from
    /// call to call.
    fn find(&mut self, line: &[u8], n: usize, close: &[u8], from: usize) -> Option<usize> {
        let known = self.0.iter().position(|(pair, _)| *pair == n);
        if let Some(k) = known {
            let next = self.0[k].1;
            if next.is_none_or(|at| at >= from) {
                return next;
            }
        }
        let next = memmem::find(&line[from..], close).map(|at| from + at);
        match known {
            Some(k) => self.0[k].1 = next,
            None => self.0.push((n, next)),
        }
        next
    }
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

    fn md_all(line: &str, in_block: bool) -> Vec<Hit> {
        let mut out = Vec::new();
        accept_line(line.as_bytes(), in_block, &HTML, true, &tags, &mut out);
        out
    }

    fn md(line: &str) -> Option<(usize, usize)> {
        md_all(line, false).first().map(|h| (h.start, h.tag.0))
    }

    /// Whether each of the given 0-based lines starts inside a block.
    fn starts(s: &CommentSyntax, text: &str, lines: &[usize]) -> Vec<bool> {
        let mut offsets = vec![0];
        offsets.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let wanted: Vec<usize> = lines.iter().map(|&l| offsets[l]).collect();
        block_starts(text.as_bytes(), s, &wanted)
            .iter()
            .map(Option::is_some)
            .collect()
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
    fn whitespace_before_the_tag_is_what_the_regex_calls_whitespace() {
        // The default regex's `\s*` is Unicode, so a no-break space after the leader
        // (Option-Space on macOS) must not cost the todo.
        assert_eq!(hit(&C, "//\u{a0}TODO", false), Some((0, 4)));
        assert_eq!(hit(&C, "//\x0bTODO", false), Some((0, 3)));
        assert_eq!(
            hit(&C, "// \u{3000}\u{2003}\u{85} TODO", false),
            Some((0, 12))
        );
        assert_eq!(hit(&C, "///\u{a0}TODO", false), Some((1, 5)));
        assert_eq!(hit(&C, "\u{a0}*\u{2009}TODO a", true), Some((2, 6)));
        assert_eq!(hit(&C, "\u{a0}*/ TODO = 1", true), None);
        // Only whole whitespace characters: another character, or a cut-off one, is text.
        assert_eq!(hit(&C, "//\u{a1}TODO", false), None);
        assert_eq!(hit(&C, "//\u{200b}TODO", false), None);
        let mut out = Vec::new();
        accept_line(b"//\xc2TODO", false, &C, false, &tags, &mut out);
        accept_line(b"//\xe2\x80", false, &C, false, &tags, &mut out);
        accept_line(b"/*\xe2\x80*/\x80TODO", false, &C, false, &tags, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn the_regex_leaders_are_those_of_the_default_regex() {
        let listed: Vec<String> = REGEX_LEADERS
            .iter()
            .map(|l| String::from_utf8_lossy(l).replace('*', r"\*"))
            .collect();
        let want = format!("({}|^|", listed.join("|"));
        assert!(crate::config::DEFAULT_REGEX.starts_with(&want), "{want}");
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
            // Another leader of the default regex ends right before the tag.
            (&C, "//* TODO", (1, 4)),
            (&C, "///* TODO", (2, 5)),
        ] {
            assert_eq!(hit(s, line, false), Some(want), "{line}");
        }
        for (s, line, want) in [
            (syn(&[";;"], &[]), ";; TODO", (1, 3)),
            (syn(&[], &[("<#", "#>")]), "<# TODO x #>", (1, 3)),
            // A leader the default regex does not know keeps the last-repeat rule.
            (syn(&["%"], &[]), "%% TODO", (1, 3)),
            (syn(&["--"], &[]), "---- TODO", (2, 5)),
            // The start never moves to before the comment.
            (syn(&["--"], &[]), "<!-- TODO", (2, 5)),
        ] {
            assert_eq!(hit(&s, line, false), Some(want), "{line}");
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
        // A pair whose opener is its closer: the "closer" of a false block is an opener.
        assert_eq!(hit(&PY, r#""""TODO a"#, true), Some((0, 3)));
        assert_eq!(hit(&PY, r#"    """TODO: summary.""""#, true), Some((4, 7)));
        assert_eq!(hit(&PY, "'''TODO a", true), Some((0, 3)));
        assert!(!all(&PY, r#""""TODO a"#, true)[0].in_block);
        // Behind the rescued one-line block, lexing goes on after its own closer.
        assert_eq!(
            hits(&PY, r#""""TODO a""" # FIXME b"#, true),
            [(0, 3), (13, 15)]
        );
        // With no tag behind it the closer is a closer, and code follows it as before.
        assert_eq!(hit(&PY, r#"end."""  # TODO x"#, true), Some((9, 11)));
        assert_eq!(hit(&PY, r#"""" x = 1  # TODO y"#, true), Some((11, 13)));
        assert_eq!(hit(&PY, r#"""""#, true), None);
        assert_eq!(hit(&PY, r#"x = 1  # TODO y """z"#, true), Some((7, 9)));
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
    fn a_list_item_and_a_comment_on_one_line_both_count() {
        let both = |line| -> Vec<_> {
            let hits = md_all(line, false);
            hits.iter().map(|h| (h.start, h.tag.0)).collect()
        };
        assert_eq!(both("- [ ] a <!-- TODO b -->"), [(0, 2), (8, 13)]);
        assert_eq!(both("- TODO a <!-- FIXME b -->"), [(0, 2), (9, 14)]);
        assert_eq!(both("- a <!-- TODO b -->"), [(4, 9)]);
        // One tag is one hit. In a block comment it is the comment's, so that the
        // closer is still stripped from its label.
        let hits = md_all(" * TODO a -->", true);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].in_block && hits[0].start == 1);
    }

    #[test]
    fn a_marker_that_is_probably_not_a_comment_does_not_end_the_line() {
        let mixed = syn(&["//"], &[("<!--", "-->"), ("/*", "*/")]);
        for (s, line, tag) in [
            // Glued to the text before it.
            (
                &*C,
                "const u = 'https://api.example.com'; // TODO t1",
                "TODO",
            ),
            (&*C, "const u = `https://${host}/x`; // TODO t1", "TODO"),
            (&*PHP, "$c = '#fff'; // TODO p1", "TODO"),
            (&*HASH, "s = '#fff' # TODO py1", "TODO"),
            (&*HASH, "n=${#arr[@]} # TODO s1", "TODO"),
            (&*HASH, "[ $# -lt 2 ] # TODO s3", "TODO"),
            (
                &mixed,
                "<p>See https://example.com</p> <!-- TODO h1 -->",
                "TODO",
            ),
            (
                &mixed,
                "<p>don't open https://a.b <!-- TODO it's --></p>",
                "TODO",
            ),
            // Between two single quotes or backticks.
            (&*HASH, "s = 'a # b' # TODO q1", "TODO"),
            (&*C, r"s = 'it\'s // b' // TODO q2", "TODO"),
            (&*C, r#"s = "it's" + ' // x'; // TODO q3"#, "TODO"),
            (&*C, "/* don't */ f(' // x'); // TODO q4", "TODO"),
            // A block opener with no closer on the line.
            (&*C, "const g = glob('src/*'); // TODO t2", "TODO"),
            (&*C, "app.get('/*', h); // TODO t3", "TODO"),
            // A quoted opener does not take the closer of a later comment.
            (&*C, "app.get('/*', h); /* TODO t4 */", "TODO"),
            (&*C, "app.get('/*', h); // TODO t5 */", "TODO"),
        ] {
            let at = line.find(tag).unwrap();
            for in_block in [false, true] {
                let found = hits(s, line, in_block);
                assert_eq!(found.len(), 1, "{line} {in_block}: {found:?}");
                assert_eq!(found[0].1, at, "{line} {in_block}");
            }
        }
        // A closed comment between two apostrophes is still a comment.
        assert_eq!(hits(&C, "don't /* a */ x // TODO b don't", false).len(), 1);
        // A real line comment ends the line, wherever its apostrophes are.
        assert!(hits(&C, "x = 1; // don't // TODO b", false).is_empty());
        assert!(hits(&C, "x = 'a'; // note // TODO b", false).is_empty());
        assert!(hits(&C, "x = 1; /// note // TODO b", false).is_empty());
        assert!(hits(&PHP, "// note # TODO b", false).is_empty());
    }

    #[test]
    fn a_leader_that_is_probably_not_a_comment_does_not_hide_a_block_opener() {
        for first in [
            "const u = 'http://a/b'; /*",
            "const u = `http://a/b`; /*",
            "s = 'a // b'; /*",
        ] {
            let text = format!("{first}\n TODO x\n*/\nTODO = 1\n");
            assert_eq!(starts(&C, &text, &[1, 3]), [true, false], "{first}");
        }
        assert_eq!(starts(&C, "x; // don't /*\n TODO\n*/\n", &[1]), [false]);
        // The pair that is open is named.
        assert_eq!(
            block_starts(b"<!--\nTODO\n-->\n", &PHP, &[0, 5, 10]),
            [None, Some(1), Some(1)]
        );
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
            "\u{a0}".as_bytes(),
            "\u{2003}".as_bytes(),
            b"\xe2",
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
