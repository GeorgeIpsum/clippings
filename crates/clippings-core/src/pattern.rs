//! Regex construction (spec section 5.4): `($TAGS)` expansion, flags,
//! engine selection and the fancy-regex fallback.

use crate::comments::SyntaxTable;
use crate::config::CoreConfig;
use crate::decorations::CaptureRegex;
use crate::CoreError;
use grep_matcher::{Match, Matcher, NoCaptures, NoError};
use grep_regex::{ErrorKind, RegexMatcher, RegexMatcherBuilder};
use std::sync::{Arc, OnceLock};

pub const TAGS_TOKEN: &str = "($TAGS)";

/// Whether `c` is a word character as the regex engines see it (Unicode `\w`).
fn is_word(c: char) -> bool {
    regex_syntax::try_is_word_character(c).unwrap_or(false)
}

/// Tags escaped and joined with `|`, longest first, ties in configured order.
/// A tag for which `whole_word` holds gets `\b` on each side where the tag
/// itself starts or ends with a word character.
pub fn tag_alternation(tags: &[String], whole_word: impl Fn(&str) -> bool) -> String {
    let mut sorted: Vec<&String> = tags.iter().collect();
    sorted.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
    sorted
        .iter()
        .map(|t| {
            let escaped = regex::escape(t);
            if !whole_word(t) {
                return escaped;
            }
            let lead = if t.chars().next().is_some_and(is_word) {
                r"\b"
            } else {
                ""
            };
            let trail = if t.chars().next_back().is_some_and(is_word) {
                r"\b"
            } else {
                ""
            };
            format!("{lead}{escaped}{trail}")
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// Replaces the literal token `($TAGS)` with `(<alternation>)`.
pub fn expand_tags(source: &str, tags: &[String], whole_word: impl Fn(&str) -> bool) -> String {
    source.replace(
        TAGS_TOKEN,
        &format!("({})", tag_alternation(tags, whole_word)),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Grep,
    Fancy,
}

/// Lossy UTF-8 conversion of bytes with a map between string and byte offsets.
pub(crate) struct Lossy {
    pub text: String,
    /// (string offset, byte offset) at the start of each valid run and each
    /// replacement character, then at the end.
    map: Vec<(usize, usize)>,
}

impl Lossy {
    pub fn new(bytes: &[u8]) -> Self {
        let mut text = String::with_capacity(bytes.len());
        let mut map = Vec::new();
        let mut byte = 0;
        for chunk in bytes.utf8_chunks() {
            map.push((text.len(), byte));
            text.push_str(chunk.valid());
            byte += chunk.valid().len();
            for _ in chunk.invalid() {
                map.push((text.len(), byte));
                text.push('\u{FFFD}');
                byte += 1;
            }
        }
        map.push((text.len(), byte));
        Self { text, map }
    }

    /// The byte offset of string offset `s`.
    pub fn to_byte(&self, s: usize) -> usize {
        let i = self.map.partition_point(|&(so, _)| so <= s) - 1;
        let (so, bo) = self.map[i];
        // Inside a valid chunk offsets advance together; a replacement
        // character (3 bytes) stands for one invalid byte.
        if self
            .map
            .get(i + 1)
            .is_some_and(|&(nso, nbo)| nso - so != nbo - bo)
        {
            bo
        } else {
            bo + (s - so)
        }
    }

    /// The string offset of byte offset `b`.
    pub fn to_str(&self, b: usize) -> usize {
        let i = self.map.partition_point(|&(_, bo)| bo <= b) - 1;
        let (so, bo) = self.map[i];
        so + (b - bo)
    }
}

/// Compiles `source` with fancy-regex over bytes: invalid UTF-8 is searched
/// in place, and `.` and classes match Unicode scalar values as in grep-regex.
pub(crate) fn fancy_bytes(source: &str) -> Result<fancy_regex::Regex, fancy_regex::Error> {
    fancy_regex::RegexBuilder::new(source)
        .bytes_mode(fancy_regex::BytesMode::UnicodeBytes)
        .build()
}

/// fancy-regex behind the `grep_matcher::Matcher` trait.
#[derive(Clone, Debug)]
pub struct FancyMatcher {
    re: fancy_regex::Regex,
    /// A multi-line pattern must not report a line terminator, or the
    /// searcher falls back to line mode and drops cross-line matches.
    multi_line: bool,
}

impl FancyMatcher {
    /// The first match starting in `range`. Look-behind and anchors still
    /// see the whole haystack.
    fn search(
        &self,
        haystack: &[u8],
        range: std::ops::Range<usize>,
    ) -> fancy_regex::Result<Option<(usize, usize)>> {
        let input = fancy_regex::RegexInput::new(haystack).range(range);
        Ok(self.re.find_input(input)?.map(|m| (m.start(), m.end())))
    }

    /// After a runtime error: searches line by line from `at`, each line
    /// with its own backtrack budget, skipping lines that fail again.
    fn find_by_line(&self, haystack: &[u8], at: usize) -> Option<(usize, usize)> {
        let mut start = at;
        while start <= haystack.len() {
            let end =
                memchr::memchr(b'\n', &haystack[start..]).map_or(haystack.len(), |i| start + i);
            match self.search(haystack, start..end) {
                Ok(Some(m)) => return Some(m),
                Ok(None) => {}
                Err(e) => tracing::debug!("fancy-regex runtime error, skipping a line: {e}"),
            }
            start = end + 1;
        }
        None
    }
}

impl Matcher for FancyMatcher {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, NoError> {
        let found = match self.search(haystack, at.min(haystack.len())..haystack.len()) {
            Ok(m) => m,
            Err(e) => {
                tracing::debug!("fancy-regex runtime error, searching by line: {e}");
                self.find_by_line(haystack, at)
            }
        };
        Ok(found.map(|(s, e)| Match::new(s, e)))
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<grep_matcher::LineTerminator> {
        (!self.multi_line).then(|| grep_matcher::LineTerminator::byte(b'\n'))
    }
}

#[derive(Clone, Debug)]
pub enum PatternMatcher {
    Grep(RegexMatcher),
    Fancy(FancyMatcher),
}

impl Matcher for PatternMatcher {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, NoError> {
        match self {
            PatternMatcher::Grep(m) => Ok(m.find_at(haystack, at).unwrap_or(None)),
            PatternMatcher::Fancy(m) => m.find_at(haystack, at),
        }
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<grep_matcher::LineTerminator> {
        match self {
            PatternMatcher::Grep(m) => m.line_terminator(),
            PatternMatcher::Fancy(m) => m.line_terminator(),
        }
    }

    fn find_candidate_line(
        &self,
        haystack: &[u8],
    ) -> Result<Option<grep_matcher::LineMatchKind>, NoError> {
        match self {
            PatternMatcher::Grep(m) => Ok(m.find_candidate_line(haystack).unwrap_or(None)),
            PatternMatcher::Fancy(m) => Ok(m
                .find_at(haystack, 0)?
                .map(|m| grep_matcher::LineMatchKind::Confirmed(m.start()))),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScanPattern {
    /// The expanded pattern source.
    pub source: String,
    pub matcher: PatternMatcher,
    pub engine: Engine,
    /// Whether searches run in multi-line mode.
    pub multi_line: bool,
    /// Configured tags, in configured order.
    pub tags: Vec<String>,
    /// Tag alternation for extraction, when the source used `($TAGS)` or `$TAGS`.
    pub tag_re: Option<regex::Regex>,
    pub sub_tag_re: Option<regex::Regex>,
    pub case_sensitive: bool,
    /// Inline flags for the source: `(?m)` plus `i` and `s` as configured.
    pub flags: String,
    /// Comment syntax per file: the built-in table and the custom patterns.
    pub syntax: Arc<SyntaxTable>,
    /// Warnings for the custom patterns the table had to skip.
    pub syntax_warnings: Vec<String>,
    /// Comment-aware detection: present exactly when it is active.
    pub comments: Option<CommentDetector>,
    /// The pattern with capture groups for `capture-groups:n,m` highlights,
    /// compiled on first use.
    captures: OnceLock<Option<CaptureRegex>>,
}

impl ScanPattern {
    /// The capture-group regex, compiled once per pattern.
    pub fn capture_regex(&self) -> Option<&CaptureRegex> {
        self.captures
            .get_or_init(|| CaptureRegex::new(self))
            .as_ref()
    }

    #[cfg(test)]
    pub(crate) fn capture_regex_cached(&self) -> Option<&CaptureRegex> {
        self.captures.get().and_then(Option::as_ref)
    }
}

/// What comment-aware detection searches with: a cheap search for lines that
/// hold a tag at all, and a check for a tag at one offset of such a line.
#[derive(Clone, Debug)]
pub struct CommentDetector {
    /// The bare tag alternation, no boundaries, with the case flag, in the
    /// main matcher's mode: line mode, unless a tag has a line break in it.
    pub candidates: RegexMatcher,
    /// The whole-word alternation anchored at the start of its haystack.
    at_start: regex::bytes::Regex,
    /// The same behind one character, or one byte that is not a character:
    /// the boundary in front of a tag needs to see what precedes it.
    after_one: regex::bytes::Regex,
}

impl CommentDetector {
    /// `multi_line` is the main matcher's mode: the searcher is built for it,
    /// and refuses a matcher of the other mode.
    fn new(
        cfg: &CoreConfig,
        tags: &[String],
        multi_line: bool,
    ) -> Result<CommentDetector, CoreError> {
        let invalid = |e: &dyn std::fmt::Display| CoreError::InvalidRegex(format!("tags: {e}"));
        let candidates = grep_builder(cfg, multi_line)
            .build(&tag_alternation(tags, |_| false))
            .map_err(|e| invalid(&e))?;
        let ci = if cfg.regex_case_sensitive { "" } else { "(?i)" };
        let whole = tag_alternation(tags, |t| cfg.whole_word_for(t));
        let at_start =
            regex::bytes::Regex::new(&format!(r"{ci}\A(?:{whole})")).map_err(|e| invalid(&e))?;
        let after_one = regex::bytes::Regex::new(&format!(r"{ci}\A(?:(?s:.)|(?s-u:.))(?:{whole})"))
            .map_err(|e| invalid(&e))?;
        Ok(CommentDetector {
            candidates,
            at_start,
            after_one,
        })
    }

    /// The end of the tag that starts exactly at `at`, honouring whole-word on both sides.
    pub fn tag_at(&self, line: &[u8], at: usize) -> Option<usize> {
        if at >= line.len() {
            return None;
        }
        let end = if at == 0 {
            self.at_start.find(line)?.end()
        } else {
            // Start one character back, so that `\b` in front of the tag sees
            // it, as the main regex does on the whole line. A slice that began
            // at the tag would always have a boundary there.
            let back = (1..=at.min(4))
                .find(|&n| {
                    std::str::from_utf8(&line[at - n..at]).is_ok_and(|c| c.chars().count() == 1)
                })
                .unwrap_or(1);
            let m = self.after_one.find(&line[at - back..])?;
            at - back + m.end()
        };
        // An empty tag list matches the empty string, which is no tag.
        (end > at).then_some(end)
    }
}

/// Whether `.` matches a line break: `regex.enableMultiLine`, which has no
/// effect while comment-aware detection is active.
fn dot_matches_new_line(cfg: &CoreConfig) -> bool {
    cfg.enable_multi_line && !cfg.comment_aware_active()
}

fn grep_builder(cfg: &CoreConfig, multi_line: bool) -> RegexMatcherBuilder {
    let mut b = RegexMatcherBuilder::new();
    b.multi_line(true)
        .case_insensitive(!cfg.regex_case_sensitive)
        .dot_matches_new_line(dot_matches_new_line(cfg))
        .crlf(true);
    if multi_line {
        b.line_terminator(None);
    }
    b
}

fn uses_unsupported_feature(source: &str) -> bool {
    use regex_syntax::ast::{parse::Parser, ErrorKind as Ast};
    matches!(
        Parser::new().parse(source).map_err(|e| e.kind().clone()),
        Err(Ast::UnsupportedLookAround) | Err(Ast::UnsupportedBackreference)
    )
}

pub fn flag_prefix(cfg: &CoreConfig) -> String {
    let mut f = String::from("(?m");
    if !cfg.regex_case_sensitive {
        f.push('i');
    }
    if dot_matches_new_line(cfg) {
        f.push('s');
    }
    f.push(')');
    f
}

pub fn build(cfg: &CoreConfig) -> Result<ScanPattern, CoreError> {
    let tags = cfg.effective_tags();
    let whole_word = |t: &str| cfg.whole_word_for(t);
    let source = expand_tags(&cfg.regex, &tags, whole_word);
    let mut multi_line = cfg.regex.contains(r"\n") || dot_matches_new_line(cfg);

    let (matcher, engine) = if uses_unsupported_feature(&source) {
        let re = fancy_bytes(&format!("{}{}", flag_prefix(cfg), source))
            .map_err(|e| CoreError::InvalidRegex(format!("regex: {e}")))?;
        (
            PatternMatcher::Fancy(FancyMatcher { re, multi_line }),
            Engine::Fancy,
        )
    } else {
        let built = match grep_builder(cfg, multi_line).build(&source) {
            Err(e) if !multi_line && matches!(e.kind(), ErrorKind::NotAllowed(_)) => {
                multi_line = true;
                grep_builder(cfg, true).build(&source)
            }
            other => other,
        };
        let m = built.map_err(|e| CoreError::InvalidRegex(format!("regex: {e}")))?;
        (PatternMatcher::Grep(m), Engine::Grep)
    };

    let ci = if cfg.regex_case_sensitive { "" } else { "(?i)" };
    let tag_re = cfg
        .regex
        .contains("$TAGS")
        .then(|| regex::Regex::new(&format!("{ci}(?:{})", tag_alternation(&tags, whole_word))))
        .transpose()
        .map_err(|e| CoreError::InvalidRegex(format!("tags: {e}")))?;
    let sub_tag_re = (!cfg.sub_tag_regex.is_empty())
        .then(|| regex::Regex::new(&format!("{ci}{}", cfg.sub_tag_regex)))
        .transpose()
        .map_err(|e| CoreError::InvalidRegex(format!("subTagRegex: {e}")))?;

    let (syntax, syntax_warnings) = SyntaxTable::new(cfg);
    let comments = cfg
        .comment_aware_active()
        .then(|| CommentDetector::new(cfg, &tags, multi_line))
        .transpose()?;

    Ok(ScanPattern {
        source,
        matcher,
        engine,
        multi_line,
        tags,
        tag_re,
        sub_tag_re,
        case_sensitive: cfg.regex_case_sensitive,
        flags: flag_prefix(cfg),
        syntax: Arc::new(syntax),
        syntax_warnings,
        comments,
        captures: OnceLock::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find_all(p: &ScanPattern, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        p.matcher
            .find_iter(text.as_bytes(), |m| {
                out.push(text[m.start()..m.end()].to_string());
                true
            })
            .unwrap();
        out
    }

    #[test]
    fn alternation_is_longest_first_and_escaped() {
        let tags: Vec<String> = ["TODO", "[ ]", "TODOS", "FIX"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(tag_alternation(&tags, |_| false), r"TODOS|TODO|\[ \]|FIX");
    }

    #[test]
    fn whole_word_boundaries_follow_the_tag_shape() {
        let tags = ["TODO".to_string(), "TODO:".to_string(), "[ ]".to_string()];
        assert_eq!(tag_alternation(&tags, |_| true), r"\bTODO:|\bTODO\b|\[ \]");
        assert_eq!(tag_alternation(&tags, |_| false), r"TODO:|TODO|\[ \]");
        assert_eq!(
            tag_alternation(&tags, |t| t == "TODO"),
            r"TODO:|\bTODO\b|\[ \]"
        );
    }

    #[test]
    fn whole_word_stops_matches_inside_longer_words() {
        let cfg = CoreConfig {
            regex: r"($TAGS)".into(),
            whole_word: true,
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(
            find_all(&p, "DEBUG BUGGY BUG TODOé TODO_x [ ]x"),
            vec!["BUG", "[ ]"]
        );
        let off = build(&CoreConfig {
            regex: r"($TAGS)".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(find_all(&off, "DEBUG BUGGY").len(), 2);
    }

    #[test]
    fn per_tag_override_beats_the_global_switch() {
        let mut cfg = CoreConfig {
            whole_word: true,
            ..Default::default()
        };
        cfg.whole_word_by_tag.insert("TODO".into(), false);
        let t =
            crate::scanner::scan_text(&build(&cfg).unwrap(), b"// TODOS\n// BUGGY\n", "a.ts", None);
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].tag.as_str(), t[0].after.as_str()), ("TODO", "S"));
    }

    #[test]
    fn whole_word_works_on_every_engine() {
        let grep = CoreConfig {
            regex: r"($TAGS)".into(),
            whole_word: true,
            ..Default::default()
        };
        let fancy = CoreConfig {
            regex: r"(?<!x)($TAGS)".into(),
            ..grep.clone()
        };
        for cfg in [grep, fancy] {
            let p = build(&cfg).unwrap();
            assert_eq!(find_all(&p, "DEBUG BUG"), vec!["BUG"], "{:?}", p.engine);
            // The extraction regex and the capture-group regex use the same alternation.
            assert_eq!(
                p.tag_re
                    .as_ref()
                    .unwrap()
                    .find("BUGGY BUG")
                    .unwrap()
                    .start(),
                6
            );
            assert!(p.capture_regex().unwrap().groups_at(b"BUGGY", 0).is_none());
        }
        assert_eq!(
            build(&CoreConfig {
                regex: r"(?<!x)($TAGS)".into(),
                ..Default::default()
            })
            .unwrap()
            .engine,
            Engine::Fancy
        );
    }

    #[test]
    fn default_pattern_matches_comment_tags() {
        let p = build(&CoreConfig::default()).unwrap();
        assert_eq!(p.engine, Engine::Grep);
        assert!(!p.multi_line);
        assert_eq!(
            find_all(&p, "x(); // TODO fix\n# FIXME y\n- [ ] task\nno TODO here"),
            vec!["// TODO", "# FIXME", "- [ ]"]
        );
    }

    #[test]
    fn line_mode_never_crosses_newline() {
        let p = build(&CoreConfig::default()).unwrap();
        assert!(find_all(&p, "//\nTODO").iter().all(|m| !m.contains('\n')));
    }

    #[test]
    fn case_insensitive_flag() {
        let cfg = CoreConfig {
            regex_case_sensitive: false,
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(find_all(&p, "// todo lower"), vec!["// todo"]);
    }

    #[test]
    fn literal_newline_in_source_switches_to_multi_line() {
        let cfg = CoreConfig {
            regex: r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert!(p.multi_line);
        assert_eq!(
            find_all(&p, "// TODO a\n//   b\nx"),
            vec!["// TODO a\n//   b"]
        );
    }

    #[test]
    fn escaped_newline_byte_switches_to_multi_line() {
        let cfg = CoreConfig {
            regex: r"($TAGS)\x0a".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert!(p.multi_line);
    }

    #[test]
    fn lookaround_falls_back_to_fancy() {
        let cfg = CoreConfig {
            regex: r"(?<=// )($TAGS)".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(p.engine, Engine::Fancy);
        assert_eq!(find_all(&p, "x // TODO y"), vec!["TODO"]);
    }

    #[test]
    fn fancy_maps_offsets_across_invalid_utf8() {
        let cfg = CoreConfig {
            regex: r"(?<=// )($TAGS)".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        let hay = b"\xff\xfe // TODO";
        let m = p.matcher.find(hay).unwrap().unwrap();
        assert_eq!(&hay[m.start()..m.end()], b"TODO");
    }

    #[test]
    fn fancy_latin1_bytes_match_at_byte_offsets() {
        let cfg = CoreConfig {
            regex: r"(?<=// )($TAGS)".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        // Latin-1 `café` then `été`: each `\xe9` is one invalid UTF-8 byte.
        let hay = b"caf\xe9 // TODO \xe9t\xe9\nx // FIXME\n";
        let mut found = Vec::new();
        p.matcher
            .find_iter(hay, |m| {
                found.push((m.start(), m.end()));
                true
            })
            .unwrap();
        assert_eq!(found, vec![(8, 12), (22, 27)]);
        let t = crate::scanner::scan_text(&p, hay, "a.ts", None);
        assert_eq!(
            t.iter()
                .map(|t| (t.tag.as_str(), t.start.line, t.start.character))
                .collect::<Vec<_>>(),
            vec![("TODO", 0, 8), ("FIXME", 1, 5)]
        );
    }

    #[test]
    fn a_pathological_line_does_not_hide_the_files_other_todos() {
        // Nested repetition around a look-ahead backtracks exponentially on a
        // run of `x` with no `y`, past fancy-regex's backtrack limit.
        let cfg = CoreConfig {
            regex: r"(?<=// )($TAGS)(?: (?:(?=x)x+)+y)?".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(p.engine, Engine::Fancy);
        let bad = format!("// TODO {}\n", "x".repeat(40));
        let text = format!("// TODO before\n{bad}// FIXME after\n// BUG last\n");
        let t = crate::scanner::scan_text(&p, text.as_bytes(), "a.ts", None);
        let found: Vec<(&str, u32)> = t.iter().map(|t| (t.tag.as_str(), t.start.line)).collect();
        assert!(found.contains(&("TODO", 0)), "{found:?}");
        assert!(found.contains(&("FIXME", 2)), "{found:?}");
        assert!(found.contains(&("BUG", 3)), "{found:?}");
    }

    #[test]
    fn invalid_pattern_errors() {
        let cfg = CoreConfig {
            regex: "(unclosed".into(),
            ..Default::default()
        };
        assert!(matches!(build(&cfg), Err(CoreError::InvalidRegex(_))));
    }

    #[test]
    fn invalid_regex_errors_name_the_setting() {
        let sub = CoreConfig {
            sub_tag_regex: "(unclosed".into(),
            ..Default::default()
        };
        let msg = build(&sub).unwrap_err().to_string();
        assert!(msg.starts_with("invalid regex: subTagRegex: "), "{msg}");
        let main = CoreConfig {
            regex: "(unclosed".into(),
            ..Default::default()
        };
        let msg = build(&main).unwrap_err().to_string();
        assert!(msg.starts_with("invalid regex: regex: "), "{msg}");
        let fancy = CoreConfig {
            regex: "(?<=x)(unclosed".into(),
            ..Default::default()
        };
        let msg = build(&fancy).unwrap_err().to_string();
        assert!(msg.starts_with("invalid regex: regex: "), "{msg}");
    }

    #[test]
    fn zero_width_fancy_pattern_terminates() {
        let cfg = CoreConfig {
            regex: "(?!zz)($TAGS)?".into(),
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(p.engine, Engine::Fancy);
        for text in [
            "é😀 // TODO x\n".as_bytes(),
            b"\xe9\xff // TODO x\n".as_slice(),
        ] {
            let t = crate::scanner::scan_text(&p, text, "a.ts", None);
            assert_eq!(
                t.iter().map(|t| t.tag.as_str()).collect::<Vec<_>>(),
                vec!["TODO"],
                "{text:?}"
            );
        }
    }

    #[test]
    fn tag_and_sub_tag_regexes() {
        let cfg = CoreConfig {
            sub_tag_regex: r"^\s*\((.*?)\)".into(),
            regex_case_sensitive: false,
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert!(p.tag_re.as_ref().unwrap().is_match("todo"));
        assert!(p.sub_tag_re.as_ref().unwrap().is_match(" (ME) x"));
    }

    #[test]
    fn the_detector_exists_only_while_comment_aware_is_active() {
        assert!(build(&CoreConfig::default()).unwrap().comments.is_none());
        assert!(build(&CoreConfig {
            comment_aware: true,
            ..Default::default()
        })
        .unwrap()
        .comments
        .is_some());
        let custom = CoreConfig {
            comment_aware: true,
            regex: r"($TAGS)".into(),
            ..Default::default()
        };
        assert!(build(&custom).unwrap().comments.is_none());
        let multi = CoreConfig {
            comment_aware: true,
            enable_multi_line: true,
            ..Default::default()
        };
        let p = build(&multi).unwrap();
        assert!(!p.multi_line, "enableMultiLine has no effect while active");
        assert_eq!(p.flags, "(?m)");
        assert!(find_all(&p, "// TODO a\nb")
            .iter()
            .all(|m| !m.contains('\n')));
    }

    #[test]
    fn tag_at_checks_the_leading_boundary() {
        let mut cfg = CoreConfig {
            comment_aware: true,
            ..Default::default()
        };
        let d = build(&cfg).unwrap().comments.unwrap();
        assert_eq!(d.tag_at(b"// TODO x", 3), Some(7));
        assert_eq!(d.tag_at(b"TODO x", 0), Some(4));
        assert_eq!(d.tag_at(b"// TODOS", 3), None);
        assert_eq!(d.tag_at(b"REMTODO x", 3), None);
        assert_eq!(d.tag_at(b"//TODO", 2), Some(6));
        assert_eq!(
            d.tag_at(b"x[ ]y", 1),
            Some(4),
            "a tag with no word characters has no boundary"
        );
        assert_eq!(d.tag_at(b"// x TODO", 3), None, "anchored at the offset");
        assert_eq!(d.tag_at(b"// TODO", 7), None);
        assert_eq!(d.tag_at(b"// TODO", 9), None, "an offset past the line");
        // The character before the tag may be longer than a byte, or no character at all.
        assert_eq!(d.tag_at("éTODO x".as_bytes(), 2), None);
        assert_eq!(d.tag_at("→TODO x".as_bytes(), 3), Some(7));
        assert_eq!(
            d.tag_at(b"\xe9TODO x", 1),
            Some(5),
            "an invalid byte is not a word character"
        );
        cfg.whole_word_by_tag.insert("TODO".into(), false);
        let d = build(&cfg).unwrap().comments.unwrap();
        assert_eq!(d.tag_at(b"// TODOS", 3), Some(7));
        assert_eq!(d.tag_at(b"REMTODO x", 3), Some(7));
    }

    #[test]
    fn tag_at_falls_through_to_a_shorter_tag_like_the_main_regex() {
        // `\bTODO\b` fails after a word character; `TO`, not whole-word, still matches there.
        let mut cfg = CoreConfig {
            comment_aware: true,
            tags: vec!["TODO".into(), "TO".into()],
            regex_case_sensitive: false,
            ..Default::default()
        };
        cfg.whole_word_by_tag.insert("TO".into(), false);
        let d = build(&cfg).unwrap().comments.unwrap();
        assert_eq!(d.tag_at(b"xtodo", 1), Some(3));
        assert_eq!(d.tag_at(b" todo", 1), Some(5));
    }
}
