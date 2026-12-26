//! Go to next and previous todo in an open buffer (spec section 5.15).

use crate::model::Todo;
use crate::pattern::ScanPattern;
use crate::position::{LineIndex, Position, Range};
use grep_matcher::Matcher;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Next,
    Previous,
}

/// One target range per cursor, or `None` when any cursor has no match.
///
/// The targets are `todos`, in text order, when given, else the matches of the
/// main regex. Under comment-aware detection the caller gives the todos of its
/// own scan of the document, so that navigation agrees with the tree and the
/// decorations and never chooses a comment syntax itself.
pub fn navigate(
    text: &[u8],
    pattern: &ScanPattern,
    todos: Option<&[Todo]>,
    cursors: &[Position],
    direction: Direction,
) -> Option<Vec<Range>> {
    let li = LineIndex::new(text);
    let mut matches: Vec<(usize, usize)> = Vec::new();
    if let Some(todos) = todos {
        matches.extend(todos.iter().map(|t| (li.offset(t.start), li.offset(t.end))));
    } else {
        let _ = pattern.matcher.find_iter(text, |m| {
            if m.start() != m.end() {
                matches.push((m.start(), m.end()));
            }
            true
        });
    }
    cursors
        .iter()
        .map(|c| {
            let at = li.offset(*c);
            let hit = match direction {
                Direction::Next => matches.iter().find(|m| m.0 > at),
                // todo-tree searches the text before the cursor, so the
                // whole match must end at or before it.
                Direction::Previous => matches.iter().rev().find(|m| m.1 <= at),
            };
            hit.map(|&(s, e)| Range {
                start: li.position(s),
                end: li.position(e),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CoreConfig;
    use crate::pattern::build;
    use crate::scanner::scan_text;

    const TEXT: &[u8] = b"a // TODO one\nb\n// FIXME two\n";

    fn p(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[test]
    fn next_skips_a_match_at_the_cursor() {
        let pat = build(&CoreConfig::default()).unwrap();
        let r = navigate(TEXT, &pat, None, &[p(0, 2)], Direction::Next).unwrap();
        assert_eq!(r[0].start, p(2, 0));
        let r = navigate(TEXT, &pat, None, &[p(0, 0)], Direction::Next).unwrap();
        assert_eq!(r[0].start, p(0, 2));
    }

    #[test]
    fn previous_and_no_wrap() {
        let pat = build(&CoreConfig::default()).unwrap();
        let r = navigate(TEXT, &pat, None, &[p(2, 0)], Direction::Previous).unwrap();
        assert_eq!(
            r[0],
            Range {
                start: p(0, 2),
                end: p(0, 9)
            }
        );
        assert!(navigate(TEXT, &pat, None, &[p(2, 5)], Direction::Next).is_none());
        assert!(
            navigate(TEXT, &pat, None, &[p(0, 0), p(2, 5)], Direction::Next).is_none(),
            "all or nothing"
        );
    }

    #[test]
    fn previous_skips_the_match_around_the_cursor() {
        let pat = build(&CoreConfig::default()).unwrap();
        assert!(navigate(TEXT, &pat, None, &[p(0, 6)], Direction::Previous).is_none());
        let r = navigate(TEXT, &pat, None, &[p(2, 4)], Direction::Previous).unwrap();
        assert_eq!(r[0].start, p(0, 2));
        let r = navigate(TEXT, &pat, None, &[p(0, 9)], Direction::Previous).unwrap();
        assert_eq!(r[0].start, p(0, 2), "a match ending at the cursor counts");
    }

    #[test]
    fn no_matches_means_no_move() {
        let pat = build(&CoreConfig::default()).unwrap();
        for d in [Direction::Next, Direction::Previous] {
            assert!(navigate(b"a\nb\n", &pat, None, &[p(1, 0)], d).is_none());
        }
    }

    fn aware() -> ScanPattern {
        build(&CoreConfig {
            comment_aware: true,
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn comment_aware_navigation_lands_on_the_todos_of_the_scan() {
        let text = b"TODO = 1;\n/**\n * TODO javadoc\n */\n";
        let pat = aware();
        let todos = scan_text(&pat, text, "A.java", None);
        assert_eq!(todos.len(), 1);
        let target = Range {
            start: todos[0].start,
            end: todos[0].end,
        };
        assert_eq!(target.start.line, 2);
        let go = |from, d| navigate(text, &pat, Some(&todos), &[from], d);
        for from in [p(0, 0), p(0, 5)] {
            assert_eq!(go(from, Direction::Next).unwrap()[0], target);
        }
        assert_eq!(
            go(p(3, 0), Direction::Previous).unwrap()[0],
            target,
            "never the assignment on line 0"
        );
        assert!(go(p(2, 0), Direction::Previous).is_none());
        assert!(go(p(2, 1), Direction::Next).is_none());
    }

    #[test]
    fn comment_aware_navigation_resolves_the_syntax_as_the_scan_does() {
        let pat = aware();
        // An unknown language falls back to the regex, in the scan and here.
        let text = b"# TODO one\n// TODO two\n";
        let todos = scan_text(&pat, text, "x.unknown", None);
        let r = navigate(text, &pat, Some(&todos), &[p(1, 5)], Direction::Previous);
        assert_eq!(r.unwrap()[0].start, p(0, 0));
        // A language id picks the syntax of a document without a usable path.
        let text = b"x = 1 # TODO py\n// TODO not python\n";
        let todos = scan_text(&pat, text, "untitled:Untitled-1", Some("python"));
        let go = |from| navigate(text, &pat, Some(&todos), &[from], Direction::Next);
        assert_eq!(go(p(0, 0)).unwrap()[0].start, p(0, 6));
        assert!(go(p(0, 7)).is_none());
    }
}
