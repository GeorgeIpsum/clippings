//! Parallel walk and scan of the walked roots (spec section 5.3 and 5.5).

use crate::admission::DirPruning;
use crate::config::CoreConfig;
use crate::fs::Fs;
use crate::model::FileResult;
use crate::pattern::ScanPattern;
use crate::progress::ScanProgress;
use crate::roots::deepest_root;
use crate::scan_diagnostics::ErrorSource;
use crate::scanner::{scan_file_with, searcher};
use crate::CoreError;
use ignore::{DirEntry, WalkBuilder, WalkState};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub struct WalkOutcome {
    /// Files with at least one todo, sorted by path.
    pub files: Vec<FileResult>,
    /// Every admitted text file seen, sorted, including files without todos.
    pub seen: Vec<PathBuf>,
    pub cancelled: bool,
}

struct EntryFilter {
    roots: Vec<PathBuf>,
    rules: DirPruning,
}

impl EntryFilter {
    fn keep(&self, e: &DirEntry) -> bool {
        if e.depth() == 0 {
            return true;
        }
        let path = e.path();
        let Some(root) = deepest_root(path, &self.roots) else {
            return true;
        };
        if e.file_type().is_some_and(|t| t.is_dir()) {
            return !self.rules.prunes(path, root, |d| d.join(".git").exists());
        }
        self.rules.file_allowed(path, root)
    }
}

/// The path of a walk error and its text without that path.
fn walk_issue(e: &ignore::Error) -> (Option<&Path>, String) {
    let mut inner = e;
    let path = loop {
        match inner {
            ignore::Error::WithPath { path, .. } => break Some(path.as_path()),
            ignore::Error::WithLineNumber { err, .. } | ignore::Error::WithDepth { err, .. } => {
                inner = err;
            }
            _ => break None,
        }
    };
    let message = e
        .io_error()
        .map_or_else(|| e.to_string(), |e| e.to_string());
    (path, message)
}

pub fn walk_and_scan(
    cfg: &CoreConfig,
    roots: &[PathBuf],
    pattern: &ScanPattern,
    fs: Arc<dyn Fs>,
    cancel: &AtomicBool,
) -> Result<WalkOutcome, CoreError> {
    walk_and_scan_observed(cfg, roots, pattern, fs, cancel, &ScanProgress::new())
}

/// [`walk_and_scan`], reporting to `progress` while it runs.
pub fn walk_and_scan_observed(
    cfg: &CoreConfig,
    roots: &[PathBuf],
    pattern: &ScanPattern,
    fs: Arc<dyn Fs>,
    cancel: &AtomicBool,
    progress: &ScanProgress,
) -> Result<WalkOutcome, CoreError> {
    if roots.is_empty() {
        return Ok(WalkOutcome {
            files: Vec::new(),
            seen: Vec::new(),
            cancelled: false,
        });
    }
    let filter = Arc::new(EntryFilter {
        roots: roots.to_vec(),
        rules: DirPruning::new(cfg)?,
    });
    let mut builder = WalkBuilder::new(&roots[0]);
    for r in &roots[1..] {
        builder.add(r);
    }
    builder
        .hidden(!cfg.include_hidden_files)
        .threads(std::thread::available_parallelism().map_or(4, |n| n.get()));
    if cfg.respect_ignore_files {
        builder.add_custom_ignore_filename(".rgignore");
    } else {
        builder
            .ignore(false)
            .git_ignore(false)
            .git_exclude(false)
            .git_global(false)
            .parents(false);
    }
    let f = filter.clone();
    builder.filter_entry(move |e| f.keep(e));

    // Keyed by path: overlapping roots reach the same file more than once.
    let results: Mutex<BTreeMap<PathBuf, FileResult>> = Mutex::new(BTreeMap::new());
    let seen: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let cancelled = AtomicBool::new(false);
    builder.build_parallel().run(|| {
        let fs = fs.clone();
        let mut searcher = searcher(pattern);
        let (results, seen, cancelled) = (&results, &seen, &cancelled);
        Box::new(move |entry| {
            if cancel.load(Ordering::Relaxed) {
                cancelled.store(true, Ordering::Relaxed);
                return WalkState::Quit;
            }
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    tracing::debug!("walk: {e}");
                    let (path, message) = walk_issue(&e);
                    progress.issue(ErrorSource::Walk, path, message);
                    return WalkState::Continue;
                }
            };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                return WalkState::Continue;
            }
            progress.start_file(entry.path());
            match scan_file_with(&mut searcher, fs.as_ref(), pattern, entry.path()) {
                Ok(Some(todos)) => {
                    let path = entry.path().to_path_buf();
                    // A nested root reaches a file again: count it once.
                    let first_visit = seen.lock().unwrap().insert(path.clone());
                    if first_visit {
                        progress.file_scanned(todos.len());
                    }
                    if !todos.is_empty() {
                        results
                            .lock()
                            .unwrap()
                            .insert(path.clone(), FileResult { path, todos });
                    }
                }
                Ok(None) => progress.file_skipped(),
                Err(e) => {
                    tracing::debug!("skipping {}: {e}", entry.path().display());
                    progress.file_skipped();
                    progress.issue(ErrorSource::Read, Some(entry.path()), e.to_string());
                }
            }
            WalkState::Continue
        })
    });
    Ok(WalkOutcome {
        files: results.into_inner().unwrap().into_values().collect(),
        seen: seen.into_inner().unwrap().into_iter().collect(),
        cancelled: cancelled.into_inner(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::NativeFs;
    use crate::pattern;
    use crate::progress::{ProgressCounts, ScanIssue};
    use std::io;

    #[test]
    fn nested_roots_yield_each_file_once() {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        let inner = root.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(root.join("a.ts"), "// TODO outer\n").unwrap();
        std::fs::write(inner.join("b.ts"), "// TODO inner\n").unwrap();
        std::fs::write(inner.join("c.ts"), "no tags\n").unwrap();
        let cfg = CoreConfig::default();
        let p = pattern::build(&cfg).unwrap();
        let out = walk_and_scan(
            &cfg,
            &[root.clone(), inner.clone()],
            &p,
            Arc::new(NativeFs),
            &AtomicBool::new(false),
        )
        .unwrap();
        let files: Vec<_> = out.files.iter().map(|f| f.path.clone()).collect();
        assert_eq!(files, vec![root.join("a.ts"), inner.join("b.ts")]);
        assert_eq!(
            out.seen,
            vec![root.join("a.ts"), inner.join("b.ts"), inner.join("c.ts")]
        );
    }

    #[test]
    fn a_cancelled_walk_reports_it_and_scans_nothing() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("a.ts"), "// TODO\n").unwrap();
        let cfg = CoreConfig::default();
        let p = crate::pattern::build(&cfg).unwrap();
        let out = walk_and_scan(
            &cfg,
            &[t.path().to_path_buf()],
            &p,
            Arc::new(NativeFs),
            &AtomicBool::new(true),
        )
        .unwrap();
        assert!(out.cancelled);
        assert!(out.files.is_empty() && out.seen.is_empty());
    }

    fn observe(roots: &[PathBuf], fs: Arc<dyn Fs>, progress: &ScanProgress) -> WalkOutcome {
        let cfg = CoreConfig::default();
        let p = pattern::build(&cfg).unwrap();
        walk_and_scan_observed(&cfg, roots, &p, fs, &AtomicBool::new(false), progress).unwrap()
    }

    #[test]
    fn observed_counts_match_the_outcome() {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        std::fs::write(root.join("a.ts"), "// TODO a\n").unwrap();
        std::fs::write(root.join("b.ts"), "// FIXME b\n// TODO c\n").unwrap();
        std::fs::write(root.join("c.ts"), "no tags\n").unwrap();
        std::fs::write(root.join("bin.dat"), b"\x00// TODO\n").unwrap();
        let progress = ScanProgress::new();
        let out = observe(&[root], Arc::new(NativeFs), &progress);
        assert_eq!((out.seen.len(), out.files.len()), (3, 2));
        assert_eq!(
            progress.counts(),
            ProgressCounts {
                scanned: 3,
                with_todos: 2,
                todos: 3,
                skipped: 1,
                error_count: 0
            }
        );
        assert!(progress.take_current().is_some());
    }

    /// The counters see what the scanner kept, so a tag outside a comment is
    /// not in the live count either.
    #[test]
    fn observed_counts_follow_comment_aware_detection() {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        std::fs::write(root.join("a.ts"), "// TODO a\nTODO = 1\n").unwrap();
        std::fs::write(root.join("b.ts"), "TODO = 1\n").unwrap();
        let cfg = CoreConfig {
            comment_aware: true,
            ..CoreConfig::default()
        };
        let p = pattern::build(&cfg).unwrap();
        let progress = ScanProgress::new();
        let cancel = AtomicBool::new(false);
        let out = walk_and_scan_observed(&cfg, &[root], &p, Arc::new(NativeFs), &cancel, &progress)
            .unwrap();
        let c = progress.counts();
        assert_eq!((c.scanned, c.with_todos, c.todos), (2, 1, 1));
        assert_eq!((out.seen.len(), out.files.len()), (2, 1));
    }

    /// The native file system, except that `locked.ts` cannot be read.
    struct DeniedFs;

    impl Fs for DeniedFs {
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            NativeFs.read(path)
        }
        fn len(&self, path: &Path) -> io::Result<u64> {
            if path.ends_with("locked.ts") {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"));
            }
            NativeFs.len(path)
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn io::Read + Send>> {
            NativeFs.open(path)
        }
        fn exists(&self, path: &Path) -> bool {
            NativeFs.exists(path)
        }
        fn is_dir(&self, path: &Path) -> bool {
            NativeFs.is_dir(path)
        }
    }

    #[test]
    fn an_unreadable_file_is_an_issue() {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        std::fs::write(root.join("a.ts"), "// TODO a\n").unwrap();
        std::fs::write(root.join("locked.ts"), "// TODO b\n").unwrap();
        let progress = ScanProgress::new();
        let out = observe(std::slice::from_ref(&root), Arc::new(DeniedFs), &progress);
        assert_eq!(out.seen, vec![root.join("a.ts")]);
        assert_eq!(
            progress.take_issues(),
            vec![ScanIssue {
                source: ErrorSource::Read,
                path: Some(root.join("locked.ts")),
                message: "denied".into()
            }]
        );
        let c = progress.counts();
        assert_eq!((c.scanned, c.skipped, c.error_count), (1, 1, 1));
    }

    #[test]
    fn nested_roots_count_each_file_once() {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        let inner = root.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(root.join("a.ts"), "// TODO outer\n").unwrap();
        std::fs::write(inner.join("b.ts"), "// TODO inner\n").unwrap();
        std::fs::write(inner.join("c.ts"), "no tags\n").unwrap();
        let progress = ScanProgress::new();
        let out = observe(&[root, inner], Arc::new(NativeFs), &progress);
        let c = progress.counts();
        assert_eq!(c.scanned, out.seen.len() as u64);
        assert_eq!((c.scanned, c.with_todos, c.todos), (3, 2, 2));
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_directory_is_a_walk_issue() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        let locked = root.join("locked");
        std::fs::create_dir(&locked).unwrap();
        let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m));
        mode(0o000).unwrap();
        let as_root = std::fs::read_dir(&locked).is_ok();
        let progress = ScanProgress::new();
        observe(&[root], Arc::new(NativeFs), &progress);
        mode(0o755).unwrap();
        if as_root {
            return;
        }
        let issues = progress.take_issues();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].source, ErrorSource::Walk);
        assert_eq!(issues[0].path.as_deref(), Some(locked.as_path()));
        assert!(
            !issues[0].message.contains(&*locked.to_string_lossy()),
            "the path is not repeated in the message"
        );
    }
}
