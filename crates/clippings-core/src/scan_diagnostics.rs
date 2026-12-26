//! What the scan diagnostics snapshot is made of (scan progress spec
//! section 2.4): scan records, the bounded error log and the replacement of
//! the home directory. Pure; the server fills it in.

use crate::settings::Settings;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;

/// Entries the error log keeps.
pub const ERROR_LOG_CAP: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ErrorSource {
    /// A directory entry the walker could not read.
    Walk,
    /// A file that could not be read.
    Read,
    /// A failed or panicked full walk.
    Scan,
    Configuration,
    Watcher,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEntry {
    pub at: String,
    pub source: ErrorSource,
    pub path: Option<String>,
    pub message: String,
}

/// The newest [`ERROR_LOG_CAP`] errors.
#[derive(Clone, Debug, Default)]
pub struct ErrorLog {
    entries: VecDeque<ErrorEntry>,
}

impl ErrorLog {
    /// Adds an entry and evicts the oldest one past the cap.
    pub fn push(&mut self, entry: ErrorEntry) {
        if self.entries.len() == ERROR_LOG_CAP {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Oldest first.
    pub fn entries(&self) -> Vec<ErrorEntry> {
        self.entries.iter().cloned().collect()
    }
}

/// Why a full scan started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanTrigger {
    Startup,
    Refresh,
    Configuration,
    #[serde(rename = "workspace folders")]
    WorkspaceFolders,
    #[serde(rename = "ignore file")]
    IgnoreFile,
    Git,
    Periodic,
    #[serde(rename = "watcher failure")]
    WatcherFailure,
    Recovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanOutcome {
    Completed,
    Cancelled,
    Failed,
    Superseded,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRecord {
    pub generation: u64,
    pub trigger: ScanTrigger,
    pub started_at: String,
    /// The time so far while the scan runs.
    pub duration_ms: u64,
    /// Absent while the scan runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<ScanOutcome>,
    pub files_scanned: u64,
    pub files_with_todos: u64,
    pub todos: u64,
    pub files_skipped: u64,
    pub error_count: u64,
}

/// The server's part of the snapshot, the answer to
/// `clippings/scanDiagnostics`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDiagnostics {
    pub version: String,
    pub protocol_version: u32,
    pub instance: String,
    pub pid: u32,
    pub os: String,
    pub arch: String,
    pub threads: usize,
    pub uptime_ms: u64,
    pub roots: RootsInfo,
    pub watcher: WatcherInfo,
    /// What the server runs on, which is not always what the client sent.
    pub settings: Settings,
    pub state: StateInfo,
    pub index: IndexCounts,
    pub scan: Scans,
    pub timings: Timings,
    /// Oldest first.
    pub errors: Vec<ErrorEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootsInfo {
    pub workspace_folders: Vec<String>,
    pub tree_roots: Vec<String>,
    pub scan_roots: Vec<String>,
    pub walked_roots: Vec<String>,
    pub from_root_folder: bool,
}

/// Who watches the walked roots for file changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WatcherKind {
    /// The editor, through a dynamic registration.
    Client,
    /// The server's own fallback.
    Notify,
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatcherInfo {
    pub kind: WatcherKind,
    pub registered: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateInfo {
    pub scanning: bool,
    pub interrupted: bool,
    pub needs_scan: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexCounts {
    /// Files on disk that have todos.
    pub disk_files: usize,
    pub disk_todos: usize,
    pub open_documents: usize,
    pub admitted_documents: usize,
    pub visible_todos: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scans {
    pub current: Option<ScanRecord>,
    pub last: Option<ScanRecord>,
    pub completed_scans: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timings {
    pub last_view_build_ms: Option<u64>,
    pub last_walk_ms: Option<u64>,
}

/// `2026-12-25T10:15:30Z`: UTC, whole seconds.
pub fn timestamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Replaces each occurrence of `home` in `text` with `~`. An occurrence is a
/// whole path prefix: `/Users/g` is found in `/Users/g/x` and inside a
/// message, but not in `/Users/gina` or `/mnt/Users/g`. A Windows home matches
/// with either separator and in either case of its drive letter.
pub fn home_relative(text: &str, home: Option<&str>) -> String {
    let home = home.unwrap_or_default().trim_end_matches(['/', '\\']);
    if home.chars().count() < 2 {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut before = None;
    while let Some(c) = rest.chars().next() {
        let starts_path = !before.is_some_and(|b| is_name_char(b) || matches!(b, '/' | '\\'));
        let after = strip_home(rest, home).filter(|_| starts_path);
        match after {
            Some(after) if !after.chars().next().is_some_and(is_name_char) => {
                out.push('~');
                before = home.chars().next_back();
                rest = after;
            }
            _ => {
                out.push(c);
                before = Some(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// Applies [`home_relative`] to every string in `value`, object keys excluded.
pub fn redact_home(value: &mut Value, home: Option<&str>) {
    match value {
        Value::String(s) => *s = home_relative(s, home),
        Value::Array(items) => items.iter_mut().for_each(|v| redact_home(v, home)),
        Value::Object(fields) => fields.values_mut().for_each(|v| redact_home(v, home)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// `text` after a leading `home`. A Windows home (`C:\...`) matches its drive
/// letter in either case, and each of its separators matches `/`, `\` or the
/// `\\` of a Debug-formatted path. Everything else matches exactly.
fn strip_home<'a>(text: &'a str, home: &str) -> Option<&'a str> {
    let drive = match home.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => char::from(*drive),
        _ => return text.strip_prefix(home),
    };
    let rest = text.strip_prefix(|c: char| c.eq_ignore_ascii_case(&drive))?;
    home.chars().skip(1).try_fold(rest, |rest, c| match c {
        '/' | '\\' => rest
            .strip_prefix(r"\\")
            .or_else(|| rest.strip_prefix(['/', '\\'])),
        _ => rest.strip_prefix(c),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_relative_replaces_unix_and_windows_homes() {
        let h = Some("/Users/g");
        assert_eq!(home_relative("/Users/g/src/app", h), "~/src/app");
        assert_eq!(home_relative("/Users/g", h), "~");
        assert_eq!(home_relative("/Users/g/", Some("/Users/g/")), "~/");
        assert_eq!(
            home_relative(r"C:\Users\g\src", Some(r"C:\Users\g")),
            r"~\src"
        );
        assert_eq!(
            home_relative(r"c:\Users\g\src", Some(r"C:\Users\g")),
            r"~\src",
            "drive letter case"
        );
    }

    /// Globs from the view state use slashes, and Debug-formatted messages
    /// double the backslashes.
    #[test]
    fn home_relative_matches_a_windows_home_with_any_separator() {
        for home in [r"C:\Users\g", "C:/Users/g", "C:\\Users\\g\\"] {
            for (text, want) in [
                ("C:/Users/g/src/**/*", "~/src/**/*"),
                ("c:/Users/g", "~"),
                (r"C:\Users\g\src", r"~\src"),
                (
                    r#"invalid glob "C:\\Users\\g\\{a""#,
                    r#"invalid glob "~\\{a""#,
                ),
                ("C:/Users/gina/x", "C:/Users/gina/x"),
                (r"C:\\Users\\gina", r"C:\\Users\\gina"),
                ("D:/Users/g/x", "D:/Users/g/x"),
            ] {
                assert_eq!(home_relative(text, Some(home)), want, "home {home}");
            }
        }
        assert_eq!(
            home_relative(r"\Users\g\x", Some("/Users/g")),
            r"\Users\g\x",
            "a Unix home matches exactly"
        );
    }

    #[test]
    fn home_relative_leaves_lookalikes_alone() {
        let h = Some("/Users/g");
        for same in [
            "/Users/gina/x",
            "/Users/g.bak/x",
            "/Users/g-old",
            "/mnt/Users/g/x",
            "file:///Users/g/x",
            "src/**/*.ts",
        ] {
            assert_eq!(home_relative(same, h), same);
        }
        for home in [None, Some(""), Some("/")] {
            assert_eq!(home_relative("/Users/g/x", home), "/Users/g/x");
        }
    }

    #[test]
    fn home_relative_reaches_into_messages() {
        assert_eq!(
            home_relative(
                "/Users/g/a: Permission denied (see /Users/g/b)",
                Some("/Users/g")
            ),
            "~/a: Permission denied (see ~/b)"
        );
    }

    #[test]
    fn redact_home_walks_every_string_but_no_key() {
        let mut v =
            serde_json::json!({ "/Users/g/key": ["/Users/g/a", { "p": "/Users/g/b", "n": 1 }] });
        redact_home(&mut v, Some("/Users/g"));
        assert_eq!(
            v,
            serde_json::json!({ "/Users/g/key": ["~/a", { "p": "~/b", "n": 1 }] })
        );
    }

    #[test]
    fn the_error_log_keeps_the_newest_50_oldest_first() {
        let mut log = ErrorLog::default();
        for i in 0..60 {
            log.push(ErrorEntry {
                at: String::new(),
                source: ErrorSource::Read,
                path: None,
                message: i.to_string(),
            });
        }
        let e = log.entries();
        assert_eq!(
            (e.len(), e[0].message.as_str(), e[49].message.as_str()),
            (50, "10", "59")
        );
    }

    #[test]
    fn records_serialise_with_the_spec_names() {
        let r = ScanRecord {
            generation: 4,
            trigger: ScanTrigger::WorkspaceFolders,
            started_at: "t".into(),
            duration_ms: 43,
            outcome: None,
            files_scanned: 3,
            files_with_todos: 2,
            todos: 5,
            files_skipped: 1,
            error_count: 0,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["trigger"], "workspace folders");
        assert_eq!(v["startedAt"], "t");
        assert_eq!(v["filesWithTodos"], 2);
        assert!(v.get("outcome").is_none(), "absent on a running scan");
        let names = |t: ScanTrigger| serde_json::to_value(t).unwrap();
        assert_eq!(names(ScanTrigger::IgnoreFile), "ignore file");
        assert_eq!(names(ScanTrigger::WatcherFailure), "watcher failure");
        assert_eq!(
            serde_json::to_value(ScanOutcome::Superseded).unwrap(),
            "superseded"
        );
        assert_eq!(
            serde_json::to_value(ErrorSource::Configuration).unwrap(),
            "configuration"
        );
        use chrono::TimeZone;
        assert_eq!(
            timestamp(
                chrono::Utc
                    .with_ymd_and_hms(2026, 12, 25, 10, 15, 30)
                    .unwrap()
            ),
            "2026-12-25T10:15:30Z"
        );
    }
}
