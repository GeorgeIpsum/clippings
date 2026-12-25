//! Protocol integration tests (spec section 12.4): the real server loop over
//! an in-memory connection.

use clippings_core::fs::{Fs, NativeFs};
use clippings_core::server::main_loop::run;
use clippings_core::uri::file_uri;
use lsp_server::{Connection, Message, Notification, Request, RequestId};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);

struct Client {
    conn: Connection,
    thread: Option<JoinHandle<Result<(), String>>>,
    backlog: Vec<Message>,
    next_id: i32,
}

fn settings() -> Value {
    json!({ "highlights": { "highlightDelay": 0 }, "tree": { "showCurrentScanMode": false } })
}

impl Client {
    fn start(root: &Path, settings: Value, dynamic: bool) -> Client {
        Self::start_with(
            root,
            json!({ "protocolVersion": 2, "settings": settings }),
            dynamic,
        )
    }

    fn start_with(root: &Path, options: Value, dynamic: bool) -> Client {
        Self::start_fs(root, options, dynamic, Arc::new(NativeFs))
    }

    fn start_fs(root: &Path, options: Value, dynamic: bool, fs: Arc<dyn Fs>) -> Client {
        let (server, conn) = Connection::memory();
        let thread =
            std::thread::spawn(move || run(server, fs, Arc::new(|n| std::env::var(n).ok())));
        let mut c = Client {
            conn,
            thread: Some(thread),
            backlog: Vec::new(),
            next_id: 0,
        };
        let params = json!({
            "processId": null,
            "workspaceFolders": [{ "uri": file_uri(root), "name": "w" }],
            "capabilities": { "workspace": { "didChangeWatchedFiles": { "dynamicRegistration": dynamic } } },
            "initializationOptions": options,
        });
        let resp = c.request_raw("initialize", params);
        if resp.get("error").is_none() {
            c.notify("initialized", json!({}));
        }
        c
    }

    fn notify(&self, method: &str, params: Value) {
        self.conn
            .sender
            .send(Notification::new(method.to_string(), params).into())
            .unwrap();
    }

    /// Sends a request and returns the raw response (`result` or `error`).
    fn request_raw(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = RequestId::from(self.next_id);
        self.conn
            .sender
            .send(Request::new(id.clone(), method.to_string(), params).into())
            .unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let msg = self
                .conn
                .receiver
                .recv_timeout(deadline - Instant::now())
                .expect("response");
            match msg {
                Message::Response(r) if r.id == id => {
                    return match r.response_result {
                        Ok(v) => json!({ "result": v }),
                        Err(e) => json!({ "error": e.message, "code": e.code }),
                    };
                }
                other => self.backlog.push(other),
            }
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.request_raw(method, params)["result"].clone()
    }

    /// Waits for a notification (or server request) with `method` matching
    /// `pred`, and forgets it and every message received before it, so
    /// successive calls wait for messages in the order the server sent them.
    fn expect(&mut self, method: &str, pred: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.backlog.iter().position(|m| matches(m, method, &pred)) {
            let found = params(&self.backlog[i]);
            self.backlog.drain(..=i);
            return found;
        }
        self.backlog.clear();
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .conn
                .receiver
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("timed out waiting for {method}"));
            if matches(&msg, method, &pred) {
                return params(&msg);
            }
        }
    }

    /// Waits until a scan has finished and the tree has been rebuilt from
    /// it, then returns top-level labels. The workspace must have todos, so
    /// the rebuild changes the tree.
    fn settled_top(&mut self) -> Vec<String> {
        self.expect("clippings/status", |s| s["scanning"] == false);
        self.expect("clippings/treeChanged", |_| true);
        labels(&self.request("clippings/children", json!({ "parent": null })))
    }

    /// Forgets every message received so far.
    fn drain(&mut self) {
        self.backlog.clear();
        while self.conn.receiver.try_recv().is_ok() {}
    }

    fn children(&mut self, parent: Option<&str>) -> Value {
        self.request("clippings/children", json!({ "parent": parent }))
    }

    fn shutdown(mut self) {
        let _ = self.request_raw("shutdown", Value::Null);
        self.notify("exit", Value::Null);
        let r = self.thread.take().unwrap().join().unwrap();
        assert!(r.is_ok(), "{r:?}");
    }
}

fn matches(m: &Message, method: &str, pred: &impl Fn(&Value) -> bool) -> bool {
    match m {
        Message::Notification(n) => n.method == method && pred(&n.params),
        Message::Request(r) => r.method == method && pred(&r.params),
        _ => false,
    }
}

fn params(m: &Message) -> Value {
    match m {
        Message::Notification(n) => n.params.clone(),
        Message::Request(r) => r.params.clone(),
        _ => Value::Null,
    }
}

fn labels(children: &Value) -> Vec<String> {
    children["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["label"].as_str().unwrap().to_string())
        .collect()
}

/// A native file system whose reads of `.ts` files wait while `closed`. Only
/// the walk reads those here, so the scheduler never blocks.
struct GateFs {
    closed: AtomicBool,
}

impl Fs for GateFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        while path.extension().is_some_and(|e| e == "ts") && self.closed.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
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
        NativeFs.is_dir(path)
    }
}

fn workspace() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(t.path()).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.ts"), "// TODO alpha\n").unwrap();
    std::fs::write(root.join("b.ts"), "// FIXME beta\n").unwrap();
    (t, root)
}

#[test]
fn initialize_scans_and_serves_the_tree() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    let reg = c.expect("client/registerCapability", |_| true);
    assert_eq!(
        reg["registrations"][0]["registerOptions"]["watchers"][0]["globPattern"]["baseUri"],
        file_uri(&root)
    );
    assert_eq!(
        c.settled_top(),
        vec![root.file_name().unwrap().to_string_lossy().to_string()]
    );
    let top = c.children(None);
    let root_id = top["nodes"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(labels(&c.children(Some(&root_id))), vec!["src", "b.ts"]);
    let found = c.request(
        "clippings/find",
        json!({ "uri": file_uri(&root.join("b.ts")), "line": null }),
    );
    assert_eq!(found["paths"][0].as_array().unwrap().len(), 2);
    c.shutdown();
}

#[test]
fn open_buffers_get_styles_then_decorations_and_feed_the_tree() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    let uri = file_uri(&root.join("b.ts"));
    c.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "typescript", "version": 1, "text": "// FIXME beta\n// TODO gamma\n" } }));
    let styles = c.expect("clippings/styles", |s| s["reset"] == false);
    assert!(styles["styles"].get("FIXME").is_some() && styles["styles"].get("TODO").is_some());
    let deco = c.expect("clippings/decorations", |d| d["version"] == 1);
    assert_eq!(deco["uri"], uri);
    assert_eq!(
        deco["ranges"]["TODO"][0]["start"],
        json!({ "line": 1, "character": 3 })
    );
    c.expect("clippings/treeChanged", |_| true);

    c.notify("textDocument/didChange", json!({
        "textDocument": { "uri": uri, "version": 2 },
        "contentChanges": [{ "range": { "start": { "line": 1, "character": 3 }, "end": { "line": 1, "character": 7 } }, "text": "BUG" }]
    }));
    let deco = c.expect("clippings/decorations", |d| d["version"] == 2);
    assert!(deco["ranges"].get("TODO").is_none() && deco["ranges"].get("BUG").is_some());
    c.expect("clippings/treeChanged", |_| true);
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let file_id = c.children(Some(&root_id))["nodes"][1]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        labels(&c.children(Some(&file_id))),
        vec!["FIXME beta", "BUG gamma"],
        "by line"
    );

    let nav = c.request(
        "clippings/navigate",
        json!({ "uri": uri, "positions": [{ "line": 0, "character": 0 }], "direction": "next" }),
    );
    // The FIXME match starts at the cursor, so "next" is the todo on line 1.
    assert_eq!(
        nav["ranges"][0]["start"],
        json!({ "line": 1, "character": 0 })
    );

    c.notify(
        "textDocument/didClose",
        json!({ "textDocument": { "uri": uri } }),
    );
    c.expect("clippings/treeChanged", |_| true);
    assert_eq!(
        labels(&c.children(Some(&file_id))),
        vec!["FIXME beta"],
        "closing falls back to the disk content"
    );
    c.shutdown();
}

#[test]
fn file_events_update_the_tree() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    c.drain();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("lib/new.ts"), "// HACK new\n").unwrap();
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": file_uri(&root.join("lib")), "type": 1 }] }),
    );
    c.expect("clippings/treeChanged", |_| true);
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        labels(&c.children(Some(&root_id))),
        vec!["lib", "src", "b.ts"]
    );

    c.drain();
    std::fs::remove_dir_all(root.join("lib")).unwrap();
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": file_uri(&root.join("lib")), "type": 3 }] }),
    );
    c.expect("clippings/treeChanged", |_| true);
    assert_eq!(labels(&c.children(Some(&root_id))), vec!["src", "b.ts"]);
    c.shutdown();
}

#[test]
fn configuration_changes_rescan_or_rebuild() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    c.drain();
    let mut s = settings();
    s["viewState"] = json!({ "flat": true });
    c.notify("clippings/configure", s.clone());
    let changed = c.expect("clippings/treeChanged", |_| true);
    assert_eq!(changed["refresh"], json!([null]));
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Flat view sorts files by path: /root/b.ts before /root/src/a.ts.
    assert_eq!(
        labels(&c.children(Some(&root_id))),
        vec!["b.ts", "a.ts (src)"]
    );

    s["general"] = json!({ "tags": ["TODO"] });
    c.drain();
    c.notify("clippings/configure", s);
    c.expect("clippings/status", |st| st["scanning"] == true);
    c.expect("clippings/status", |st| st["scanning"] == false);
    c.expect("clippings/treeChanged", |_| true);
    assert_eq!(labels(&c.children(Some(&root_id))), vec!["a.ts (src)"]);

    let exported = c.request("clippings/export", json!({}));
    assert!(exported["content"].as_str().unwrap().contains("a.ts (src)"));
    c.shutdown();
}

#[test]
fn invalid_regex_reports_an_error_and_keeps_the_tree() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    let tree = |c: &mut Client| {
        let top = c.children(None);
        let root_id = top["nodes"][0]["id"].as_str().unwrap().to_string();
        (labels(&top), labels(&c.children(Some(&root_id))))
    };
    let before = tree(&mut c);
    assert_eq!(before.1, vec!["src", "b.ts"]);
    let mut s = settings();
    s["regex"] = json!({ "regex": "(unclosed" });
    c.notify("clippings/configure", s);
    let st = c.expect("clippings/status", |st| st["error"].is_string());
    assert!(st["error"].as_str().unwrap().contains("regex"));
    // The configure also rescans, with the last good pattern.
    c.expect("clippings/status", |st| {
        st["scanning"] == false && st["error"].is_string()
    });
    // A file event forces a view rebuild after the rescan, so the tree read
    // next reflects the rescanned index: the old files plus the new one,
    // scanned with the last good pattern.
    std::fs::write(root.join("c.ts"), "// TODO gamma\n").unwrap();
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": file_uri(&root.join("c.ts")), "type": 1 }] }),
    );
    c.expect("clippings/treeChanged", |_| true);
    let after = tree(&mut c);
    assert_eq!(after.0, before.0, "the tree is kept");
    assert_eq!(after.1, vec!["src", "b.ts", "c.ts"], "the tree is kept");
    c.shutdown();
}

#[test]
fn a_setting_of_the_wrong_type_starts_on_the_defaults_with_a_warning() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, json!({ "general": { "schemes": "file" } }), true);
    let status = c.expect("clippings/status", |s| {
        s["warnings"].as_array().is_some_and(|w| !w.is_empty())
    });
    let warning = status["warnings"][0].as_str().unwrap();
    assert!(
        warning.starts_with(
            "Invalid configuration, using the defaults: general.schemes: invalid type"
        ),
        "{warning}"
    );
    let name = root.file_name().unwrap().to_string_lossy().to_string();
    assert!(c.settled_top().contains(&name), "the tree is served");
    c.notify("clippings/configure", settings());
    c.expect("clippings/status", |s| s["warnings"] == json!([]));
    c.shutdown();
}

#[test]
fn an_unknown_progress_mode_keeps_the_rest_of_the_configuration() {
    let (_t, root) = workspace();
    // The fixture is src/a.ts "// TODO alpha" and b.ts "// FIXME beta". On the
    // defaults both show.
    let mut s = settings();
    s["general"] = json!({ "showScanningProgress": "bogus", "tags": ["FIXME"] });
    let mut c = Client::start(&root, s, true);
    let status = c.expect("clippings/status", |s| s["scanning"] == false);
    assert_eq!(
        status["warnings"],
        json!([]),
        "not an unreadable configuration"
    );
    c.expect("clippings/treeChanged", |_| true);
    let top = c.children(None);
    let root_id = top["nodes"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        labels(&c.children(Some(&root_id))),
        vec!["b.ts"],
        "the tags setting is in force, not the defaults"
    );
    c.shutdown();
}

#[test]
fn a_nested_setting_of_the_wrong_type_names_its_full_path() {
    let (_t, root) = workspace();
    let mut c = Client::start(
        &root,
        json!({ "highlights": { "customHighlight": [] } }),
        true,
    );
    let status = c.expect("clippings/status", |s| {
        s["warnings"].as_array().is_some_and(|w| !w.is_empty())
    });
    let warning = status["warnings"][0].as_str().unwrap();
    assert!(
        warning.starts_with(
            "Invalid configuration, using the defaults: highlights.customHighlight: invalid type"
        ),
        "{warning}"
    );
    c.shutdown();
}

#[test]
fn protocol_version_mismatch_is_rejected() {
    let (_t, root) = workspace();
    let c = Client::start_with(&root, json!({ "protocolVersion": 99 }), true);
    let mut c = c;
    let r = c.thread.take().unwrap().join().unwrap();
    assert!(r.unwrap_err().contains("protocol version mismatch"));
}

#[test]
fn without_dynamic_registration_notify_watches_the_disk() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), false);
    c.settled_top();
    let deadline = Instant::now() + WAIT;
    loop {
        // Rewritten on every poll: a write made before the watcher's stream
        // has started may never be reported.
        std::fs::write(root.join("c.ts"), "// XXX from disk\n").unwrap();
        let root_id = c.children(None)["nodes"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        if labels(&c.children(Some(&root_id))).contains(&"c.ts".to_string()) {
            break;
        }
        assert!(Instant::now() < deadline, "notify never reported c.ts");
        std::thread::sleep(Duration::from_millis(100));
    }
    c.shutdown();
}

#[test]
fn an_unknown_request_gets_method_not_found() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    let r = c.request_raw("clippings/noSuchMethod", json!({}));
    assert_eq!(
        r["code"],
        json!(lsp_server::ErrorCode::MethodNotFound as i32)
    );
    assert!(r["error"]
        .as_str()
        .unwrap()
        .contains("clippings/noSuchMethod"));
    c.shutdown();
}

#[test]
fn an_invalid_glob_is_reported_and_the_server_keeps_answering() {
    let (_t, root) = workspace();
    let mut s = settings();
    s["filtering"] = json!({ "excludeGlobs": ["src/[abc"] });
    let mut c = Client::start(&root, s, true);
    let st = c.expect("clippings/status", |st| st["error"].is_string());
    assert!(st["error"].as_str().unwrap().contains("src/[abc"), "{st}");
    let r = c.request_raw("clippings/children", json!({ "parent": null }));
    assert!(r["result"]["nodes"].is_array(), "{r}");
    c.shutdown();
}

#[test]
fn two_notebook_cells_with_todos_at_the_same_position_both_show() {
    let (_t, root) = workspace();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    c.drain();
    let notebook = file_uri(&root.join("nb.ipynb")).replacen("file://", "vscode-notebook-cell:", 1);
    for cell in ["c1", "c2"] {
        c.notify(
            "textDocument/didOpen",
            json!({ "textDocument": {
            "uri": format!("{notebook}#{cell}"), "languageId": "python", "version": 1,
            "text": format!("# TODO in {cell}\n"),
        } }),
        );
    }
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let todos = loop {
        c.expect("clippings/treeChanged", |_| true);
        let files = c.children(Some(&root_id));
        let Some(nb) = files["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["label"] == "nb.ipynb")
        else {
            continue;
        };
        let nb_id = nb["id"].as_str().unwrap().to_string();
        let todos = labels(&c.children(Some(&nb_id)));
        if todos.len() >= 2 {
            break todos;
        }
    };
    assert_eq!(todos, vec!["TODO in c1", "TODO in c2"]);
    c.shutdown();
}

#[cfg(unix)]
#[test]
fn notify_reports_changes_under_a_symlinked_root() {
    let t = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(t.path()).unwrap();
    std::fs::create_dir_all(base.join("real")).unwrap();
    std::fs::write(base.join("real/b.ts"), "// FIXME beta\n").unwrap();
    std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
    let root = base.join("link");
    let mut c = Client::start(&root, settings(), false);
    c.settled_top();
    let deadline = Instant::now() + WAIT;
    loop {
        // Rewritten on every poll, as in the test above.
        std::fs::write(root.join("c.ts"), "// XXX from disk\n").unwrap();
        let root_id = c.children(None)["nodes"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        if labels(&c.children(Some(&root_id))).contains(&"c.ts".to_string()) {
            break;
        }
        assert!(Instant::now() < deadline, "notify never reported c.ts");
        std::thread::sleep(Duration::from_millis(100));
    }
    c.shutdown();
}

#[test]
fn turning_comment_aware_on_rescans_and_changes_the_tree() {
    let (_t, root) = workspace();
    std::fs::write(root.join("c.ts"), "TODO = 1\n").unwrap();
    let mut c = Client::start(&root, settings(), true);
    c.settled_top();
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        labels(&c.children(Some(&root_id))),
        vec!["src", "b.ts", "c.ts"]
    );

    let mut on = settings();
    on["regex"] = json!({ "commentAware": true });
    c.notify("clippings/configure", on);
    c.expect("clippings/status", |s| s["scanning"] == true);
    c.expect("clippings/status", |s| s["scanning"] == false);
    c.expect("clippings/treeChanged", |_| true);
    let root_id = c.children(None)["nodes"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(labels(&c.children(Some(&root_id))), vec!["src", "b.ts"]);
    c.shutdown();
}

#[test]
fn a_wrongly_typed_custom_pattern_names_its_path() {
    let (_t, root) = workspace();
    let mut c = Client::start(
        &root,
        json!({ "languages": { "customPatterns": [{}, { "lineComments": "#" }] } }),
        true,
    );
    let status = c.expect("clippings/status", |s| {
        s["warnings"].as_array().is_some_and(|w| !w.is_empty())
    });
    let warning = status["warnings"][0].as_str().unwrap();
    assert!(
        warning.starts_with(
            "Invalid configuration, using the defaults: languages.customPatterns[1].lineComments: invalid type"
        ),
        "{warning}"
    );
    c.shutdown();
}

#[test]
fn a_version_1_client_is_rejected() {
    let (_t, root) = workspace();
    let mut c = Client::start_with(&root, json!({ "protocolVersion": 1 }), true);
    let r = c.thread.take().unwrap().join().unwrap();
    let error = r.unwrap_err();
    assert!(
        error.contains("protocol version mismatch: client Some(1), server 2"),
        "{error}"
    );
}

#[test]
fn a_slow_scan_reports_progress_before_its_final_status_and_none_after() {
    let (_t, root) = workspace();
    let gate = Arc::new(GateFs {
        closed: AtomicBool::new(true),
    });
    let options = json!({
        "protocolVersion": clippings_core::PROTOCOL_VERSION, "settings": settings()
    });
    let mut c = Client::start_fs(&root, options, true, gate.clone());
    let p = c.expect("clippings/scanProgress", |_| true);
    let mut keys: Vec<_> = p.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "currentFile",
            "elapsedMs",
            "filesScanned",
            "filesWithTodos",
            "generation"
        ]
    );
    assert_eq!(p["filesScanned"], 0);
    let file = p["currentFile"].as_str().unwrap();
    assert!(["b.ts", "src/a.ts"].contains(&file), "{file}");
    gate.closed.store(false, Ordering::Relaxed);
    c.expect("clippings/status", |s| s["scanning"] == false);
    // `expect` forgot everything up to the final status. Three intervals
    // later a round trip collects whatever the server sent since.
    std::thread::sleep(Duration::from_millis(300));
    c.children(None);
    assert!(!c
        .backlog
        .iter()
        .any(|m| matches(m, "clippings/scanProgress", &|_| true)));
    c.shutdown();
}
