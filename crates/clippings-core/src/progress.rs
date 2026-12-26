//! Live progress of a full scan (scan progress spec section 3.2): counters
//! that the walk's worker threads bump and the scheduler samples.

use crate::globs::slash_path;
use crate::roots::deepest_root;
use crate::scan_diagnostics::ErrorSource;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Issues kept per scan. Later ones are only counted.
pub const MAX_SCAN_ISSUES: usize = 50;

/// An entry or a file the walk could not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanIssue {
    pub source: ErrorSource,
    pub path: Option<PathBuf>,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgressCounts {
    /// Text files read, each path once.
    pub scanned: u64,
    pub with_todos: u64,
    pub todos: u64,
    /// Binary, oversized and unreadable files, once per visit.
    pub skipped: u64,
    /// Every issue, including those past [`MAX_SCAN_ISSUES`].
    pub error_count: u64,
}

/// Aligned so that the counters, written once per file, share no cache line
/// with `want_current`, which every worker reads once per file.
#[derive(Default)]
#[repr(align(128))]
struct Counters {
    scanned: AtomicU64,
    with_todos: AtomicU64,
    todos: AtomicU64,
    skipped: AtomicU64,
    error_count: AtomicU64,
}

/// Shared between the workers of one walk and the scheduler.
pub struct ScanProgress {
    counters: Counters,
    /// Set by the scheduler; the first worker to see it stores its path.
    want_current: AtomicBool,
    current: Mutex<Option<PathBuf>>,
    issues: Mutex<Vec<ScanIssue>>,
}

impl ScanProgress {
    pub fn new() -> Self {
        Self {
            counters: Counters::default(),
            want_current: AtomicBool::new(true),
            current: Mutex::new(None),
            issues: Mutex::new(Vec::new()),
        }
    }

    /// Worker: about to scan `path`. Only a load when no sample is wanted; a
    /// plain `swap` would write to a line every worker shares, once per file.
    pub fn start_file(&self, path: &Path) {
        if self.want_current.load(Ordering::Relaxed)
            && self
                .want_current
                .compare_exchange(true, false, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            *self.current.lock().unwrap() = Some(path.to_path_buf());
        }
    }

    /// Worker: read a text file with `todos` todos. For the first visit of a
    /// path only.
    pub fn file_scanned(&self, todos: usize) {
        let c = &self.counters;
        c.scanned.fetch_add(1, Ordering::Relaxed);
        if todos > 0 {
            c.with_todos.fetch_add(1, Ordering::Relaxed);
            c.todos.fetch_add(todos as u64, Ordering::Relaxed);
        }
    }

    /// Worker: passed over a binary, oversized or unreadable file.
    pub fn file_skipped(&self) {
        self.counters.skipped.fetch_add(1, Ordering::Relaxed);
    }

    /// Worker: something could not be read.
    pub fn issue(&self, source: ErrorSource, path: Option<&Path>, message: String) {
        let earlier = self.counters.error_count.fetch_add(1, Ordering::Relaxed);
        if earlier < MAX_SCAN_ISSUES as u64 {
            self.issues.lock().unwrap().push(ScanIssue {
                source,
                path: path.map(Path::to_path_buf),
                message,
            });
        }
    }

    pub fn counts(&self) -> ProgressCounts {
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        let c = &self.counters;
        ProgressCounts {
            scanned: get(&c.scanned),
            with_todos: get(&c.with_todos),
            todos: get(&c.todos),
            skipped: get(&c.skipped),
            error_count: get(&c.error_count),
        }
    }

    /// Scheduler: the path stored since the last call, if any, and a request
    /// for the next one.
    pub fn take_current(&self) -> Option<PathBuf> {
        let path = self.current.lock().unwrap().take();
        self.want_current.store(true, Ordering::Relaxed);
        path
    }

    /// The kept issues, leaving none.
    pub fn take_issues(&self) -> Vec<ScanIssue> {
        std::mem::take(&mut self.issues.lock().unwrap())
    }
}

impl Default for ScanProgress {
    fn default() -> Self {
        Self::new()
    }
}

/// `path` relative to its deepest root in `roots`, with `/` separators and
/// lossy UTF-8. The whole path when no root holds it or it is a root itself.
pub fn display_path(path: &Path, roots: &[PathBuf]) -> String {
    let relative = deepest_root(path, roots)
        .and_then(|root| path.strip_prefix(root).ok())
        .filter(|p| !p.as_os_str().is_empty());
    slash_path(relative.unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_add_up() {
        let p = ScanProgress::new();
        p.file_scanned(0);
        p.file_scanned(3);
        p.file_skipped();
        assert_eq!(
            p.counts(),
            ProgressCounts {
                scanned: 2,
                with_todos: 1,
                todos: 3,
                skipped: 1,
                error_count: 0
            }
        );
    }

    #[test]
    fn one_path_is_stored_per_request() {
        let p = ScanProgress::new();
        p.start_file(Path::new("/w/a"));
        p.start_file(Path::new("/w/b"));
        assert_eq!(p.take_current(), Some(PathBuf::from("/w/a")));
        p.start_file(Path::new("/w/c"));
        p.start_file(Path::new("/w/d"));
        assert_eq!(p.take_current(), Some(PathBuf::from("/w/c")));
        assert_eq!(p.take_current(), None, "no worker started a file since");
    }

    #[test]
    fn issues_stop_at_50_but_the_count_goes_on() {
        let p = ScanProgress::new();
        for i in 0..60 {
            p.issue(ErrorSource::Read, None, i.to_string());
        }
        assert_eq!(p.counts().error_count, 60);
        let kept = p.take_issues();
        assert_eq!(
            (
                kept.len(),
                kept[0].message.as_str(),
                kept[49].message.as_str()
            ),
            (50, "0", "49")
        );
    }

    #[test]
    fn display_path_is_relative_to_the_deepest_root() {
        let roots = [PathBuf::from("/w"), PathBuf::from("/w/inner")];
        assert_eq!(
            display_path(Path::new("/w/inner/src/a.ts"), &roots),
            "src/a.ts"
        );
        assert_eq!(display_path(Path::new("/w/b.ts"), &roots), "b.ts");
        assert_eq!(
            display_path(Path::new("/elsewhere/x"), &roots),
            "/elsewhere/x"
        );
    }

    #[test]
    fn display_path_of_a_root_is_the_whole_path() {
        let roots = [PathBuf::from("/w/a.ts")];
        assert_eq!(display_path(Path::new("/w/a.ts"), &roots), "/w/a.ts");
    }

    #[cfg(unix)]
    #[test]
    fn display_path_is_lossy_for_non_utf8_names() {
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(std::ffi::OsStr::from_bytes(b"/w/caf\xe9.ts"));
        assert_eq!(display_path(p, &[PathBuf::from("/w")]), "caf\u{fffd}.ts");
    }
}
