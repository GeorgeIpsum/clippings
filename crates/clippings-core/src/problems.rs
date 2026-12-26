//! Todos as LSP diagnostics for the Problems panel (problems panel spec
//! sections 2.2 to 2.5). Pure: the server decides what to publish and when.

use crate::model::Todo;
use crate::position::Range;
use crate::protocol::Diagnostic;
use crate::settings::{Attributes, Settings};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// The `source` of every diagnostic.
pub const SOURCE: &str = "Clippings";
/// Most diagnostics published for unopened files.
pub const WORKSPACE_CAP: usize = 5000;

/// Severities with their LSP numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Information = 3,
    Hint = 4,
}

/// Parses a `problemSeverity`. The outer `None` means it is not one of the
/// five values, the inner one is the value `none`.
fn parse(v: &str) -> Option<Option<Severity>> {
    Some(match v {
        "error" => Some(Severity::Error),
        "warning" => Some(Severity::Warning),
        "information" => Some(Severity::Information),
        "hint" => Some(Severity::Hint),
        "none" => None,
        _ => return None,
    })
}

/// The severity of a tag's todos: its `customHighlight` entry (by group name
/// when grouped), then `defaultHighlight`, then information. A level with an
/// invalid value is skipped. `None` means the todos get no diagnostic.
pub fn severity(settings: &Settings, tag: &str) -> Option<Severity> {
    let level = |a: &Attributes| a.problem_severity.as_deref().and_then(parse);
    settings
        .custom(settings.key_of(tag))
        .and_then(level)
        .or_else(|| level(&settings.highlights.default_highlight))
        .unwrap_or(Some(Severity::Information))
}

/// The text after the tag, or the best substitute, then the continuation lines.
fn message(todo: &Todo, configured_tag: bool) -> String {
    // Without `$TAGS` the tag is the whole match, which says more than the
    // comment marker before it.
    let (second, third) = if configured_tag {
        (&todo.before, &todo.tag)
    } else {
        (&todo.tag, &todo.before)
    };
    let mut out = [&todo.after, second, third]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or("TODO", |s| s.as_str())
        .to_string();
    for l in todo.extra_lines.iter().filter(|l| !l.text.is_empty()) {
        out.push('\n');
        out.push_str(&l.text);
    }
    out
}

/// One diagnostic per todo, in order, without those whose severity is `none`.
pub fn diagnostics(todos: &[Todo], settings: &Settings) -> Vec<Diagnostic> {
    let tags = settings.tags();
    todos
        .iter()
        .filter_map(|t| {
            let severity = severity(settings, &t.tag)?;
            let configured_tag = tags.contains(&t.tag);
            let range = match (t.tag_start, t.tag_end) {
                (Some(start), Some(end)) => Range { start, end },
                _ => Range {
                    start: t.start,
                    end: t.end.min(t.text_end),
                },
            };
            Some(Diagnostic {
                range,
                severity: severity as u8,
                code: configured_tag.then(|| t.tag.clone()),
                source: SOURCE.into(),
                message: message(t, configured_tag),
            })
        })
        .collect()
}

/// A hash to tell whether a list changed. Only comparable within one process.
pub fn fingerprint(diagnostics: &[Diagnostic]) -> u64 {
    let mut h = DefaultHasher::new();
    diagnostics.hash(&mut h);
    h.finish()
}

/// Configuration warnings for invalid `problemSeverity` values.
pub fn severity_warnings(settings: &Settings) -> Vec<String> {
    let mut bad = Vec::new();
    let mut check = |prefix: &str, a: &Attributes| {
        if let Some(v) = a.problem_severity.as_deref() {
            if parse(v).is_none() {
                bad.push(format!("{prefix}.problemSeverity ({v})"));
            }
        }
    };
    check("defaultHighlight", &settings.highlights.default_highlight);
    for (k, a) in &settings.highlights.custom_highlight {
        check(&format!("customHighlight.{k}"), a);
    }
    if bad.is_empty() {
        Vec::new()
    } else {
        vec![format!("Invalid problem severity: {}", bad.join(", "))]
    }
}

/// The status warning for a cut list. It names no total on purpose: the
/// extension notifies again whenever the warning text changes.
pub fn cap_warning() -> String {
    format!("Problems panel: showing only the first {WORKSPACE_CAP} todos in unopened files")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ExtraLine;
    use crate::pattern::build;
    use crate::position::Position;
    use crate::scanner::scan_text;

    fn settings(f: impl FnOnce(&mut Settings)) -> Settings {
        let mut s = Settings::default();
        f(&mut s);
        s
    }

    fn scan(s: &Settings, text: &str) -> Vec<Todo> {
        let p = build(&s.core()).unwrap();
        scan_text(&p, text.as_bytes(), "a.ts", None)
    }

    /// Sets `customHighlight[name].problemSeverity`.
    fn sev(s: &mut Settings, name: &str, value: &str) {
        s.highlights
            .custom_highlight
            .entry(name.into())
            .or_default()
            .problem_severity = Some(value.into());
    }

    fn default_sev(s: &mut Settings, value: &str) {
        s.highlights.default_highlight.problem_severity = Some(value.into());
    }

    fn at(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    fn r(start: Position, end: Position) -> Range {
        Range { start, end }
    }

    fn todo(tag: &str, before: &str, after: &str) -> Todo {
        Todo {
            start: at(0, 0),
            end: at(0, 4),
            text_end: at(0, 10),
            tag_start: Some(at(0, 0)),
            tag_end: Some(at(0, 4)),
            tag: tag.into(),
            sub_tag: None,
            before: before.into(),
            after: after.into(),
            extra_lines: vec![],
        }
    }

    fn message(t: Todo) -> String {
        diagnostics(&[t], &Settings::default()).remove(0).message
    }

    #[test]
    fn severity_resolves_custom_then_default_then_information() {
        let mut s = Settings::default();
        assert_eq!(severity(&s, "TODO"), Some(Severity::Information));
        default_sev(&mut s, "hint");
        assert_eq!(severity(&s, "TODO"), Some(Severity::Hint));
        sev(&mut s, "BUG", "error");
        assert_eq!(severity(&s, "BUG"), Some(Severity::Error));
        assert_eq!(severity(&s, "TODO"), Some(Severity::Hint));
        assert_eq!(Severity::Warning as u8, 2);
    }

    #[test]
    fn severity_uses_the_group_key() {
        let s = settings(|s| {
            s.general
                .tag_groups
                .insert("FIX".into(), vec!["FIXME".into(), "BUG".into()]);
            sev(s, "FIX", "warning");
            sev(s, "BUG", "error");
        });
        assert_eq!(severity(&s, "BUG"), Some(Severity::Warning));
        assert_eq!(severity(&s, "FIXME"), Some(Severity::Warning));
        assert_eq!(severity(&s, "TODO"), Some(Severity::Information));
    }

    #[test]
    fn severity_none_drops_the_todo() {
        let s = settings(|s| sev(s, "[x]", "none"));
        assert_eq!(severity(&s, "[x]"), None);
        let d = diagnostics(&scan(&s, "- [ ] open\n- [x] done\n"), &s);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code.as_deref(), Some("[ ]"));
    }

    #[test]
    fn an_invalid_severity_falls_through_and_is_reported() {
        let mut s = settings(|s| {
            sev(s, "TODO", "fatal");
            default_sev(s, "warning");
        });
        assert_eq!(severity(&s, "TODO"), Some(Severity::Warning));
        assert_eq!(
            severity_warnings(&s),
            ["Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)"]
        );

        // Values are case-sensitive.
        default_sev(&mut s, "Error");
        assert_eq!(severity(&s, "TODO"), Some(Severity::Information));
        assert_eq!(
            severity_warnings(&s),
            [
                "Invalid problem severity: defaultHighlight.problemSeverity (Error), \
              customHighlight.TODO.problemSeverity (fatal)"
            ]
        );

        assert!(severity_warnings(&Settings::default()).is_empty());
    }

    #[test]
    fn a_tagged_todo_becomes_a_diagnostic_on_its_tag() {
        let s = Settings::default();
        let d = diagnostics(&scan(&s, "let x = 1; // TODO fix the retry loop\n"), &s);
        assert_eq!(
            d,
            [Diagnostic {
                range: r(at(0, 14), at(0, 18)),
                severity: 3,
                code: Some("TODO".into()),
                source: "Clippings".into(),
                message: "fix the retry loop".into(),
            }]
        );
    }

    #[test]
    fn the_message_falls_back_to_before_then_tag_then_todo() {
        assert_eq!(message(todo("FIXME", "left", "")), "left");
        assert_eq!(message(todo("FIXME", "", "")), "FIXME");
        // Not a configured tag: the whole match says more than what precedes it.
        assert_eq!(message(todo("NOTE x", "//", "")), "NOTE x");
        assert_eq!(message(todo("NOTE x", "//", "y")), "y");
        assert_eq!(message(todo("", "", "")), "TODO");
        assert_eq!(message(todo("", "left", "")), "left");
    }

    #[test]
    fn continuation_lines_are_appended_on_their_own_lines() {
        let s = settings(|s| s.regex.regex = r"(//)\s*($TAGS).*(\n\s*//\s{2,}.*)*".into());
        let todos = scan(
            &s,
            "// TODO first line\n//   second line\n//   third line\n",
        );
        let d = diagnostics(&todos, &s);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message, "first line\nsecond line\nthird line");
        assert_eq!(d[0].range, r(at(0, 3), at(0, 7)));

        let mut t = todo("TODO", "", "first");
        t.extra_lines = ["", "last"]
            .into_iter()
            .zip(1..)
            .map(|(text, line)| ExtraLine {
                line,
                text: text.into(),
            })
            .collect();
        assert_eq!(message(t), "first\nlast");
    }

    #[test]
    fn an_untagged_todo_is_cut_at_the_end_of_its_line() {
        let s = Settings::default();
        let mut t = Todo {
            start: at(2, 4),
            end: at(3, 9),
            text_end: at(2, 20),
            tag_start: None,
            tag_end: None,
            ..todo("", "", "x")
        };
        let d = diagnostics(std::slice::from_ref(&t), &s);
        assert_eq!(d[0].range, r(at(2, 4), at(2, 20)));
        assert_eq!(d[0].code, None);

        t.end = at(2, 10);
        assert_eq!(diagnostics(&[t], &s)[0].range, r(at(2, 4), at(2, 10)));
    }

    #[test]
    fn a_regex_without_tags_gives_a_range_and_no_code() {
        let s = settings(|s| s.regex.regex = "NOTE.*".into());
        let d = diagnostics(&scan(&s, "// NOTE check this\n"), &s);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].range, r(at(0, 3), at(0, 18)));
        assert_eq!(d[0].code, None);
        assert_eq!(d[0].message, "NOTE check this");
    }

    /// Comment-aware detection builds todos without the regex match, so the
    /// range, the code and the message need their own check.
    #[test]
    fn comment_aware_todos_have_the_same_shape() {
        let mut s = settings(|s| {
            s.regex.comment_aware = true;
            s.regex.regex_case_sensitive = false;
            sev(s, "FIXME", "error");
        });
        let text = "let TODO = 1; /* todo one */\n/*\n * fixme two */\n// TODO\n// TODOS\n";
        let d = diagnostics(&scan(&s, text), &s);
        let shape: Vec<_> = d
            .iter()
            .map(|d| (d.range, d.code.as_deref(), d.severity, d.message.as_str()))
            .collect();
        assert_eq!(
            shape,
            [
                (r(at(0, 17), at(0, 21)), Some("TODO"), 3, "one"),
                (r(at(2, 3), at(2, 8)), Some("FIXME"), 1, "two"),
                (r(at(3, 3), at(3, 7)), Some("TODO"), 3, "TODO"),
            ]
        );

        s.regex.whole_word_by_tag.insert("TODO".into(), false);
        assert_eq!(diagnostics(&scan(&s, text), &s).len(), 4);
    }

    #[test]
    fn fingerprints_are_equal_for_equal_lists_only() {
        let s = Settings::default();
        let print = |text: &str| fingerprint(&diagnostics(&scan(&s, text), &s));
        let first = print("// TODO one\n// FIXME two\n");
        assert_eq!(first, print("// TODO one\n// FIXME two\n"));
        assert_ne!(first, print("// TODO one\n// FIXME three\n"));
        assert_ne!(first, print("\n// TODO one\n// FIXME two\n"));
    }

    #[test]
    fn the_cap_warning_is_one_constant_text() {
        assert_eq!(WORKSPACE_CAP, 5000);
        assert_eq!(
            cap_warning(),
            "Problems panel: showing only the first 5000 todos in unopened files"
        );
    }
}
