//! Scheduler tests that drive `Server` directly, to control the order of
//! file events, worker results and timers.

use super::*;
use crate::fs::NativeFs;
use crate::model::FileResult;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::sync::Mutex;

thread_local! {
    /// URI whose scan panics, on this test's thread only.
    static PANIC_ON: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Called from `scan_document`: the seam for injecting a panicking scan.
pub(super) fn maybe_panic(uri: &str) {
    if PANIC_ON.with(|p| p.borrow().as_deref() == Some(uri)) {
        panic!("injected scan panic for {uri}");
    }
}

/// A native file system that records every `is_dir` call and every read.
#[derive(Default)]
struct RecordingFs {
    is_dir_calls: Mutex<Vec<PathBuf>>,
    reads: Mutex<Vec<PathBuf>>,
}

impl Fs for RecordingFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.lock().unwrap().push(path.to_path_buf());
        NativeFs.read(path)
    }
    fn len(&self, path: &Path) -> std::io::Result<u64> {
        NativeFs.len(path)
    }
    fn open(&self, path: &Path) -> std::io::Result<Box<dyn std::io::Read + Send>> {
        NativeFs.open(path)
    }
    fn exists(&self, path: &Path) -> bool {
        NativeFs.exists(path)
    }
    fn is_dir(&self, path: &Path) -> bool {
        self.is_dir_calls.lock().unwrap().push(path.to_path_buf());
        NativeFs.is_dir(path)
    }
}

fn workspace() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(t.path()).unwrap();
    write(&root.join("src/a.ts"), "// TODO alpha\n");
    write(&root.join("b.ts"), "// FIXME beta\n");
    (t, root)
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn server(root: &Path, settings: Value, fs: Arc<dyn Fs>) -> (Server, Receiver<Message>) {
    server_env(root, settings, fs, Arc::new(|_| None))
}

fn server_env(
    root: &Path,
    settings: Value,
    fs: Arc<dyn Fs>,
    env: Env,
) -> (Server, Receiver<Message>) {
    let params: InitializeParams = serde_json::from_value(json!({
        "workspaceFolders": [{ "uri": file_uri(root), "name": "w" }],
        "initializationOptions": { "protocolVersion": 2, "settings": settings },
    }))
    .unwrap();
    let (tx, rx) = unbounded();
    (Server::new(tx, fs, env, &params), rx)
}

fn notification(method: &str, params: Value) -> Notification {
    Notification::new(method.to_string(), params)
}

/// Delivers file events and runs the event timer.
fn events(s: &mut Server, changes: &[(&Path, u8)]) {
    let now = Instant::now();
    let changes: Vec<Value> = changes
        .iter()
        .map(|(p, kind)| json!({ "uri": file_uri(p), "type": kind }))
        .collect();
    s.handle_notification(
        notification(
            method::DID_CHANGE_WATCHED_FILES,
            json!({ "changes": changes }),
        ),
        now,
    );
    s.tick(now + EVENT_DELAY);
}

fn afters(s: &Server, path: &Path) -> Option<Vec<String>> {
    s.index
        .disk(path)
        .map(|todos| todos.iter().map(|t| t.after.clone()).collect())
}

/// The next walk result from the worker thread.
fn next_walk(s: &Server) -> Work {
    loop {
        let w = s
            .work_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("walk result");
        if matches!(w, Work::Walk { .. }) {
            return w;
        }
    }
}

fn walk(
    generation: u64,
    roots: Vec<PathBuf>,
    outcome: Result<WalkOutcome, String>,
    elapsed: Duration,
) -> Work {
    Work::Walk {
        generation,
        roots,
        outcome,
        elapsed,
    }
}

fn fixed_outcome(files: Vec<FileResult>) -> Result<WalkOutcome, String> {
    let seen = files.iter().map(|f| f.path.clone()).collect();
    Ok(WalkOutcome {
        files,
        seen,
        cancelled: false,
    })
}

fn todo_file(path: PathBuf, after: &str) -> FileResult {
    let text = format!("// TODO {after}\n");
    let pattern = pattern::build(&crate::config::CoreConfig::default()).unwrap();
    FileResult {
        todos: scan_text(&pattern, text.as_bytes(), &path.to_string_lossy(), None),
        path,
    }
}

#[test]
fn an_invalid_glob_is_reported_instead_of_crashing() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "filtering": { "excludeGlobs": ["src/[abc"] } }),
        Arc::new(NativeFs),
    );
    s.send_status();
    let error = s.last_status.as_ref().unwrap().error.clone().unwrap();
    assert!(error.contains("src/[abc"), "{error}");
}

#[test]
fn events_in_pruned_directories_are_dropped_before_stat_or_rewalk() {
    let (_t, root) = workspace();
    let nm = root.join("node_modules");
    let generated = root.join("gen");
    write(&nm.join("pkg/a.ts"), "// TODO from node_modules\n");
    write(&generated.join("x/a.ts"), "// TODO generated\n");
    let fs = Arc::new(RecordingFs::default());
    let (mut s, _rx) = server(
        &root,
        json!({ "filtering": { "excludeGlobs": ["**/node_modules/*/**", "gen/**"] } }),
        fs.clone(),
    );
    write(&root.join("src/c.ts"), "// TODO control\n");
    let started = Instant::now();
    events(
        &mut s,
        &[
            (&nm, p::FILE_CREATED),
            (&nm.join("pkg"), p::FILE_CREATED),
            (&nm.join("pkg/a.ts"), p::FILE_CREATED),
            (&generated, p::FILE_CREATED),
            (&generated.join("x/a.ts"), p::FILE_CREATED),
            (&root.join("src/c.ts"), p::FILE_CREATED),
        ],
    );
    let answer = s.handle_request(
        Request::new(
            RequestId::from(1),
            method::CHILDREN.to_string(),
            json!({ "parent": null }),
        ),
        started,
    );
    assert!(answer.response_result.is_ok());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the scheduler stays responsive"
    );

    assert_eq!(
        afters(&s, &root.join("src/c.ts")),
        Some(vec!["control".to_string()]),
        "control event processed"
    );
    assert_eq!(afters(&s, &nm.join("pkg/a.ts")), None);
    assert_eq!(afters(&s, &generated.join("x/a.ts")), None);
    let calls = fs.is_dir_calls.lock().unwrap().clone();
    let inside: Vec<_> = calls
        .iter()
        .filter(|c| {
            (c.starts_with(&nm) && **c != nm) || (c.starts_with(&generated) && **c != generated)
        })
        .collect();
    assert!(inside.is_empty(), "statted inside pruned dirs: {inside:?}");

    // A rewalk prunes as a full walk does, and never enters a pruned directory.
    let visited = s.rewalk_candidates(&root).unwrap();
    assert!(visited.contains(&root.join("src/a.ts")));
    assert!(
        !visited
            .iter()
            .any(|f| f.starts_with(&nm) || f.starts_with(&generated)),
        "{visited:?}"
    );
    assert!(s.rewalk_candidates(&nm).is_none());
    assert!(s.rewalk_candidates(&generated).is_none());
}

#[test]
fn ignore_file_events_rescan_only_when_they_can_matter() {
    let (_t, root) = workspace();
    write(&root.join("node_modules/x/.gitignore"), "*.ts\n");
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));

    events(
        &mut s,
        &[(&root.join("node_modules/x/.gitignore"), p::FILE_CHANGED)],
    );
    assert_eq!(s.scan_generation, 0, "inside node_modules");
    assert!(!s.scanning && !s.needs_scan);

    // Without ignore-file support, an ignore file is an ordinary file.
    let mut core = s.settings.core();
    core.respect_ignore_files = false;
    s.admission = Arc::new(Admission::new(&core, s.walked.clone(), s.fs.clone()).unwrap());
    events(&mut s, &[(&root.join(".gitignore"), p::FILE_CHANGED)]);
    assert_eq!(s.scan_generation, 0, "ignore files not respected");

    // Control: a respected ignore file at the root does rescan.
    s.rebuild_scan_state();
    events(&mut s, &[(&root.join(".gitignore"), p::FILE_CHANGED)]);
    assert_eq!(s.scan_generation, 1);
}

#[test]
fn file_events_during_a_walk_survive_its_application() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let w = next_walk(&s);

    write(&root.join("c.ts"), "// TODO created\n");
    std::fs::remove_file(root.join("b.ts")).unwrap();
    write(&root.join("src/a.ts"), "// TODO edited\n");
    write(&root.join("lib/d.ts"), "// TODO in new dir\n");
    events(
        &mut s,
        &[
            (&root.join("c.ts"), p::FILE_CREATED),
            (&root.join("b.ts"), p::FILE_DELETED),
            (&root.join("src/a.ts"), p::FILE_CHANGED),
            (&root.join("lib"), p::FILE_CREATED),
        ],
    );
    s.handle_work(w, Instant::now());

    assert!(!s.scanning);
    assert_eq!(
        afters(&s, &root.join("c.ts")),
        Some(vec!["created".to_string()])
    );
    assert_eq!(afters(&s, &root.join("b.ts")), None, "no ghost");
    assert_eq!(
        afters(&s, &root.join("src/a.ts")),
        Some(vec!["edited".to_string()])
    );
    assert_eq!(
        afters(&s, &root.join("lib/d.ts")),
        Some(vec!["in new dir".to_string()])
    );

    // A new generation forgets paths touched during the one it replaced:
    // its walk started after those events, so it applies in full.
    s.full_rescan(ScanTrigger::Refresh, now);
    write(
        &root.join("e.ts"),
        "// TODO touched in the old generation\n",
    );
    events(&mut s, &[(&root.join("e.ts"), p::FILE_CREATED)]);
    s.full_rescan(ScanTrigger::Refresh, now);
    let generation = s.scan_generation;
    s.handle_work(
        walk(
            generation,
            s.walked.clone(),
            fixed_outcome(vec![]),
            Duration::ZERO,
        ),
        Instant::now(),
    );
    assert_eq!(afters(&s, &root.join("e.ts")), None);
}

#[test]
fn a_panicking_scan_keeps_the_documents_previous_state() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Arc::new(NativeFs),
    );
    let good = file_uri(&root.join("good.ts"));
    let bad = file_uri(&root.join("bad.ts"));
    let now = Instant::now();
    for uri in [&good, &bad] {
        s.handle_notification(
            notification(
                method::DID_OPEN,
                json!({ "textDocument": { "uri": uri, "languageId": "typescript", "version": 1, "text": "// TODO one\n" } }),
            ),
            now,
        );
    }
    s.tick(now);
    while rx.try_recv().is_ok() {}

    PANIC_ON.with(|p| *p.borrow_mut() = Some(bad.clone()));
    s.handle_notification(
        notification(
            method::DID_CHANGE,
            json!({ "textDocument": { "uri": bad, "version": 2 }, "contentChanges": [{ "text": "// TODO two\n" }] }),
        ),
        now,
    );
    s.tick(now + BUFFER_DELAY);
    let sent: Vec<Message> = rx.try_iter().collect();
    assert!(
        !sent
            .iter()
            .any(|m| matches!(m, Message::Notification(n) if n.method == method::DECORATIONS)),
        "no decorations for the panicking document"
    );
    let todos = |s: &Server, uri: &str| -> Vec<String> {
        s.index
            .buffer(uri)
            .map(|b| b.todos.iter().map(|t| t.after.clone()).collect())
            .unwrap_or_default()
    };
    assert_eq!(todos(&s, &bad), vec!["one"], "previous todos kept");
    assert_eq!(s.docs.get(&bad).unwrap().todos[0].after, "one");

    s.recover(now);
    PANIC_ON.with(|p| *p.borrow_mut() = None);
    assert_eq!(todos(&s, &good), vec!["one"], "rescanned");
    assert_eq!(todos(&s, &bad), vec!["one"], "previous entry kept");
    assert!(s.docs.get(&good).is_some() && s.docs.get(&bad).is_some());
    assert!(s.scanning, "recover starts a full rescan");
}

#[test]
fn a_stale_walk_is_discarded() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.scan_generation = 1;
    s.scanning = true;
    s.full_rescan(ScanTrigger::Refresh, now);
    let ghost = root.join("ghost.ts");
    s.handle_work(
        walk(
            1,
            s.walked.clone(),
            fixed_outcome(vec![todo_file(ghost.clone(), "old")]),
            Duration::ZERO,
        ),
        Instant::now(),
    );
    assert!(s.scanning, "still waiting for generation 2");
    assert_eq!(afters(&s, &ghost), None);

    s.handle_work(
        walk(
            2,
            s.walked.clone(),
            fixed_outcome(vec![todo_file(ghost.clone(), "new")]),
            Duration::ZERO,
        ),
        Instant::now(),
    );
    assert!(!s.scanning);
    assert_eq!(afters(&s, &ghost), Some(vec!["new".to_string()]));
}

#[test]
fn a_successful_walk_clears_a_walk_error() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let generation = s.scan_generation;
    s.handle_work(
        walk(
            generation,
            s.walked.clone(),
            Err("walk failed".into()),
            Duration::ZERO,
        ),
        Instant::now(),
    );
    assert_eq!(
        s.last_status.as_ref().unwrap().error.as_deref(),
        Some("walk failed")
    );
    s.full_rescan(ScanTrigger::Refresh, now);
    let generation = s.scan_generation;
    s.handle_work(
        walk(
            generation,
            s.walked.clone(),
            fixed_outcome(vec![]),
            Duration::ZERO,
        ),
        Instant::now(),
    );
    assert_eq!(s.last_status.as_ref().unwrap().error, None);
}

#[test]
fn a_batch_handles_each_path_once_and_skips_files_under_rewalked_dirs() {
    let (_t, root) = workspace();
    let fs = Arc::new(RecordingFs::default());
    let (mut s, _rx) = server(&root, json!({}), fs.clone());
    write(&root.join("src/a.ts"), "// TODO edited\n");
    write(&root.join("lib/d.ts"), "// TODO in lib\n");
    write(&root.join("gone.ts"), "// TODO gone\n");
    let gone = todo_file(root.join("gone.ts"), "gone");
    s.index.set_disk(gone.path, gone.todos);
    std::fs::remove_file(root.join("gone.ts")).unwrap();
    events(
        &mut s,
        &[
            (&root.join("src/a.ts"), p::FILE_CHANGED),
            (&root.join("lib/d.ts"), p::FILE_CREATED),
            (&root.join("src/a.ts"), p::FILE_CHANGED),
            (&root.join("lib"), p::FILE_CREATED),
            (&root.join("gone.ts"), p::FILE_CREATED),
            (&root.join("gone.ts"), p::FILE_DELETED),
        ],
    );
    let calls = fs.is_dir_calls.lock().unwrap().clone();
    let count = |p: &Path| calls.iter().filter(|c| c.as_path() == p).count();
    assert_eq!(count(&root.join("src/a.ts")), 1, "deduplicated: {calls:?}");
    assert_eq!(
        count(&root.join("lib/d.ts")),
        0,
        "covered by the rewalk: {calls:?}"
    );
    assert_eq!(count(&root.join("gone.ts")), 0, "last event was a deletion");
    assert_eq!(
        afters(&s, &root.join("src/a.ts")),
        Some(vec!["edited".to_string()])
    );
    assert_eq!(
        afters(&s, &root.join("lib/d.ts")),
        Some(vec!["in lib".to_string()])
    );
    assert_eq!(afters(&s, &root.join("gone.ts")), None);
}

#[test]
fn an_ignore_file_under_a_rewalked_dir_still_rescans() {
    let (_t, root) = workspace();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root.join("lib/x.ts"), "// TODO x\n");
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    assert!(
        s.admission.admits_disk(&root.join("lib/x.ts")),
        "rules cached"
    );
    write(&root.join("lib/.gitignore"), "x.ts\n");
    assert!(
        s.admission.admits_disk(&root.join("lib/x.ts")),
        "still cached"
    );
    events(
        &mut s,
        &[
            (&root.join("lib"), p::FILE_CREATED),
            (&root.join("lib/.gitignore"), p::FILE_CREATED),
        ],
    );
    assert!(
        !s.admission.admits_disk(&root.join("lib/x.ts")),
        "ignore cache cleared"
    );
    assert_eq!(s.scan_generation, 1, "full rescan started");
    assert!(s.scanning);
}

#[test]
fn a_changed_event_on_a_directory_does_not_rewalk_it() {
    let (_t, root) = workspace();
    let fs = Arc::new(RecordingFs::default());
    let (mut s, _rx) = server(&root, json!({}), fs.clone());
    // Written without an event of its own: only a rewalk would find it.
    write(&root.join("src/unseen.ts"), "// TODO unseen\n");
    events(
        &mut s,
        &[
            (&root, p::FILE_CHANGED),
            (&root.join("src"), p::FILE_CHANGED),
        ],
    );
    assert_eq!(afters(&s, &root.join("src/unseen.ts")), None);
    assert_eq!(
        *fs.reads.lock().unwrap(),
        Vec::<PathBuf>::new(),
        "no file read"
    );

    // Control: a Created event on the same directory rewalks it.
    events(&mut s, &[(&root.join("src"), p::FILE_CREATED)]);
    assert_eq!(
        afters(&s, &root.join("src/unseen.ts")),
        Some(vec!["unseen".to_string()])
    );
}

fn open(s: &mut Server, uri: &str, text: &str, now: Instant) {
    s.handle_notification(
        notification(
            method::DID_OPEN,
            json!({ "textDocument": { "uri": uri, "languageId": "typescript", "version": 1, "text": text } }),
        ),
        now,
    );
}

fn open_as(s: &mut Server, uri: &str, language_id: &str, text: &str, now: Instant) {
    s.handle_notification(
        notification(
            method::DID_OPEN,
            json!({ "textDocument": { "uri": uri, "languageId": language_id, "version": 1, "text": text } }),
        ),
        now,
    );
}

/// The `after` of each todo of an open document's last scan.
fn doc_afters(s: &Server, uri: &str) -> Vec<String> {
    let doc = s.docs.get(uri).expect("open document");
    doc.todos.iter().map(|t| t.after.clone()).collect()
}

/// Runs a full rescan to its end.
fn rescan(s: &mut Server) {
    s.full_rescan(ScanTrigger::Refresh, Instant::now());
    let w = next_walk(s);
    s.handle_work(w, Instant::now());
}

fn warnings(s: &Server) -> Vec<String> {
    s.last_status.as_ref().expect("a status").warnings.clone()
}

fn configure(s: &mut Server, settings: Value) {
    s.handle_notification(notification(method::CONFIGURE, settings), Instant::now());
}

/// Paths from the top of the tree to the todos of `uri`.
fn found(s: &mut Server, uri: &str) -> usize {
    let r = s.handle_request(
        Request::new(
            RequestId::from(1),
            method::FIND.to_string(),
            json!({ "uri": uri, "line": null }),
        ),
        Instant::now(),
    );
    r.response_result.unwrap()["paths"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn without_auto_refresh_an_explicit_rescan_still_refreshes_open_documents() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "tree": { "autoRefresh": false, "scanMode": "open files" } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO opened\n", now);
    s.tick(now + VIEW_DELAY);
    assert_eq!(found(&mut s, &uri), 0, "opening does not feed the tree");

    s.handle_notification(notification(method::RESCAN, json!({})), now);
    s.tick(now + VIEW_DELAY);
    assert_eq!(
        found(&mut s, &uri),
        1,
        "the rescan refreshed the open document"
    );
}

#[test]
fn without_auto_refresh_a_watcher_overflow_does_not_rescan() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "tree": { "autoRefresh": false } }),
        Arc::new(NativeFs),
    );
    s.handle_work(Work::Files(None), Instant::now());
    assert_eq!(s.scan_generation, 0);
    assert!(!s.scanning);

    // Control: with auto-refresh on, an overflow rescans the disk and the
    // open documents.
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO opened\n", now);
    s.docs.get_mut(&uri).unwrap().text = "// TODO edited\n".into();
    s.handle_work(Work::Files(None), now);
    assert_eq!(s.scan_generation, 1);
    assert_eq!(s.index.buffer(&uri).unwrap().todos[0].after, "edited");
}

/// The decorations sent for `uri`, as their range keys, oldest first.
fn decorations(rx: &Receiver<Message>, uri: &str) -> Vec<Vec<String>> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Notification(n)
                if n.method == method::DECORATIONS && n.params["uri"] == uri =>
            {
                Some(
                    n.params["ranges"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .cloned()
                        .collect(),
                )
            }
            _ => None,
        })
        .collect()
}

#[test]
fn huge_timer_intervals_do_not_panic() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({
            "general": {
                "automaticGitRefreshInterval": u64::MAX,
                "periodicRefreshInterval": u64::MAX,
            },
            "highlights": { "highlightDelay": u64::MAX },
            "tree": { "scanAtStartup": false },
        }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    s.start(now);
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO opened\n", now);
    s.handle_notification(
        notification(
            method::DID_CHANGE,
            json!({ "textDocument": { "uri": uri, "version": 2 }, "contentChanges": [{ "text": "// TODO two\n" }] }),
        ),
        now,
    );
    // Both timers due now: each re-arms with the huge interval.
    s.git_due = Some(now);
    s.periodic_due = Some(now);
    s.tick(now);
    assert!(s.git_due.is_none() && s.periodic_due.is_none());
}

#[test]
fn a_document_whose_admission_flips_gets_its_decorations_recomputed() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        json!({ "highlights": { "highlightDelay": 0 }, "filtering": { "excludeGlobs": ["src/**"] } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    let uri = file_uri(&root.join("src/open.ts"));
    open(&mut s, &uri, "// TODO opened\n", now);
    s.tick(now);
    assert_eq!(decorations(&rx, &uri), vec![Vec::<String>::new()]);
    assert!(s.index.buffer(&uri).is_none());

    let folders = |added: &Path, removed: &Path| {
        let f = |p: &Path| json!([{ "uri": file_uri(p), "name": "w" }]);
        notification(
            method::DID_CHANGE_WORKSPACE_FOLDERS,
            json!({ "event": { "added": f(added), "removed": f(removed) } }),
        )
    };
    // Under a new folder the relative glob no longer matches.
    s.handle_notification(folders(&root.join("src"), &root), now);
    s.tick(now);
    assert_eq!(decorations(&rx, &uri), vec![vec!["TODO".to_string()]]);
    assert!(s.index.buffer(&uri).is_some());

    // Back under the root it is excluded again: decorations are cleared
    // and it leaves the tree.
    s.handle_notification(folders(&root, &root.join("src")), now);
    s.tick(now);
    assert_eq!(decorations(&rx, &uri), vec![Vec::<String>::new()]);
    assert!(s.index.buffer(&uri).is_none());
}

#[test]
fn decorations_reuse_the_buffer_scan_of_the_same_version() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO opened\n", now);
    s.tick(now);
    assert_eq!(decorations(&rx, &uri), vec![vec!["TODO".to_string()]]);
    // Same version: the decorations come from the stored todos, not a rescan.
    s.docs.get_mut(&uri).unwrap().todos.clear();
    s.decorations_due.insert(uri.clone(), now);
    s.tick(now);
    assert_eq!(decorations(&rx, &uri), vec![Vec::<String>::new()]);
}

#[test]
fn an_unreadable_configuration_is_a_status_warning() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.handle_notification(
        notification(
            method::CONFIGURE,
            json!({ "tree": { "autoRefresh": "yes" } }),
        ),
        now,
    );
    let warnings = s.last_status.as_ref().unwrap().warnings.clone();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("autoRefresh") || w.contains("invalid type")),
        "{warnings:?}"
    );
    assert!(
        s.settings.tree.auto_refresh,
        "the previous configuration stays"
    );

    s.handle_notification(notification(method::CONFIGURE, json!({})), now);
    assert_eq!(
        s.last_status.as_ref().unwrap().warnings,
        Vec::<String>::new()
    );
}

#[test]
fn stop_scan_cancels_the_running_walk() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let flag = s.cancel.clone();
    assert!(!flag.load(Ordering::Relaxed));
    s.handle_notification(notification(method::STOP_SCAN, json!({})), now);
    assert!(
        flag.load(Ordering::Relaxed),
        "the running walk's flag is set"
    );

    // The walk stops early and reports that it was cancelled.
    let generation = s.scan_generation;
    s.handle_work(
        walk(
            generation,
            s.walked.clone(),
            Ok(WalkOutcome {
                files: vec![],
                seen: vec![],
                cancelled: true,
            }),
            Duration::ZERO,
        ),
        now,
    );
    let status = s.last_status.as_ref().unwrap();
    assert!(!status.scanning && status.interrupted);
}

/// The `client/registerCapability` and `client/unregisterCapability`
/// requests sent so far, as (method, watcher base URIs).
fn watcher_requests(rx: &Receiver<Message>) -> Vec<(String, Vec<String>)> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Request(r) => {
                let bases = r.params["registrations"][0]["registerOptions"]["watchers"]
                    .as_array()
                    .map(|w| {
                        w.iter()
                            .map(|w| w["globPattern"]["baseUri"].as_str().unwrap().to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                Some((r.method, bases))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn switching_the_scan_mode_re_registers_watchers() {
    let (_t, root) = workspace();
    let params: InitializeParams = serde_json::from_value(json!({
        "workspaceFolders": [{ "uri": file_uri(&root), "name": "w" }],
        "capabilities": { "workspace": { "didChangeWatchedFiles": { "dynamicRegistration": true } } },
        "initializationOptions": { "protocolVersion": 2, "settings": { "tree": { "scanAtStartup": false } } },
    }))
    .unwrap();
    let (tx, rx) = unbounded();
    let mut s = Server::new(tx, Arc::new(NativeFs), Arc::new(|_| None), &params);
    let now = Instant::now();
    s.start(now);
    let register = |bases: Vec<String>| (method::REGISTER_CAPABILITY.to_string(), bases);
    let unregister = (method::UNREGISTER_CAPABILITY.to_string(), vec![]);
    assert_eq!(watcher_requests(&rx), vec![register(vec![file_uri(&root)])]);

    let mode = |s: &mut Server, mode: &str| {
        s.handle_notification(
            notification(
                method::CONFIGURE,
                json!({ "tree": { "scanAtStartup": false, "scanMode": mode } }),
            ),
            now,
        );
    };
    // Nothing is walked in `open files` mode without a root folder.
    mode(&mut s, "open files");
    assert_eq!(watcher_requests(&rx), vec![unregister.clone()]);
    mode(&mut s, "workspace");
    assert_eq!(watcher_requests(&rx), vec![register(vec![file_uri(&root)])]);
    // `workspace only` walks the same roots: no re-registration.
    mode(&mut s, "workspace only");
    assert_eq!(watcher_requests(&rx), vec![]);
}

/// Methods of the notifications sent so far.
fn sent_methods(rx: &Receiver<Message>) -> Vec<String> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Notification(n) => Some(n.method),
            _ => None,
        })
        .collect()
}

#[test]
fn the_first_status_precedes_the_first_styles_reset() {
    for scan_at_startup in [true, false] {
        let (_t, root) = workspace();
        let (mut s, rx) = server(
            &root,
            json!({ "tree": { "scanAtStartup": scan_at_startup } }),
            Arc::new(NativeFs),
        );
        s.start(Instant::now());
        let methods = sent_methods(&rx);
        let status = methods.iter().position(|m| m == method::STATUS);
        let styles = methods.iter().position(|m| m == method::STYLES);
        assert!(
            status.is_some() && styles.is_some() && status < styles,
            "scanAtStartup {scan_at_startup}: {methods:?}"
        );
    }
}

#[test]
fn an_untitled_document_resolves_its_syntax_by_language_id() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    let text = "# TODO py\n// TODO not python\n";
    open_as(&mut s, "untitled:Untitled-1", "python", text, now);
    assert_eq!(doc_afters(&s, "untitled:Untitled-1"), vec!["py"]);
    open_as(&mut s, "untitled:Untitled-2", "typescript", text, now);
    assert_eq!(doc_afters(&s, "untitled:Untitled-2"), vec!["not python"]);
}

#[test]
fn a_notebook_cell_resolves_by_its_cell_language() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    let uri = "vscode-notebook-cell:/w/nb.ipynb#c1";
    open_as(
        &mut s,
        uri,
        "python",
        "# TODO cell\n// TODO no\n",
        Instant::now(),
    );
    assert_eq!(doc_afters(&s, uri), vec!["cell"]);
}

#[test]
fn an_untitled_document_with_a_path_keeps_its_path_syntax() {
    let (_t, root) = workspace();
    let now = Instant::now();
    let uri = "untitled:/w/new.ts";
    for language_id in ["typescript", "plaintext"] {
        let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
        open_as(&mut s, uri, language_id, "/* TODO x */\n", now);
        assert_eq!(doc_afters(&s, uri), vec!["x"], "{language_id}");
    }
    // An id that resolves wins over the path.
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    open_as(&mut s, uri, "python", "# TODO py\n// TODO no\n", now);
    assert_eq!(doc_afters(&s, uri), vec!["py"]);
}

#[test]
fn an_untitled_markdown_document_keeps_its_list_items() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    for (uri, language_id) in [
        ("untitled:/w/new.mdx", "mdx"),
        ("untitled:/w/new.md", "plaintext"),
        ("untitled:Untitled-1", "markdown"),
    ] {
        open_as(&mut s, uri, language_id, "- [ ] task\n", Instant::now());
        assert_eq!(doc_afters(&s, uri), vec!["task"], "{uri} {language_id}");
    }
}

#[test]
fn navigation_resolves_an_untitled_document_as_its_scan_does() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    let uri = "untitled:Untitled-1";
    open_as(
        &mut s,
        uri,
        "python",
        "# TODO py\n// TODO not python\n# TODO again\n",
        Instant::now(),
    );
    let r = s.handle_request(
        Request::new(
            RequestId::from(1),
            method::NAVIGATE.to_string(),
            json!({
                "uri": uri,
                "positions": [{ "line": 0, "character": 0 }],
                "direction": "next",
            }),
        ),
        Instant::now(),
    );
    let ranges = r.response_result.unwrap()["ranges"].clone();
    assert_eq!(ranges[0]["start"]["line"], 2, "{ranges}");
}

#[test]
fn disk_and_buffer_agree_for_a_custom_language_id() {
    let (_t, root) = workspace();
    let path = root.join("main.bicep");
    let text = "// TODO infra\nTODO = 1\n# TODO hash\n";
    write(&path, text);
    let (mut s, _rx) = server(
        &root,
        json!({
            "regex": { "commentAware": true },
            "languages": { "customPatterns": [{ "languageIds": ["bicep"], "lineComments": ["//"] }] },
            "languageAssociations": {
                "bicep": { "extensions": [".bicep"], "filenames": [], "filenamePatterns": [] },
            },
        }),
        Arc::new(NativeFs),
    );
    rescan(&mut s);
    assert_eq!(afters(&s, &path), Some(vec!["infra".to_string()]));
    // The editor may report any language id for the buffer of a file on disk.
    let uri = file_uri(&path);
    open_as(&mut s, &uri, "plaintext", text, Instant::now());
    assert_eq!(doc_afters(&s, &uri), vec!["infra"]);
    let next = |s: &mut Server| {
        let r = s.handle_request(
            Request::new(
                RequestId::from(1),
                method::NAVIGATE.to_string(),
                json!({
                    "uri": uri,
                    "positions": [{ "line": 1, "character": 0 }],
                    "direction": "next",
                }),
            ),
            Instant::now(),
        );
        r.response_result.unwrap()["ranges"].clone()
    };
    let by_path = next(&mut s);
    // An id with a syntax of its own must not win over the path either:
    // as python the `#` line would be the todo and the `//` line would not.
    open_as(&mut s, &uri, "python", text, Instant::now());
    assert_eq!(doc_afters(&s, &uri), vec!["infra"]);
    assert_eq!(next(&mut s), by_path);
}

#[test]
fn a_bad_custom_entry_is_a_status_warning_and_the_others_apply() {
    let (_t, root) = workspace();
    let path = root.join("x.zz");
    write(&path, "%% TODO kept\n");
    let good = json!({ "extensions": ["zz"], "lineComments": ["%%"] });
    let (mut s, _rx) = server(
        &root,
        json!({
            "regex": { "commentAware": true },
            "languages": { "customPatterns": [{ "extensions": ["a"] }, good] },
        }),
        Arc::new(NativeFs),
    );
    rescan(&mut s);
    let bad = "languages.customPatterns[0]: no lineComments or blockComments".to_string();
    assert!(warnings(&s).contains(&bad), "{:?}", warnings(&s));
    assert_eq!(afters(&s, &path), Some(vec!["kept".to_string()]));

    configure(
        &mut s,
        json!({
            "regex": { "commentAware": true },
            "languages": { "customPatterns": [good] },
        }),
    );
    assert_eq!(warnings(&s), Vec::<String>::new());
}

#[test]
fn syntax_warnings_follow_the_configuration_even_when_the_regex_is_broken() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "languages": { "customPatterns": [{ "extensions": ["a"] }] } }),
        Arc::new(NativeFs),
    );
    s.send_status();
    let about_entry = |s: &Server| -> Vec<String> {
        warnings(s)
            .into_iter()
            .filter(|w| w.starts_with("languages.customPatterns[0]"))
            .collect()
    };
    assert_eq!(
        about_entry(&s),
        vec!["languages.customPatterns[0]: no lineComments or blockComments"]
    );

    configure(
        &mut s,
        json!({ "regex": { "regex": "(" }, "languages": { "customPatterns": [] } }),
    );
    assert!(s.last_status.as_ref().unwrap().error.is_some());
    assert_eq!(about_entry(&s), Vec::<String>::new());

    configure(
        &mut s,
        json!({
            "regex": { "regex": "(" },
            "languages": { "customPatterns": [{ "lineComments": ["#"] }] },
        }),
    );
    assert!(s.last_status.as_ref().unwrap().error.is_some());
    assert_eq!(
        about_entry(&s),
        vec!["languages.customPatterns[0]: no languageIds, extensions, filenames or filenameGlobs"]
    );
}

#[test]
fn the_ignored_comment_aware_flag_is_set_once_per_change() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true } }),
        Arc::new(NativeFs),
    );
    assert!(!s.comment_aware_ignored);

    // This is the configure that logs the line.
    configure(
        &mut s,
        json!({ "regex": { "commentAware": true, "regex": "($TAGS)" } }),
    );
    assert!(s.comment_aware_ignored);

    // A workspace-folder change rebuilds the scan state again; the flag
    // being already set, nothing is logged.
    let other = tempfile::tempdir().unwrap();
    let added = dunce::canonicalize(other.path()).unwrap();
    s.handle_notification(
        notification(
            method::DID_CHANGE_WORKSPACE_FOLDERS,
            json!({ "event": {
                "added": [{ "uri": file_uri(&added), "name": "w2" }],
                "removed": [],
            } }),
        ),
        Instant::now(),
    );
    assert!(s.comment_aware_ignored);

    configure(&mut s, json!({ "regex": { "commentAware": true } }));
    assert!(!s.comment_aware_ignored);
}

#[test]
fn a_server_started_with_an_ignored_comment_aware_flag_has_it_set() {
    let (_t, root) = workspace();
    let (s, _rx) = server(
        &root,
        json!({ "regex": { "commentAware": true, "regex": "($TAGS)" } }),
        Arc::new(NativeFs),
    );
    assert!(s.comment_aware_ignored);
}

// ---- Problems panel ----

/// The params of every `textDocument/publishDiagnostics` sent so far, oldest
/// first. Drains the channel.
fn published_raw(rx: &Receiver<Message>) -> Vec<Value> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Notification(n) if n.method == method::PUBLISH_DIAGNOSTICS => Some(n.params),
            _ => None,
        })
        .collect()
}

/// `(uri, version, messages)` of each publish.
fn summary(raw: &[Value]) -> Vec<(String, Option<i64>, Vec<String>)> {
    raw.iter()
        .map(|p| {
            let messages = p["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["message"].as_str().unwrap().to_string())
                .collect();
            (
                p["uri"].as_str().unwrap().to_string(),
                p.get("version").map(|v| v.as_i64().unwrap()),
                messages,
            )
        })
        .collect()
}

fn published(rx: &Receiver<Message>) -> Vec<(String, Option<i64>, Vec<String>)> {
    summary(&published_raw(rx))
}

/// One expected entry of `published`.
fn publish_of(
    uri: &str,
    version: Option<i64>,
    messages: &[&str],
) -> (String, Option<i64>, Vec<String>) {
    (
        uri.to_string(),
        version,
        messages.iter().map(|m| m.to_string()).collect(),
    )
}

fn configure_at(s: &mut Server, settings: Value, now: Instant) {
    s.handle_notification(notification(method::CONFIGURE, settings), now);
}

/// Replaces the whole text of an open document.
fn change(s: &mut Server, uri: &str, version: i32, text: &str, now: Instant) {
    s.handle_notification(
        notification(
            method::DID_CHANGE,
            json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": [{ "text": text }] }),
        ),
        now,
    );
}

/// Settings with the `open files` scope and no highlight delay.
fn problems_open_files() -> Value {
    json!({ "general": { "problems": "open files" }, "highlights": { "highlightDelay": 0 } })
}

#[test]
fn with_problems_off_nothing_is_published() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    open(
        &mut s,
        &file_uri(&root.join("open.ts")),
        "// TODO one\n",
        now,
    );
    s.tick(now);
    assert_eq!(published(&rx), vec![]);
    assert!(s.problems.is_empty());
}

#[test]
fn opening_a_document_publishes_its_diagnostics_with_its_version() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO one\n// FIXME two\n", now);
    s.tick(now);
    let raw = published_raw(&rx);
    assert_eq!(
        summary(&raw),
        vec![publish_of(&uri, Some(1), &["one", "two"])]
    );
    let first = &raw[0]["diagnostics"][0];
    assert_eq!(first["severity"], 3);
    assert_eq!(first["source"], "Clippings");
    assert_eq!(first["code"], "TODO");
    assert_eq!(
        first["range"],
        json!({ "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 7 } })
    );
    assert!(s.problems[&uri].from_document);
}

#[test]
fn an_edit_that_leaves_the_todos_alone_publishes_nothing() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO one\n// FIXME two\n", now);
    s.tick(now);
    assert_eq!(published(&rx).len(), 1);

    change(
        &mut s,
        &uri,
        2,
        "// TODO one\n// FIXME two\nlet x = 1;\n",
        now,
    );
    s.tick(now);
    assert_eq!(published(&rx), vec![]);

    change(&mut s, &uri, 3, "// TODO three\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(3), &["three"])]);

    change(&mut s, &uri, 4, "let x;\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(4), &[])]);
    assert!(!s.problems.contains_key(&uri));

    change(&mut s, &uri, 5, "let y;\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![], "already cleared");
}

#[test]
fn diagnostics_do_not_depend_on_highlights_enabled() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["highlights"]["enabled"] = json!(false);
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO one\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(1), &["one"])]);
}

#[test]
fn a_document_that_is_not_admitted_gets_no_diagnostics() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["filtering"] = json!({ "excludeGlobs": ["src/**"] });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("src/open.ts"));
    open(&mut s, &uri, "// TODO one\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![]);
}

#[test]
fn a_document_that_is_no_longer_admitted_loses_its_diagnostics() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("src/open.ts"));
    open(&mut s, &uri, "// TODO one\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(1), &["one"])]);

    let mut settings = problems_open_files();
    settings["filtering"] = json!({ "excludeGlobs": ["src/**"] });
    configure_at(&mut s, settings, now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(1), &[])]);
    assert!(s.problems.is_empty());
}

#[test]
fn turning_problems_on_publishes_for_documents_already_open() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO one\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![]);

    configure_at(&mut s, problems_open_files(), now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&uri, Some(1), &["one"])]);
}

#[test]
fn a_panicking_document_keeps_its_diagnostics() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    let now = Instant::now();
    let bad = file_uri(&root.join("bad.ts"));
    open(&mut s, &bad, "// TODO one\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&bad, Some(1), &["one"])]);
    let before = s.problems[&bad];

    PANIC_ON.with(|p| *p.borrow_mut() = Some(bad.clone()));
    change(&mut s, &bad, 2, "// TODO two\n", now);
    s.tick(now + BUFFER_DELAY);
    PANIC_ON.with(|p| *p.borrow_mut() = None);
    assert_eq!(published(&rx), vec![]);
    assert_eq!(s.problems[&bad], before);
}

#[test]
fn an_invalid_problem_severity_is_a_status_warning() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["highlights"]["customHighlight"] = json!({ "TODO": { "problemSeverity": "fatal" } });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    s.send_status();
    let warnings = s.last_status.as_ref().unwrap().warnings.clone();
    let expected = "Invalid problem severity: customHighlight.TODO.problemSeverity (fatal)";
    assert!(warnings.iter().any(|w| w == expected), "{warnings:?}");

    let now = Instant::now();
    open(
        &mut s,
        &file_uri(&root.join("open.ts")),
        "// TODO one\n",
        now,
    );
    s.tick(now);
    assert_eq!(published_raw(&rx)[0]["diagnostics"][0]["severity"], 3);
}

#[test]
fn diagnostics_follow_edits_without_auto_refresh() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["tree"] = json!({ "autoRefresh": false });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO one\n", now);
    s.tick(now);
    change(&mut s, &uri, 2, "// TODO two\n", now);
    s.tick(now);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&uri, Some(1), &["one"]),
            publish_of(&uri, Some(2), &["two"]),
        ]
    );
    assert!(s.index.buffer(&uri).is_none(), "the buffer feeds no index");
}

#[test]
fn current_file_mode_lists_every_open_document() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["tree"] = json!({ "scanMode": "current file" });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    let first = file_uri(&root.join("open.ts"));
    let second = file_uri(&root.join("other.ts"));
    open(&mut s, &first, "// TODO one\n", now);
    open(&mut s, &second, "// FIXME two\n", now);
    s.tick(now);
    let mut got = published(&rx);
    got.sort();
    assert_eq!(
        got,
        vec![
            publish_of(&first, Some(1), &["one"]),
            publish_of(&second, Some(1), &["two"]),
        ]
    );
}

/// Settings with the `workspace` scope and no highlight delay.
fn problems_workspace() -> Value {
    json!({ "general": { "problems": "workspace" }, "highlights": { "highlightDelay": 0 } })
}

/// Runs every coalescing timer.
fn settle(s: &mut Server) {
    s.tick(Instant::now() + Duration::from_secs(1));
}

/// Walks the workspace, applies the result and runs the timers.
fn walked(s: &mut Server) {
    s.full_rescan(ScanTrigger::Refresh, Instant::now());
    let w = next_walk(s);
    s.handle_work(w, Instant::now());
    settle(s);
}

fn close(s: &mut Server, uri: &str) {
    s.handle_notification(
        notification(method::DID_CLOSE, json!({ "textDocument": { "uri": uri } })),
        Instant::now(),
    );
}

/// A file with `n` TODOs followed by `muted` FIXMEs.
fn many(path: PathBuf, n: usize, muted: usize) -> FileResult {
    let text = "// TODO item\n".repeat(n) + &"// FIXME item\n".repeat(muted);
    let pattern = pattern::build(&crate::config::CoreConfig::default()).unwrap();
    FileResult {
        todos: scan_text(&pattern, text.as_bytes(), &path.to_string_lossy(), None),
        path,
    }
}

/// The URI of a cell of the notebook at `path`.
fn cell_uri(path: &Path, cell: &str) -> String {
    let notebook = file_uri(path).replacen("file://", "vscode-notebook-cell:", 1);
    format!("{notebook}#{cell}")
}

/// A walked workspace in `workspace` scope with the channel drained, and the
/// URIs of `b.ts` and `src/a.ts`.
fn walked_workspace(root: &Path, settings: Value) -> (Server, Receiver<Message>, String, String) {
    let (mut s, rx) = server(root, settings, Arc::new(NativeFs));
    walked(&mut s);
    published(&rx);
    let (b, a) = (
        file_uri(&root.join("b.ts")),
        file_uri(&root.join("src/a.ts")),
    );
    (s, rx, b, a)
}

#[test]
fn a_walk_publishes_per_file_and_a_repeat_walk_publishes_nothing() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_workspace(), Arc::new(NativeFs));
    walked(&mut s);
    let b = file_uri(&root.join("b.ts"));
    let a = file_uri(&root.join("src/a.ts"));
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&b, None, &["beta"]),
            publish_of(&a, None, &["alpha"]),
        ]
    );
    assert!(!s.problems[&b].from_document && !s.problems[&a].from_document);

    walked(&mut s);
    assert_eq!(published(&rx), vec![]);
}

#[test]
fn open_files_scope_ignores_the_index() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    walked(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(s.problems.is_empty());
}

#[test]
fn closing_a_document_clears_it_in_open_files_scope() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_open_files(), Arc::new(NativeFs));
    let now = Instant::now();
    let b = file_uri(&root.join("b.ts"));
    open(&mut s, &b, "// FIXME edited\n", now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(&b, Some(1), &["edited"])]);
    close(&mut s, &b);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, None, &[])]);
    assert!(s.problems.is_empty());
}

#[test]
fn closing_a_document_hands_over_to_the_disk_result_in_workspace_scope() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let now = Instant::now();
    open(&mut s, &b, "// FIXME edited\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, Some(1), &["edited"])]);

    close(&mut s, &b);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![publish_of(&b, None, &["beta"])],
        "one replacing message"
    );
    assert!(!s.problems[&b].from_document);
}

#[test]
fn opening_a_file_already_listed_from_disk_keeps_one_entry() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let now = Instant::now();
    open(&mut s, &b, "// FIXME beta\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(s.problems[&b].from_document);
    assert_eq!(s.problems.len(), 2);

    // Closing it unchanged hands it back without a message.
    close(&mut s, &b);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(!s.problems[&b].from_document);
}

#[test]
fn an_unsaved_buffer_without_todos_keeps_the_disk_result_out() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let now = Instant::now();
    open(&mut s, &b, "let x;\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, Some(1), &[])]);
    assert!(!s.problems.contains_key(&b));
}

#[test]
fn two_documents_on_one_path_keep_the_disk_result_out_until_both_close() {
    let (_t, root) = workspace();
    let nb = root.join("nb.ipynb");
    write(&nb, "// TODO on disk\n");
    let (mut s, rx, _, _) = walked_workspace(&root, problems_workspace());
    let nb_uri = file_uri(&nb);
    assert!(s.problems.contains_key(&nb_uri));
    let (c1, c2) = (cell_uri(&nb, "c1"), cell_uri(&nb, "c2"));
    let now = Instant::now();
    open(&mut s, &c1, "# TODO in c1\n", now);
    open(&mut s, &c2, "# TODO in c2\n", now);
    s.tick(now);
    settle(&mut s);
    published(&rx);
    assert!(!s.problems.contains_key(&nb_uri));

    close(&mut s, &c1);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&c1, None, &[])]);
    assert!(!s.problems.contains_key(&nb_uri));

    close(&mut s, &c2);
    settle(&mut s);
    let mut got = published(&rx);
    got.sort();
    assert_eq!(
        got,
        vec![
            publish_of(&nb_uri, None, &["on disk"]),
            publish_of(&c2, None, &[]),
        ]
    );
}

/// With auto-refresh off, opening a document does not touch the index, so the
/// view is not rebuilt; the disk result must leave all the same.
#[test]
fn opening_a_notebook_without_auto_refresh_takes_its_disk_result_out() {
    let (_t, root) = workspace();
    let nb = root.join("nb.ipynb");
    write(&nb, "// TODO on disk\n");
    let mut settings = problems_workspace();
    settings["tree"] = json!({ "autoRefresh": false });
    let (mut s, rx, _, _) = walked_workspace(&root, settings);
    let nb_uri = file_uri(&nb);
    assert!(s.problems.contains_key(&nb_uri));
    let c1 = cell_uri(&nb, "c1");
    let now = Instant::now();
    open(&mut s, &c1, "# TODO in c1\n", now);
    s.tick(now);
    assert!(s.problems_due.is_some());
    assert_eq!(s.next_deadline(), s.problems_due, "the loop wakes for it");
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&c1, Some(1), &["in c1"]),
            publish_of(&nb_uri, None, &[]),
        ]
    );
}

#[test]
fn a_deleted_file_is_cleared() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let b_path = root.join("b.ts");
    std::fs::remove_file(&b_path).unwrap();
    events(&mut s, &[(&b_path, p::FILE_DELETED)]);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, None, &[])]);
    assert_eq!(s.problems.len(), 1);
}

#[test]
fn a_severity_change_republishes_unopened_files_without_a_rescan() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let generation = s.scan_generation;
    let with_severity = |severity: &str| {
        let mut settings = problems_workspace();
        settings["highlights"]["customHighlight"] =
            json!({ "FIXME": { "problemSeverity": severity } });
        settings
    };
    configure_at(&mut s, with_severity("none"), Instant::now());
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, None, &[])]);

    configure_at(&mut s, with_severity("error"), Instant::now());
    settle(&mut s);
    let raw = published_raw(&rx);
    assert_eq!(summary(&raw), vec![publish_of(&b, None, &["beta"])]);
    assert_eq!(raw[0]["diagnostics"][0]["severity"], 1);
    assert_eq!(s.scan_generation, generation);
}

#[test]
fn switching_to_none_clears_everything_and_stops_the_timer() {
    let (_t, root) = workspace();
    let (mut s, rx, b, a) = walked_workspace(&root, problems_workspace());
    let now = Instant::now();
    let untitled = "untitled:Untitled-1";
    open(&mut s, untitled, "// TODO loose\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![publish_of(untitled, Some(1), &["loose"])]
    );

    configure_at(
        &mut s,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Instant::now(),
    );
    settle(&mut s);
    let mut got = published(&rx);
    got.sort();
    assert_eq!(
        got,
        vec![
            publish_of(&b, None, &[]),
            publish_of(&a, None, &[]),
            publish_of(untitled, None, &[]),
        ]
    );
    assert!(s.problems.is_empty());
    s.schedule_view(now, false);
    assert_eq!(s.problems_due, None);
}

/// The warnings of every `clippings/status` in `messages`.
fn status_warnings(messages: &[Message]) -> Vec<Vec<String>> {
    messages
        .iter()
        .filter_map(|m| match m {
            Message::Notification(n) if n.method == method::STATUS => {
                Some(serde_json::from_value(n.params["warnings"].clone()).unwrap())
            }
            _ => None,
        })
        .collect()
}

/// `(uri, number of diagnostics)` of every publish in `messages`.
fn published_counts(messages: &[Message]) -> Vec<(String, usize)> {
    messages
        .iter()
        .filter_map(|m| match m {
            Message::Notification(n) if n.method == method::PUBLISH_DIAGNOSTICS => Some((
                n.params["uri"].as_str().unwrap().to_string(),
                n.params["diagnostics"].as_array().unwrap().len(),
            )),
            _ => None,
        })
        .collect()
}

const CAP_WARNING: &str = "Problems panel: showing only the first 5000 todos in unopened files";

#[test]
fn the_cap_cuts_in_path_order_and_raises_the_warning() {
    let (_t, root) = workspace();
    let mut settings = problems_workspace();
    settings["highlights"]["customHighlight"] = json!({ "FIXME": { "problemSeverity": "none" } });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    let path = |name: &str| root.join(name);
    let uri = |name: &str| file_uri(&path(name));
    // Were the muted FIXMEs counted, b.ts would not fit.
    for (name, n, muted) in [
        ("a.ts", 3000, 600),
        ("b.ts", 1500, 0),
        ("c.ts", 1000, 0),
        ("d.ts", 10, 0),
    ] {
        s.index
            .set_disk(path(name), many(path(name), n, muted).todos);
    }
    open(&mut s, &uri("open.ts"), &"// TODO open\n".repeat(10), now);
    s.tick(now);
    let first: Vec<Message> = rx.try_iter().collect();
    assert_eq!(published_counts(&first), vec![(uri("open.ts"), 10)]);

    s.schedule_view(now, false);
    settle(&mut s);
    let cut: Vec<Message> = rx.try_iter().collect();
    assert_eq!(
        published_counts(&cut),
        vec![(uri("a.ts"), 3000), (uri("b.ts"), 1500)]
    );
    assert!(s.problems_capped);
    let warnings = s.last_status.as_ref().unwrap().warnings.clone();
    assert_eq!(warnings, vec![CAP_WARNING.to_string()]);

    // A different amount over the cap: the same warning, so no new toast.
    s.index.set_disk(path("c.ts"), vec![]);
    s.index
        .set_disk(path("b.ts"), many(path("b.ts"), 2000, 0).todos);
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    let still: Vec<Message> = rx.try_iter().collect();
    assert_eq!(published_counts(&still), vec![(uri("b.ts"), 2000)]);
    assert!(s.problems_capped);
    assert_eq!(s.last_status.as_ref().unwrap().warnings, warnings);
    assert!(status_warnings(&still).iter().all(|w| *w == warnings));

    // Exactly 5000 fit.
    s.index.set_disk(path("d.ts"), vec![]);
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(!s.problems_capped);
    assert!(s.last_status.as_ref().unwrap().warnings.is_empty());
}

/// Nothing is published when the first file alone passes the cap, so only
/// the flag is left to say that the warning must go.
#[test]
fn switching_to_none_drops_the_cap_warning_when_nothing_was_published() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(&root, problems_workspace(), Arc::new(NativeFs));
    let big = root.join("a.ts");
    s.index
        .set_disk(big.clone(), many(big, WORKSPACE_CAP + 1, 0).todos);
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(s.problems_capped);

    configure_at(
        &mut s,
        json!({ "highlights": { "highlightDelay": 0 } }),
        Instant::now(),
    );
    settle(&mut s);
    assert!(!s.problems_capped);
    assert!(s.last_status.as_ref().unwrap().warnings.is_empty());
}

#[test]
fn recover_holds_unopened_files_until_the_walk_lands() {
    let (_t, root) = workspace();
    let (mut s, rx, _, _) = walked_workspace(&root, problems_workspace());
    let before = s.problems.clone();
    assert_eq!(before.len(), 2);
    s.recover(Instant::now());
    assert!(s.problems_due.is_some() && s.problems_hold);
    settle(&mut s);
    assert_eq!(published(&rx), vec![], "the index is still empty");
    assert_eq!(s.problems, before);

    let w = next_walk(&s);
    s.handle_work(w, Instant::now());
    assert!(!s.problems_hold);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert_eq!(s.problems, before);

    let (mut off, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    off.recover(Instant::now());
    assert_eq!(off.problems_due, None);
}

#[test]
fn a_document_that_is_not_admitted_leaves_the_disk_entry() {
    let (_t, root) = workspace();
    let mut settings = problems_workspace();
    settings["general"]["schemes"] = json!(["untitled"]);
    let (mut s, rx, b, _) = walked_workspace(&root, settings);
    let now = Instant::now();
    open(&mut s, &b, "// FIXME edited\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(!s.problems[&b].from_document);
}

#[test]
fn a_panicking_problems_pass_keeps_the_recorded_state() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let before = s.problems.clone();
    s.index.set_disk(root.join("b.ts"), vec![]);
    PANIC_ON.with(|p| *p.borrow_mut() = Some("problems pass".into()));
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    PANIC_ON.with(|p| *p.borrow_mut() = None);
    assert_eq!(published(&rx), vec![]);
    assert_eq!(s.problems, before);

    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, None, &[])]);
    assert_eq!(s.problems.len(), 1);
}

/// VS Code keys its diagnostics by a URI whose path case is ignored on
/// macOS and Windows, so clearing the old spelling also drops the new one's
/// list: the new one has to be sent last.
#[test]
fn a_rename_that_only_changes_case_fills_the_new_uri_last() {
    let (_t, root) = workspace();
    let (mut s, rx, _, _) = walked_workspace(&root, problems_workspace());
    let (lower, upper) = (root.join("case.ts"), root.join("Case.ts"));
    let todos = todo_file(lower.clone(), "same").todos;
    s.index.set_disk(lower.clone(), todos.clone());
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![publish_of(&file_uri(&lower), None, &["same"])]
    );

    s.index.remove_disk(&lower);
    s.index.set_disk(upper.clone(), todos);
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&file_uri(&lower), None, &[]),
            publish_of(&file_uri(&upper), None, &["same"]),
        ]
    );
}

/// With auto-refresh off, closing a document does not rescan its path, so
/// the disk entry under the other spelling is left unchanged.
#[test]
fn closing_a_document_spelled_in_another_case_resends_the_disk_list() {
    let (_t, root) = workspace();
    let mut settings = problems_workspace();
    settings["tree"] = json!({ "autoRefresh": false });
    let (mut s, rx, b, _) = walked_workspace(&root, settings);
    let upper = file_uri(&root.join("B.ts"));
    let now = Instant::now();
    open(&mut s, &upper, "// FIXME edited\n", now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![publish_of(&upper, Some(1), &["edited"])]
    );

    close(&mut s, &upper);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&upper, None, &[]),
            publish_of(&b, None, &["beta"]),
        ]
    );
    s.schedule_view(Instant::now(), false);
    settle(&mut s);
    assert_eq!(published(&rx), vec![], "sent once");
}

#[test]
fn a_disk_list_wiped_during_a_recovery_is_resent_when_the_walk_lands() {
    let (_t, root) = workspace();
    let mut settings = problems_workspace();
    settings["tree"] = json!({ "autoRefresh": false });
    let (mut s, rx, b, _) = walked_workspace(&root, settings);
    let upper = file_uri(&root.join("B.ts"));
    let now = Instant::now();
    open(&mut s, &upper, "// FIXME edited\n", now);
    s.tick(now);
    s.recover(now);
    // Recovery indexed the buffer; without it, closing rescans no file.
    s.index.remove_buffer(&upper);
    close(&mut s, &upper);
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&upper, Some(1), &["edited"]),
            publish_of(&upper, None, &[]),
        ]
    );

    let w = next_walk(&s);
    s.handle_work(w, Instant::now());
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(&b, None, &["beta"])]);
}

#[test]
fn clearing_a_uri_resends_the_open_document_spelled_in_another_case() {
    let (_t, root) = workspace();
    let (mut s, rx, b, _) = walked_workspace(&root, problems_workspace());
    let upper = file_uri(&root.join("B.ts"));
    let now = Instant::now();
    open(&mut s, &upper, "// FIXME edited\n", now);
    s.tick(now);
    s.index.remove_disk(&root.join("b.ts"));
    settle(&mut s);
    assert!(s.decorations_due.contains_key(&upper));
    settle(&mut s);
    assert_eq!(
        published(&rx),
        vec![
            publish_of(&upper, Some(1), &["edited"]),
            publish_of(&b, None, &[]),
            publish_of(&upper, Some(1), &["edited"]),
        ]
    );
    assert!(s.problems[&upper].from_document);
}

/// The index keeps the results of a folder that left the workspace, so only
/// the pass's check against the walked roots clears them.
#[test]
fn removing_a_workspace_folder_clears_its_unopened_files() {
    let (_t, root) = workspace();
    let (mut s, rx, b, a) = walked_workspace(&root, problems_workspace());
    s.handle_notification(
        notification(
            method::DID_CHANGE_WORKSPACE_FOLDERS,
            json!({ "event": { "added": [], "removed": [{ "uri": file_uri(&root), "name": "w" }] } }),
        ),
        Instant::now(),
    );
    settle(&mut s);
    assert!(s.index.disk(&root.join("b.ts")).is_some());
    assert_eq!(
        published(&rx),
        vec![publish_of(&b, None, &[]), publish_of(&a, None, &[])]
    );
    assert!(s.problems.is_empty());
}

#[test]
fn leaving_the_workspace_scope_during_a_recovery_clears_unopened_files() {
    let (_t, root) = workspace();
    let (mut s, rx, b, a) = walked_workspace(&root, problems_workspace());
    s.recover(Instant::now());
    configure_at(&mut s, problems_open_files(), Instant::now());
    settle(&mut s);
    assert!(s.problems_hold, "the walk has not landed");
    assert_eq!(
        published(&rx),
        vec![publish_of(&b, None, &[]), publish_of(&a, None, &[])]
    );
    assert!(s.problems.is_empty());
}

// ---- Problems panel with comment-aware detection ----

/// `settings` with `regex.commentAware` on.
fn comment_aware(mut settings: Value) -> Value {
    settings["regex"] = json!({ "commentAware": true });
    settings
}

#[test]
fn toggling_comment_aware_republishes_open_and_unopened_files() {
    let (_t, root) = workspace();
    let text = "TODO = 1\n// FIXME real\n";
    write(&root.join("c.ts"), text);
    let (mut s, rx, _, _) = walked_workspace(&root, problems_workspace());
    let c = file_uri(&root.join("c.ts"));
    let d = file_uri(&root.join("d.ts"));
    let now = Instant::now();
    open(&mut s, &d, text, now);
    s.tick(now);
    assert_eq!(
        published(&rx),
        vec![publish_of(&d, Some(1), &["= 1", "real"])]
    );

    for (settings, messages) in [
        (comment_aware(problems_workspace()), &["real"][..]),
        (problems_workspace(), &["= 1", "real"][..]),
    ] {
        configure(&mut s, settings);
        let w = next_walk(&s);
        s.handle_work(w, Instant::now());
        settle(&mut s);
        let mut sent = published(&rx);
        sent.sort();
        assert_eq!(
            sent,
            vec![
                publish_of(&c, None, messages),
                publish_of(&d, Some(1), messages),
            ],
            "one message for each file whose todos changed"
        );
    }
}

#[test]
fn an_untitled_document_is_listed_by_its_language() {
    let (_t, root) = workspace();
    let (mut s, rx) = server(
        &root,
        comment_aware(problems_open_files()),
        Arc::new(NativeFs),
    );
    let uri = "untitled:Untitled-1";
    let text = "# TODO py\n// TODO ts\n";
    let now = Instant::now();
    open_as(&mut s, uri, "python", text, now);
    s.tick(now);
    assert_eq!(published(&rx), vec![publish_of(uri, Some(1), &["py"])]);

    // The editor changes a document's language by closing and reopening it.
    close(&mut s, uri);
    open_as(&mut s, uri, "typescript", text, Instant::now());
    settle(&mut s);
    assert_eq!(published(&rx), vec![publish_of(uri, Some(1), &["ts"])]);
    assert!(s.problems[uri].from_document);
}

/// The buffer of a file is scanned by its path, as the walk scans the file, so
/// opening it sends nothing even when the editor reports another language.
#[test]
fn opening_a_listed_file_under_another_language_publishes_nothing() {
    let (_t, root) = workspace();
    let text = "// TODO infra\nTODO = 1\n# TODO hash\n";
    write(&root.join("main.bicep"), text);
    let mut settings = comment_aware(problems_workspace());
    settings["languages"] =
        json!({ "customPatterns": [{ "extensions": ["bicep"], "lineComments": ["//"] }] });
    let (mut s, rx) = server(&root, settings, Arc::new(NativeFs));
    walked(&mut s);
    let uri = file_uri(&root.join("main.bicep"));
    assert!(published(&rx).contains(&publish_of(&uri, None, &["infra"])));

    let now = Instant::now();
    open_as(&mut s, &uri, "python", text, now);
    s.tick(now);
    settle(&mut s);
    assert_eq!(published(&rx), vec![]);
    assert!(s.problems[&uri].from_document);
}

#[test]
fn severity_and_syntax_warnings_are_both_reported() {
    let (_t, root) = workspace();
    let mut settings = problems_open_files();
    settings["highlights"]["defaultHighlight"] = json!({ "problemSeverity": "fatal" });
    settings["languages"] = json!({ "customPatterns": [{ "extensions": ["a"] }] });
    let (mut s, _rx) = server(&root, settings, Arc::new(NativeFs));
    s.send_status();
    let warnings = warnings(&s);
    for expected in [
        "Invalid problem severity: defaultHighlight.problemSeverity (fatal)",
        "languages.customPatterns[0]: no lineComments or blockComments",
    ] {
        assert!(warnings.iter().any(|w| w == expected), "{warnings:?}");
    }
}

#[test]
fn each_trigger_is_recorded() {
    let (_t, root) = workspace();
    let now = Instant::now();
    let trigger = |settings: Value, act: &dyn Fn(&mut Server)| {
        let (mut s, _rx) = server(&root, settings, Arc::new(NativeFs));
        act(&mut s);
        s.current_scan.as_ref().map(|c| c.trigger)
    };
    let notify = |method: &'static str, params: Value| {
        trigger(json!({}), &move |s| {
            s.handle_notification(notification(method, params.clone()), now)
        })
    };

    assert_eq!(
        trigger(json!({}), &|s| s.start(now)),
        Some(ScanTrigger::Startup)
    );
    assert_eq!(
        notify(method::RESCAN, json!({})),
        Some(ScanTrigger::Refresh)
    );
    assert_eq!(
        notify(
            method::CONFIGURE,
            json!({ "regex": { "regex": "($TAGS)" } })
        ),
        Some(ScanTrigger::Configuration)
    );
    let added = json!([{ "uri": file_uri(&root.join("src")), "name": "src" }]);
    assert_eq!(
        notify(
            method::DID_CHANGE_WORKSPACE_FOLDERS,
            json!({ "event": { "added": added, "removed": [] } })
        ),
        Some(ScanTrigger::WorkspaceFolders)
    );
    assert_eq!(
        trigger(json!({}), &|s| events(
            s,
            &[(&root.join(".gitignore"), p::FILE_CHANGED)]
        )),
        Some(ScanTrigger::IgnoreFile)
    );
    assert_eq!(
        trigger(json!({}), &|s| {
            s.git_heads.insert(root.clone(), "a".into());
            let work = Work::Git {
                folder: root.clone(),
                head: Some("b".into()),
            };
            s.handle_work(work, now);
        }),
        Some(ScanTrigger::Git)
    );
    assert_eq!(
        trigger(
            json!({ "general": { "periodicRefreshInterval": 1 } }),
            &|s| {
                s.start(now);
                s.tick(now + Duration::from_secs(60));
            }
        ),
        Some(ScanTrigger::Periodic)
    );
    assert_eq!(
        trigger(json!({}), &|s| s.handle_work(Work::Files(None), now)),
        Some(ScanTrigger::WatcherFailure)
    );
    assert_eq!(
        trigger(json!({}), &|s| s.recover(now)),
        Some(ScanTrigger::Recovery)
    );
}

#[test]
fn the_finished_record_counts_come_from_the_outcome() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let generation = s.scan_generation;
    // The real walk has ended, so its counters are final. Force them and the
    // outcome apart: the record follows the outcome.
    let _ = next_walk(&s);
    for _ in 0..5 {
        s.progress.file_scanned(0);
    }
    let files = vec![
        todo_file(root.join("src/a.ts"), "alpha"),
        todo_file(root.join("b.ts"), "beta"),
    ];
    s.handle_work(
        walk(
            generation,
            s.walked.clone(),
            fixed_outcome(files),
            Duration::from_millis(43),
        ),
        now + Duration::from_millis(250),
    );
    let last = s.last_scan.clone().unwrap();
    assert_eq!(
        (last.generation, last.trigger, last.outcome),
        (
            generation,
            ScanTrigger::Refresh,
            Some(ScanOutcome::Completed)
        )
    );
    assert_eq!(
        (
            last.duration_ms,
            last.files_scanned,
            last.files_with_todos,
            last.todos
        ),
        (250, 2, 2, 2)
    );
    assert_eq!((last.files_skipped, last.error_count), (0, 0));
    assert_eq!(last.started_at.len(), 20);
    assert!(s.current_scan.is_none());
    assert_eq!((s.completed_scans, s.last_walk_ms), (1, Some(43)));
}

#[test]
fn cancelled_and_failed_scans_are_recorded() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let _ = next_walk(&s);
    let cancelled = WalkOutcome {
        files: vec![],
        seen: vec![],
        cancelled: true,
    };
    s.handle_work(
        walk(
            s.scan_generation,
            s.walked.clone(),
            Ok(cancelled),
            Duration::ZERO,
        ),
        now,
    );
    let last = s.last_scan.clone().unwrap();
    assert_eq!(last.outcome, Some(ScanOutcome::Cancelled));
    assert_eq!(s.completed_scans, 0);

    s.full_rescan(ScanTrigger::Refresh, now);
    let _ = next_walk(&s);
    s.handle_work(
        walk(
            s.scan_generation,
            s.walked.clone(),
            Err("scan panicked".into()),
            Duration::ZERO,
        ),
        now,
    );
    let last = s.last_scan.clone().unwrap();
    assert_eq!(last.outcome, Some(ScanOutcome::Failed));
    assert_eq!(
        (last.files_scanned, last.files_with_todos, last.todos),
        (2, 2, 2),
        "from the counters: a failed walk has no outcome to count"
    );
    assert_eq!(s.completed_scans, 0);
    let e = s.errors.entries().pop().unwrap();
    assert_eq!(
        (e.source, e.path, e.message.as_str()),
        (ErrorSource::Scan, None, "scan panicked")
    );
}

#[test]
fn a_superseding_scan_records_superseded() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let old = s.scan_generation;
    s.progress.issue(ErrorSource::Read, None, "denied".into());
    s.full_rescan(ScanTrigger::Configuration, now + Duration::from_millis(30));
    let last = s.last_scan.clone().unwrap();
    assert_eq!(
        (last.generation, last.outcome, last.duration_ms),
        (old, Some(ScanOutcome::Superseded), 30)
    );
    assert_eq!(last.error_count, 1, "the old scan's counters");
    assert_eq!(s.errors.entries().len(), 1, "and its issues");
    assert_eq!(s.current_scan.as_ref().unwrap().generation, old + 1);
    s.handle_work(
        walk(old, s.walked.clone(), fixed_outcome(vec![]), Duration::ZERO),
        now,
    );
    assert_eq!(
        s.last_scan.as_ref().unwrap().outcome,
        Some(ScanOutcome::Superseded),
        "a stale walk is still dropped"
    );
    assert!(s.current_scan.is_some());
    assert_eq!(s.completed_scans, 0);
}

#[test]
fn walk_issues_reach_the_error_log() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let _ = next_walk(&s);
    let locked = root.join("locked.ts");
    s.progress
        .issue(ErrorSource::Read, Some(&locked), "denied".into());
    s.handle_work(
        walk(
            s.scan_generation,
            s.walked.clone(),
            fixed_outcome(vec![]),
            Duration::ZERO,
        ),
        now,
    );
    let e = s.errors.entries().pop().unwrap();
    assert_eq!(
        (e.source, e.path, e.message.as_str()),
        (
            ErrorSource::Read,
            Some(locked.to_string_lossy().into_owned()),
            "denied"
        )
    );
    assert_eq!(s.last_scan.as_ref().unwrap().error_count, 1);
}

#[test]
fn configuration_and_watcher_errors_are_logged_once() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    let bad = json!({ "regex": { "regex": "(unclosed" } });
    let status_only =
        json!({ "regex": { "regex": "(unclosed" }, "general": { "statusBar": "total" } });
    for settings in [bad.clone(), bad, status_only] {
        s.handle_notification(notification(method::CONFIGURE, settings), now);
    }
    let from = |s: &Server, source: ErrorSource| -> Vec<ErrorEntry> {
        let entries = s.errors.entries();
        entries.into_iter().filter(|e| e.source == source).collect()
    };
    let logged = from(&s, ErrorSource::Configuration);
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0].path, None);
    assert!(logged[0].message.contains("(unclosed"), "{logged:?}");

    // A warning is recorded when it first appears, as an error is.
    let unreadable = json!({ "general": { "statusBar": 5 } });
    for settings in [unreadable.clone(), unreadable] {
        s.handle_notification(notification(method::CONFIGURE, settings), now);
    }
    let logged = from(&s, ErrorSource::Configuration);
    assert_eq!(logged.len(), 2, "{logged:?}");
    let warning = &logged[1].message;
    assert!(
        warning.starts_with("Invalid configuration, keeping the previous one"),
        "{warning}"
    );

    s.handle_work(Work::Files(None), now);
    assert_eq!(from(&s, ErrorSource::Watcher).len(), 1);

    // With auto-refresh off the failure is still recorded, though no scan runs.
    let off = json!({ "tree": { "autoRefresh": false } });
    let (mut s, _rx) = server(&root, off, Arc::new(NativeFs));
    s.handle_work(Work::Files(None), now);
    assert_eq!(from(&s, ErrorSource::Watcher).len(), 1);

    // A watcher that cannot start: its root does not exist.
    let gone = root.join("gone");
    let (mut s, _rx) = server(&gone, json!({}), Arc::new(NativeFs));
    s.update_watchers();
    assert!(s.notify.is_none());
    let logged = from(&s, ErrorSource::Watcher);
    assert_eq!(logged.len(), 1, "{logged:?}");
    let gone = gone.to_string_lossy();
    assert_eq!(logged[0].path.as_deref(), Some(&*gone));
    assert!(!logged[0].message.contains(&*gone), "{logged:?}");
}

#[test]
fn without_walked_roots_no_scan_record_is_kept() {
    let params: InitializeParams = serde_json::from_value(json!({
        "workspaceFolders": [],
        "initializationOptions": { "protocolVersion": crate::PROTOCOL_VERSION, "settings": {} },
    }))
    .unwrap();
    let (tx, _rx) = unbounded();
    let mut s = Server::new(tx, Arc::new(NativeFs), Arc::new(|_| None), &params);
    let now = Instant::now();
    s.start(now);
    assert!(s.current_scan.is_none(), "while the empty walk runs");
    assert!(s.progress_due.is_none(), "nothing to report on");
    let w = next_walk(&s);
    s.handle_work(w, now);
    assert!(!s.scanning);
    assert!(s.current_scan.is_none() && s.last_scan.is_none());
    assert_eq!(s.completed_scans, 0);
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The params of every progress message in `rx`, which is drained.
fn progress_messages(rx: &Receiver<Message>) -> Vec<Value> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Notification(n) if n.method == method::SCAN_PROGRESS => Some(n.params),
            _ => None,
        })
        .collect()
}

/// A server whose full scan started at the returned instant and whose walk
/// has ended without being applied: both files are counted, and nothing else
/// touches the counters.
fn scanning(root: &Path, settings: Value) -> (Server, Receiver<Message>, Instant, Work) {
    let (mut s, rx) = server(root, settings, Arc::new(NativeFs));
    let now = Instant::now();
    s.full_rescan(ScanTrigger::Refresh, now);
    let w = next_walk(&s);
    (s, rx, now, w)
}

#[test]
fn no_progress_before_100_ms() {
    let (_t, root) = workspace();
    let (mut s, rx, now, _w) = scanning(&root, json!({}));
    assert_eq!(s.next_deadline(), Some(now + PROGRESS_INTERVAL));
    s.tick(now + ms(99));
    assert!(progress_messages(&rx).is_empty());
}

#[test]
fn one_message_per_due_tick_and_none_when_unchanged() {
    let (_t, root) = workspace();
    let (mut s, rx, now, _w) = scanning(&root, json!({}));
    s.tick(now + ms(100));
    let m = progress_messages(&rx);
    assert_eq!(m.len(), 1);
    let file = m[0]["currentFile"].as_str().unwrap().to_string();
    assert!(file == "b.ts" || file == "src/a.ts", "{file}");
    assert_eq!(
        m[0],
        json!({
            "generation": s.scan_generation, "filesScanned": 2, "filesWithTodos": 2,
            "currentFile": file, "elapsedMs": 100
        })
    );
    assert_eq!(s.next_deadline(), Some(now + ms(200)));

    s.tick(now + ms(200));
    assert!(progress_messages(&rx).is_empty(), "nothing changed");
    assert_eq!(s.next_deadline(), Some(now + ms(300)), "but still sampling");

    s.progress.file_scanned(0);
    s.tick(now + ms(300));
    let m = progress_messages(&rx);
    assert_eq!(m.len(), 1);
    assert_eq!(
        (&m[0]["filesScanned"], &m[0]["elapsedMs"]),
        (&json!(3), &json!(300))
    );
    assert_eq!(
        m[0]["currentFile"],
        json!(file),
        "keeps the last known file"
    );

    s.progress.start_file(&root.join("c.ts"));
    s.tick(now + ms(400));
    let m = progress_messages(&rx);
    assert_eq!(m.len(), 1, "a new file alone is a change");
    assert_eq!(
        (&m[0]["filesScanned"], &m[0]["currentFile"]),
        (&json!(3), &json!("c.ts"))
    );
}

#[test]
fn none_mode_sends_nothing_and_arms_no_timer() {
    let (_t, root) = workspace();
    let none = json!({ "general": { "showScanningProgress": "none" } });
    let (mut s, rx, now, _w) = scanning(&root, none);
    assert_eq!(s.next_deadline(), None);
    s.tick(now + ms(1000));
    assert!(progress_messages(&rx).is_empty());
}

#[test]
fn no_progress_after_the_final_status() {
    let (_t, root) = workspace();
    let (mut s, rx, now, w) = scanning(&root, json!({}));
    s.tick(now + ms(100));
    s.handle_work(w, now + ms(150));
    assert_eq!(
        s.next_deadline(),
        Some(now + ms(150) + VIEW_DELAY),
        "only the view timer is left"
    );
    s.tick(now + ms(1000));
    // The first message is the status that says the scan started.
    let sent: Vec<Notification> = rx
        .try_iter()
        .filter_map(|m| match m {
            Message::Notification(n) => Some(n),
            _ => None,
        })
        .collect();
    let progress: Vec<usize> = (0..sent.len())
        .filter(|&i| sent[i].method == method::SCAN_PROGRESS)
        .collect();
    let ended = sent
        .iter()
        .position(|n| n.method == method::STATUS && n.params["scanning"] == false)
        .unwrap();
    assert_eq!(progress.len(), 1);
    assert!(progress[0] < ended);
}

#[test]
fn the_mode_can_change_during_a_scan_without_a_rescan() {
    let (_t, root) = workspace();
    let mode = |m: &str| json!({ "general": { "showScanningProgress": m } });
    let (mut s, rx, now, _w) = scanning(&root, mode("none"));
    let generation = s.scan_generation;
    s.handle_notification(notification(method::CONFIGURE, mode("all")), now + ms(10));
    assert_eq!(s.next_deadline(), Some(now + ms(110)));
    assert_eq!(s.scan_generation, generation, "never starts a rescan");
    s.tick(now + ms(110));
    assert_eq!(progress_messages(&rx).len(), 1);
    s.handle_notification(notification(method::CONFIGURE, mode("none")), now + ms(120));
    assert_eq!(s.next_deadline(), None);
    assert_eq!(s.scan_generation, generation);
}

#[test]
fn an_idle_server_has_no_progress_timer() {
    let (_t, root) = workspace();
    let mode = |m: &str| json!({ "general": { "showScanningProgress": m } });
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    assert_eq!(s.next_deadline(), None, "never scanned");
    s.handle_notification(notification(method::CONFIGURE, mode("all")), now);
    assert_eq!(s.next_deadline(), None, "a mode change while idle");

    let (mut s, _rx, now, w) = scanning(&root, json!({}));
    s.handle_work(w, now + ms(20));
    s.tick(now + ms(20) + VIEW_DELAY);
    assert_eq!(s.next_deadline(), None, "scan applied and view built");
}

#[test]
fn a_new_scan_restarts_the_counts() {
    let (_t, root) = workspace();
    let (mut s, rx, now, _w) = scanning(&root, json!({}));
    s.tick(now + ms(100));
    s.full_rescan(ScanTrigger::Refresh, now + ms(400));
    let _ = next_walk(&s);
    s.tick(now + ms(500));
    let m = progress_messages(&rx);
    assert_eq!(m.len(), 2);
    assert_eq!(
        (
            &m[1]["generation"],
            &m[1]["filesScanned"],
            &m[1]["elapsedMs"]
        ),
        (&json!(s.scan_generation), &json!(2), &json!(100))
    );
    assert_ne!(m[0]["generation"], m[1]["generation"]);
}

/// The answer to a `clippings/scanDiagnostics` request received at `now`.
fn scan_diagnostics(s: &mut Server, now: Instant) -> Value {
    let r = s.handle_request(
        Request::new(
            RequestId::from(1),
            method::SCAN_DIAGNOSTICS.to_string(),
            json!({}),
        ),
        now,
    );
    r.response_result.unwrap()
}

#[test]
fn scan_diagnostics_for_a_scanned_fixture() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(&root, json!({}), Arc::new(NativeFs));
    let now = Instant::now();
    s.start(now);
    let w = next_walk(&s);
    s.handle_work(w, now + ms(40));
    s.tick(now + ms(40) + VIEW_DELAY);
    let d = scan_diagnostics(&mut s, now + Duration::from_secs(81));
    let mut keys: Vec<_> = d.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "arch",
            "errors",
            "index",
            "instance",
            "os",
            "pid",
            "protocolVersion",
            "roots",
            "scan",
            "settings",
            "state",
            "threads",
            "timings",
            "uptimeMs",
            "version",
            "watcher"
        ]
    );
    assert_eq!(d["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(d["protocolVersion"], crate::PROTOCOL_VERSION);
    assert_eq!(d["instance"], json!(s.instance));
    assert_eq!(
        (&d["pid"], &d["uptimeMs"]),
        (&json!(std::process::id()), &json!(81000))
    );
    assert_eq!(
        (&d["os"], &d["arch"]),
        (&json!(std::env::consts::OS), &json!(std::env::consts::ARCH))
    );
    assert!(d["threads"].as_u64().unwrap() >= 1);
    let r = root.to_string_lossy();
    assert_eq!(
        d["roots"],
        json!({
            "workspaceFolders": [r], "treeRoots": [r], "scanRoots": [r],
            "walkedRoots": [r], "fromRootFolder": false
        })
    );
    assert_eq!(
        d["watcher"],
        json!({ "kind": "notify", "registered": true })
    );
    assert_eq!(
        d["state"],
        json!({
            "scanning": false, "interrupted": false, "needsScan": false,
            "error": null, "warnings": []
        })
    );
    assert_eq!(
        d["index"],
        json!({
            "diskFiles": 2, "diskTodos": 2, "openDocuments": 0,
            "admittedDocuments": 0, "visibleTodos": 2
        })
    );
    assert_eq!(d["scan"]["current"], Value::Null);
    let last = &d["scan"]["last"];
    assert_eq!(
        (&last["trigger"], &last["outcome"], &last["filesScanned"]),
        (&json!("startup"), &json!("completed"), &json!(2))
    );
    assert_eq!(d["scan"]["completedScans"], 1);
    assert!(d["timings"]["lastWalkMs"].is_u64() && d["timings"]["lastViewBuildMs"].is_u64());
    assert_eq!(d["errors"], json!([]));
    assert_eq!(
        d["settings"]["general"]["showScanningProgress"],
        "status bar"
    );
}

#[test]
fn scan_diagnostics_with_client_watchers() {
    let (_t, root) = workspace();
    let params: InitializeParams = serde_json::from_value(json!({
        "workspaceFolders": [{ "uri": file_uri(&root), "name": "w" }],
        "capabilities": { "workspace": { "didChangeWatchedFiles": { "dynamicRegistration": true } } },
        "initializationOptions": { "protocolVersion": crate::PROTOCOL_VERSION, "settings": { "tree": { "scanAtStartup": false } } },
    }))
    .unwrap();
    let (tx, _rx) = unbounded();
    let mut s = Server::new(tx, Arc::new(NativeFs), Arc::new(|_| None), &params);
    let now = Instant::now();
    s.start(now);
    open(&mut s, &file_uri(&root.join("b.ts")), "// TODO\n", now);
    open(&mut s, "other:/x.ts", "// TODO\n", now);
    let d = scan_diagnostics(&mut s, now);
    assert_eq!(
        d["watcher"],
        json!({ "kind": "client", "registered": true })
    );
    assert_eq!(
        (
            &d["index"]["openDocuments"],
            &d["index"]["admittedDocuments"]
        ),
        (&json!(2), &json!(1)),
        "a scheme that is not scanned is open but not admitted"
    );
}

#[test]
fn scan_diagnostics_without_a_startup_scan() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "tree": { "scanAtStartup": false } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    s.start(now);
    let d = scan_diagnostics(&mut s, now);
    assert_eq!(d["state"]["needsScan"], true);
    assert_eq!(
        d["scan"],
        json!({ "current": null, "last": null, "completedScans": 0 })
    );
    assert_eq!(d["index"]["diskFiles"], 0);
    assert_eq!(
        d["timings"],
        json!({ "lastViewBuildMs": null, "lastWalkMs": null })
    );
}

#[test]
fn scan_diagnostics_with_an_invalid_regex() {
    let (_t, root) = workspace();
    let (mut s, _rx) = server(
        &root,
        json!({ "regex": { "regex": "(unclosed" } }),
        Arc::new(NativeFs),
    );
    let now = Instant::now();
    s.start(now);
    let d = scan_diagnostics(&mut s, now);
    let error = d["state"]["error"].as_str().unwrap();
    assert!(error.contains("(unclosed"), "{error}");
    assert_eq!(d["errors"][0]["source"], "configuration");
    assert_eq!(d["errors"][0]["message"], error);
    assert_eq!(d["settings"]["regex"]["regex"], "(unclosed");
}

#[test]
fn scan_diagnostics_during_a_scan_have_a_live_current_record() {
    let (_t, root) = workspace();
    let (mut s, _rx, now, _w) = scanning(&root, json!({}));
    let d = scan_diagnostics(&mut s, now + ms(70));
    let current = &d["scan"]["current"];
    assert_eq!(
        (
            &d["state"]["scanning"],
            &current["durationMs"],
            &current["trigger"]
        ),
        (&json!(true), &json!(70), &json!("refresh"))
    );
    assert_eq!(current["filesScanned"], 2, "live counters");
    assert!(current.get("outcome").is_none());
}

#[test]
fn scan_diagnostics_show_the_home_directory_as_a_tilde() {
    let (_t, root) = workspace();
    let home = root.parent().unwrap().to_string_lossy().into_owned();
    let settings = json!({ "general": { "exportPath": format!("{home}/out.txt") } });
    let env: Env = Arc::new(move |n| (n == "HOME").then(|| home.clone()));
    let (mut s, _rx) = server_env(&root, settings, Arc::new(NativeFs), env);
    let d = scan_diagnostics(&mut s, Instant::now());
    assert_eq!(d["uptimeMs"], 0, "not started");
    let name = root.file_name().unwrap().to_string_lossy();
    // The root keeps the platform's separator.
    assert_eq!(
        d["roots"]["walkedRoots"],
        json!([format!("~{}{name}", std::path::MAIN_SEPARATOR)])
    );
    assert_eq!(d["settings"]["general"]["exportPath"], "~/out.txt");
}

// ---- Scan progress with the problems panel and detection ----

/// Notifications sent so far, oldest first. Drains the channel.
fn notifications(rx: &Receiver<Message>) -> Vec<Notification> {
    rx.try_iter()
        .filter_map(|m| match m {
            Message::Notification(n) => Some(n),
            _ => None,
        })
        .collect()
}

/// The problems pass and the progress sample are separate timers: a running
/// scan reports while an edited document publishes, and the pass that follows
/// the walk brings no late progress.
#[test]
fn progress_and_problems_share_a_scan() {
    let (_t, root) = workspace();
    let (mut s, rx, now, w) = scanning(&root, problems_workspace());
    let uri = file_uri(&root.join("open.ts"));
    open(&mut s, &uri, "// TODO open\n", now + ms(60));
    assert_eq!(s.next_deadline(), Some(now + ms(60)), "the decorations");
    s.tick(now + ms(60));
    assert_eq!(s.next_deadline(), Some(now + ms(100)), "then the sample");
    s.tick(now + ms(100));
    assert_eq!(
        s.next_deadline(),
        Some(now + ms(60) + VIEW_DELAY),
        "then the view and the problems pass"
    );
    s.tick(now + ms(110));
    assert!(s.problems_due.is_none(), "the pass ran during the scan");
    let sent = notifications(&rx);
    let count = |sent: &[Notification], m: &str| sent.iter().filter(|n| n.method == m).count();
    assert_eq!(count(&sent, method::PUBLISH_DIAGNOSTICS), 1);
    assert_eq!(count(&sent, method::SCAN_PROGRESS), 1);

    s.handle_work(w, now + ms(150));
    s.tick(now + ms(1000));
    let sent = notifications(&rx);
    assert_eq!(
        count(&sent, method::PUBLISH_DIAGNOSTICS),
        2,
        "b.ts and a.ts"
    );
    assert_eq!(count(&sent, method::SCAN_PROGRESS), 0);
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn one_configuration_can_turn_on_problems_and_progress_during_a_scan() {
    let (_t, root) = workspace();
    let general = |problems: &str, progress: &str| json!({ "general": { "problems": problems, "showScanningProgress": progress } });
    let (mut s, rx, now, w) = scanning(&root, general("none", "none"));
    assert_eq!(s.next_deadline(), None);
    let generation = s.scan_generation;
    s.handle_notification(
        notification(method::CONFIGURE, general("workspace", "all")),
        now,
    );
    assert_eq!(s.scan_generation, generation, "neither starts a rescan");
    assert_eq!(s.problems_due, Some(now + VIEW_DELAY));
    assert_eq!(s.progress_due, Some(now + PROGRESS_INTERVAL));
    s.tick(now + ms(100));
    assert_eq!(progress_messages(&rx).len(), 1);
    s.handle_work(w, now + ms(150));
    s.tick(now + ms(150) + VIEW_DELAY);
    assert_eq!(published(&rx).len(), 2);
}

/// The hold on unopened files while the index refills does not silence the
/// progress of the walk that refills it.
#[test]
fn a_recovery_scan_reports_progress_and_clears_no_problems() {
    let (_t, root) = workspace();
    let (mut s, rx, _b, _a) = walked_workspace(&root, problems_workspace());
    let now = Instant::now();
    s.recover(now);
    let w = next_walk(&s);
    s.tick(now + ms(100));
    let sent = notifications(&rx);
    assert!(sent.iter().any(|n| n.method == method::SCAN_PROGRESS));
    assert!(!sent.iter().any(|n| n.method == method::PUBLISH_DIAGNOSTICS));
    s.handle_work(w, now + ms(150));
    s.tick(now + ms(1000));
    assert_eq!(published(&rx), vec![], "the same todos as before");
    let last = s.last_scan.as_ref().unwrap();
    assert_eq!(
        (last.trigger, last.outcome),
        (ScanTrigger::Recovery, Some(ScanOutcome::Completed))
    );
}

/// The snapshot shows the settings of the other features and every status
/// warning. Its error log has the configuration warnings only: the cap of the
/// problems panel is a limit, not something wrong with the configuration.
#[test]
fn scan_diagnostics_with_detection_and_problems_settings() {
    let (_t, root) = workspace();
    let mut settings = problems_workspace();
    settings["highlights"]["customHighlight"] = json!({ "TODO": { "problemSeverity": "fatal" } });
    settings["regex"] = json!({ "commentAware": true, "wholeWord": true });
    settings["languages"] = json!({ "customPatterns": [{ "extensions": ["zz"] }, { "extensions": ["yy"], "lineComments": ["%%"] }] });
    let (mut s, _rx) = server(&root, settings, Arc::new(NativeFs));
    write(&root.join("a.yy"), "%% TODO custom\nTODO = 1\n");
    let now = Instant::now();
    s.start(now);
    let w = next_walk(&s);
    s.handle_work(w, now + ms(40));
    let big = root.join("big.ts");
    s.index.set_disk(big.clone(), many(big, 5001, 0).todos);
    s.tick(now + ms(40) + VIEW_DELAY);

    let d = scan_diagnostics(&mut s, now + ms(200));
    let in_effect = &d["settings"];
    assert_eq!(in_effect["general"]["problems"], "workspace");
    assert_eq!(
        in_effect["highlights"]["customHighlight"]["TODO"]["problemSeverity"],
        "fatal"
    );
    assert_eq!(in_effect["regex"]["commentAware"], true);
    assert_eq!(in_effect["regex"]["wholeWord"], true);
    assert_eq!(
        in_effect["languages"]["customPatterns"][1]["lineComments"],
        json!(["%%"])
    );
    assert_eq!(
        d["scan"]["last"]["todos"], 3,
        "the custom syntax found one and left the assignment out"
    );

    let mut expected = warnings(&s);
    assert_eq!(d["state"]["warnings"], json!(expected));
    assert_eq!(expected.len(), 3, "{expected:?}");
    expected.retain(|w| w != CAP_WARNING);
    assert_eq!(expected.len(), 2);
    let logged: Vec<_> = s.errors.entries();
    assert!(logged
        .iter()
        .all(|e| e.source == ErrorSource::Configuration));
    let logged: Vec<_> = logged.into_iter().map(|e| e.message).collect();
    assert_eq!(logged, expected);
}
