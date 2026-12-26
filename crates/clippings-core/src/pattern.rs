//! Regex construction (spec section 5.4): `($TAGS)` expansion, flags,
//! engine selection and the fancy-regex fallback.

use crate::comments::SyntaxTable;
use crate::config::CoreConfig;
use crate::decorations::CaptureRegex;
use crate::CoreError;
use grep_matcher::{Match, Matcher, NoCaptures, NoError};
use grep_regex::{ErrorKind, RegexMatcher, RegexMatcherBuilder};
use regex_automata::{meta, util::syntax, Anchored, Input};
use regex_syntax::hir::{self, Hir, HirKind};
use std::ops::Range;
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
        range: Range<usize>,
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

/// Takes `\r` and `\n` out of the classes of a pattern, as grep-regex does in
/// line mode, so that no match runs over the end of a line. Literals stay:
/// grep-regex refuses a line-mode pattern that has a line break in one.
fn without_line_terminators(hir: Hir) -> Hir {
    match hir.into_kind() {
        HirKind::Class(hir::Class::Unicode(mut class)) => {
            class.difference(&hir::ClassUnicode::new(
                ['\r', '\n'].map(|c| hir::ClassUnicodeRange::new(c, c)),
            ));
            Hir::class(hir::Class::Unicode(class))
        }
        HirKind::Class(hir::Class::Bytes(mut class)) => {
            class.difference(&hir::ClassBytes::new(
                [b'\r', b'\n'].map(|b| hir::ClassBytesRange::new(b, b)),
            ));
            Hir::class(hir::Class::Bytes(class))
        }
        HirKind::Repetition(mut r) => {
            r.sub = Box::new(without_line_terminators(*r.sub));
            Hir::repetition(r)
        }
        HirKind::Capture(mut c) => {
            c.sub = Box::new(without_line_terminators(*c.sub));
            Hir::capture(c)
        }
        HirKind::Concat(subs) => {
            Hir::concat(subs.into_iter().map(without_line_terminators).collect())
        }
        HirKind::Alternation(subs) => {
            Hir::alternation(subs.into_iter().map(without_line_terminators).collect())
        }
        HirKind::Empty => Hir::empty(),
        HirKind::Literal(l) => Hir::literal(l.0),
        HirKind::Look(l) => Hir::look(l),
    }
}

/// A pattern tried at one offset of a text, seeing the text on both sides of
/// it. This is the one check of a whole-word tag's boundaries: Unicode `\b`
/// makes a search leave the fast engine at every non-ASCII byte, so it is
/// kept out of everything that runs over whole lines.
#[derive(Clone, Debug)]
struct PatternAt(meta::Regex);

impl PatternAt {
    /// Compiles `source` as [`grep_builder`] does. In line mode a match
    /// stays on its line, and so does the search for its end.
    fn new(cfg: &CoreConfig, source: &str, multi_line: bool) -> Result<PatternAt, CoreError> {
        let invalid = |e: String| CoreError::InvalidRegex(format!("tags: {e}"));
        let syntax = syntax::Config::new()
            .utf8(false)
            .multi_line(true)
            .case_insensitive(!cfg.regex_case_sensitive)
            .dot_matches_new_line(dot_matches_new_line(cfg))
            .crlf(true);
        let mut hir = syntax::parse_with(source, &syntax).map_err(|e| invalid(e.to_string()))?;
        if !multi_line {
            hir = without_line_terminators(hir);
        }
        meta::Regex::builder()
            .configure(
                meta::Regex::config()
                    .utf8_empty(false)
                    // As in grep-regex, so that what compiles there does here.
                    .nfa_size_limit(Some(100 * (1 << 20))),
            )
            .build_from_hir(&hir)
            .map(PatternAt)
            .map_err(|e| invalid(e.to_string()))
    }

    /// The end of the match that starts at `range.start` and ends within `range`.
    fn end(&self, text: &[u8], range: Range<usize>) -> Option<usize> {
        let input = Input::new(text).range(range).anchored(Anchored::Yes);
        self.0.search_half(&input).map(|m| m.offset())
    }
}

/// How many candidates in a row [`WholeWordMatcher`] rejects one by one
/// before it searches with the boundaries in the regex. Each check of a
/// pattern such as `.*($TAGS)` may read the whole line, so there has to be
/// a limit.
const MAX_REJECTED: usize = 16;

/// A pattern with whole-word tags. It searches without the word boundaries
/// and checks each match it finds against the pattern that has them.
///
/// Its matches are exactly those of the pattern with boundaries. Leaving out
/// an assertion only adds matches, so every start of a real match is a
/// candidate's start, and the check at that start finds the real end.
#[derive(Clone, Debug)]
pub struct WholeWordMatcher {
    /// The pattern without the boundaries.
    candidates: RegexMatcher,
    /// The pattern with them, tried at a candidate's start.
    at: PatternAt,
    /// The same as a search, for a line full of rejected candidates.
    exact: RegexMatcher,
}

impl Matcher for WholeWordMatcher {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, NoError> {
        let mut from = at;
        for _ in 0..MAX_REJECTED {
            let Some(candidate) = self.candidates.find_at(haystack, from)? else {
                return Ok(None);
            };
            let start = candidate.start();
            if let Some(end) = self.at.end(haystack, start..haystack.len()) {
                return Ok(Some(Match::new(start, end)));
            }
            // Only this start is ruled out: a match may begin inside the candidate.
            from = start + 1;
            if from > haystack.len() {
                return Ok(None);
            }
        }
        self.exact.find_at(haystack, from)
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<grep_matcher::LineTerminator> {
        self.exact.line_terminator()
    }

    fn find_candidate_line(
        &self,
        haystack: &[u8],
    ) -> Result<Option<grep_matcher::LineMatchKind>, NoError> {
        use grep_matcher::LineMatchKind::{Candidate, Confirmed};
        // Without the boundaries nothing is confirmed; the searcher then
        // looks at the line with `find_at`.
        Ok(self
            .candidates
            .find_candidate_line(haystack)?
            .map(|(Candidate(i) | Confirmed(i))| Candidate(i)))
    }
}

#[derive(Clone, Debug)]
pub enum PatternMatcher {
    Grep(RegexMatcher),
    /// Boxed: it holds three regexes.
    WholeWord(Box<WholeWordMatcher>),
    Fancy(FancyMatcher),
}

impl Matcher for PatternMatcher {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, NoError> {
        match self {
            PatternMatcher::Grep(m) => Ok(m.find_at(haystack, at).unwrap_or(None)),
            PatternMatcher::WholeWord(m) => m.find_at(haystack, at),
            PatternMatcher::Fancy(m) => m.find_at(haystack, at),
        }
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<grep_matcher::LineTerminator> {
        match self {
            PatternMatcher::Grep(m) => m.line_terminator(),
            PatternMatcher::WholeWord(m) => m.line_terminator(),
            PatternMatcher::Fancy(m) => m.line_terminator(),
        }
    }

    fn find_candidate_line(
        &self,
        haystack: &[u8],
    ) -> Result<Option<grep_matcher::LineMatchKind>, NoError> {
        match self {
            PatternMatcher::Grep(m) => Ok(m.find_candidate_line(haystack).unwrap_or(None)),
            PatternMatcher::WholeWord(m) => m.find_candidate_line(haystack),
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
    /// The whole-word alternation.
    at: PatternAt,
}

impl CommentDetector {
    /// `multi_line` is the main matcher's mode: the searcher is built for it,
    /// and refuses a matcher of the other mode.
    fn new(
        cfg: &CoreConfig,
        tags: &[String],
        multi_line: bool,
    ) -> Result<CommentDetector, CoreError> {
        let candidates = grep_builder(cfg, multi_line)
            .build(&tag_alternation(tags, |_| false))
            .map_err(|e| CoreError::InvalidRegex(format!("tags: {e}")))?;
        let whole = tag_alternation(tags, |t| cfg.whole_word_for(t));
        let at = PatternAt::new(cfg, &whole, multi_line)?;
        Ok(CommentDetector { candidates, at })
    }

    /// The end of the tag that starts exactly at `at`, honouring whole-word on both sides.
    pub fn tag_at(&self, line: &[u8], at: usize) -> Option<usize> {
        if at >= line.len() {
            return None;
        }
        // An empty tag list matches the empty string, which is no tag.
        self.at.end(line, at..line.len()).filter(|&end| end > at)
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

/// The matcher that checks word boundaries per match, or `None` when `exact`,
/// the matcher for `source`, has none from a whole-word tag. fancy-regex
/// patterns do not get one: under a negative look-around, leaving out the
/// boundaries could lose matches.
fn whole_word_matcher(
    cfg: &CoreConfig,
    tags: &[String],
    source: &str,
    exact: &RegexMatcher,
    multi_line: bool,
) -> Option<WholeWordMatcher> {
    let bare = expand_tags(&cfg.regex, tags, |_| false);
    if bare == source {
        return None;
    }
    // Neither fails for a source that `exact` compiled from; if one did,
    // `exact` alone would give the same matches.
    Some(WholeWordMatcher {
        candidates: grep_builder(cfg, multi_line).build(&bare).ok()?,
        at: PatternAt::new(cfg, source, multi_line).ok()?,
        exact: exact.clone(),
    })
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
        let exact = built.map_err(|e| CoreError::InvalidRegex(format!("regex: {e}")))?;
        let matcher = match whole_word_matcher(cfg, &tags, &source, &exact, multi_line) {
            Some(m) => PatternMatcher::WholeWord(Box::new(m)),
            None => PatternMatcher::Grep(exact),
        };
        (matcher, Engine::Grep)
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
    fn whole_word_boundaries_are_unicode() {
        // A letter outside ASCII is a word character: the tag next to it is
        // part of a longer word, on either side.
        for regex in [r"($TAGS)", crate::config::DEFAULT_REGEX] {
            let cfg = CoreConfig {
                regex: regex.into(),
                whole_word: true,
                ..Default::default()
            };
            let p = build(&cfg).unwrap();
            for text in ["// TODOé x", "// TODOß", "// BUGи", "// HACK٣"] {
                assert!(find_all(&p, text).is_empty(), "{regex}: {text}");
            }
            // Punctuation outside ASCII is not.
            assert_eq!(find_all(&p, "// TODO→ x").len(), 1, "{regex}");
            assert_eq!(find_all(&p, "// TODO… x").len(), 1, "{regex}");
        }
        let bare = CoreConfig {
            regex: r"($TAGS)".into(),
            whole_word: true,
            ..Default::default()
        };
        let p = build(&bare).unwrap();
        assert!(find_all(&p, "éTODO иBUG").is_empty());
        assert_eq!(find_all(&p, "→TODO"), vec!["TODO"]);
    }

    #[test]
    fn a_rejected_candidate_does_not_hide_a_later_match() {
        let mut cfg = CoreConfig {
            whole_word: true,
            ..Default::default()
        };
        let p = build(&cfg).unwrap();
        assert_eq!(find_all(&p, "// TODOS // TODO x"), vec!["// TODO"]);
        assert_eq!(find_all(&p, "// TODOé # BUGGY // BUG x"), vec!["// BUG"]);
        assert_eq!(find_all(&p, "////TODOS//TODO"), vec!["//TODO"]);
        // More rejected candidates on one line than are checked one by one.
        let many = format!("{}// TODO x", "// TODOé ".repeat(200));
        assert_eq!(find_all(&p, &many), vec!["// TODO"]);

        // Overlapping tags: the longer one fails its boundary, the shorter
        // one does not match there either, and the real one follows.
        cfg.tags = vec!["TODO".into(), "TODOS".into(), "DO".into()];
        cfg.regex = r"($TAGS)".into();
        let p = build(&cfg).unwrap();
        assert_eq!(
            find_all(&p, "TODOSé TODOS TODOé DO TODO"),
            vec!["TODOS", "DO", "TODO"]
        );
        // One start, two candidate ends: the tag that fits is the match.
        cfg.whole_word_by_tag.insert("DO".into(), false);
        let p = build(&cfg).unwrap();
        assert_eq!(find_all(&p, "TODOSé TODO"), vec!["DO", "TODO"]);
    }

    #[test]
    fn per_tag_overrides_hold_on_every_line_of_a_scan() {
        let mut cfg = CoreConfig {
            whole_word: true,
            ..Default::default()
        };
        cfg.whole_word_by_tag.insert("TODO".into(), false);
        let on_with_exception = build(&cfg).unwrap();
        cfg.whole_word = false;
        cfg.whole_word_by_tag = [("BUG".to_string(), true)].into();
        let off_with_exception = build(&cfg).unwrap();
        let text = "// TODOé // BUGé // HACKé // BUG";
        assert_eq!(
            find_all(&on_with_exception, text),
            vec!["// TODO", "// BUG"]
        );
        assert_eq!(
            find_all(&off_with_exception, text),
            vec!["// TODO", "// HACK", "// BUG"]
        );
    }

    fn ranges(m: &PatternMatcher, text: &[u8]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        m.find_iter(text, |m| {
            out.push((m.start(), m.end()));
            true
        })
        .unwrap();
        out
    }

    #[test]
    fn whole_word_matches_are_those_of_the_pattern_with_boundaries() {
        let sources = [
            crate::config::DEFAULT_REGEX,
            r"($TAGS)",
            r"($TAGS)?",
            r"\s*($TAGS)\s*",
            r".*($TAGS)",
            r".*?($TAGS).*",
            r"^\W*($TAGS)$",
            r"($TAGS)[^x]*",
            r"//\s*($TAGS)[\s\S]*",
            r"($TAGS)(?-u:[^x])*?$",
            r"\A($TAGS)",
            r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*",
        ];
        let texts: Vec<Vec<u8>> = vec![
            b"".to_vec(),
            "// TODO a\n// TODOS b\r\n# BUGGY BUG\r\n\nHACK".into(),
            "DEBUG BUGGY BUG TODOé éTODO TODO_x [ ]x TODO".into(),
            "TODO\rTODOS \r BUG \r\n TODO\r".into(),
            "// TODO a\n//   b\n// TODOS\n//   c\n//TODO".into(),
            b"\xe9TODO \xe9 // TODO\xe9 // BUG\xc3 \xffBUG\n\xffTODOS".to_vec(),
            "DEBUG é ".repeat(100).into(),
            format!("{}BUG", "BUGGY é ".repeat(100)).into(),
        ];
        for source in sources {
            for multi in [false, true] {
                let cfg = CoreConfig {
                    regex: source.into(),
                    whole_word: true,
                    enable_multi_line: multi,
                    tags: vec!["BUG".into(), "TODO".into(), "TODOS".into(), "[ ]".into()],
                    ..Default::default()
                };
                let p = build(&cfg).unwrap();
                assert!(matches!(p.matcher, PatternMatcher::WholeWord(_)));
                let exact = grep_builder(&cfg, p.multi_line).build(&p.source).unwrap();
                for text in &texts {
                    let got = ranges(&p.matcher, text);
                    let want = ranges(&PatternMatcher::Grep(exact.clone()), text);
                    assert_eq!(
                        got,
                        want,
                        "{source:?} (multi {multi}) on {:?}",
                        String::from_utf8_lossy(text)
                    );
                }
            }
        }
    }

    #[test]
    fn a_whole_word_check_stays_on_its_line() {
        // The check at a candidate's start must not read on past the line
        // for a tail that could: `find_iter` on a whole text would then
        // read the rest of the text for every match.
        let text = b"// TODO a\r\n// TODO b\n// x";
        for tail in [r"[^x]*", r"[\s\S]*", r"(?-u:[^x])*", r"(\s|\w|/)*"] {
            let mut cfg = CoreConfig {
                regex: format!(r"//\s*($TAGS){tail}"),
                whole_word: true,
                ..Default::default()
            };
            let p = build(&cfg).unwrap();
            let PatternMatcher::WholeWord(m) = &p.matcher else {
                panic!("{tail}: no whole-word matcher");
            };
            assert_eq!(m.at.end(text, 0..text.len()), Some(9), "{tail}");
            assert_eq!(m.at.end(text, 11..text.len()), Some(20), "{tail}");
            // A multi-line pattern does cross lines.
            cfg.enable_multi_line = true;
            let p = build(&cfg).unwrap();
            let PatternMatcher::WholeWord(m) = &p.matcher else {
                panic!("{tail}: no whole-word matcher");
            };
            assert!(m.at.end(text, 0..text.len()) > Some(20), "{tail}");
        }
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
