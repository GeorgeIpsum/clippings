use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_clippings"))
}

#[test]
fn probe_prints_versions() {
    let out = bin().arg("probe").output().unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["protocolVersion"], 2);
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn scan_json_lists_todos_with_relative_paths() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("src")).unwrap();
    std::fs::write(t.path().join("src/a.ts"), "// TODO hello\n").unwrap();
    let out = bin()
        .args(["scan", "--json"])
        .arg(t.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"][0]["path"], "src/a.ts");
    assert_eq!(v["files"][0]["todos"][0]["tag"], "TODO");
    assert_eq!(v["files"][0]["todos"][0]["after"], "hello");
}

#[test]
fn scan_text_output_and_flags() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join(".hidden")).unwrap();
    std::fs::write(t.path().join(".hidden/a.ts"), "// FIXME hidden\n").unwrap();
    let plain = bin().arg("scan").arg(t.path()).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&plain.stdout), "");
    let hidden = bin()
        .args(["scan", "--hidden"])
        .arg(t.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&hidden.stdout),
        ".hidden/a.ts:1:1: FIXME hidden\n"
    );
}

#[test]
fn scan_comment_aware_and_whole_word_flags() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(
        t.path().join("a.ts"),
        "TODO = 1\n// TODO real\n// TODOS plural\n",
    )
    .unwrap();
    let run = |flags: &[&str]| {
        let out = bin()
            .arg("scan")
            .args(flags)
            .arg(t.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(
        run(&[]),
        "a.ts:1:1: TODO = 1\na.ts:2:1: TODO real\na.ts:3:1: TODO S plural\n"
    );
    assert_eq!(
        run(&["--whole-word"]),
        "a.ts:1:1: TODO = 1\na.ts:2:1: TODO real\n"
    );
    assert_eq!(run(&["--comment-aware"]), "a.ts:2:1: TODO real\n");
    // Either flag alone is enough; together comment-aware decides.
    assert_eq!(
        run(&["--comment-aware", "--whole-word"]),
        "a.ts:2:1: TODO real\n"
    );

    // `watch` shares the flags (it shares `load_config`).
    for sub in ["scan", "watch"] {
        let help = bin().args([sub, "--help"]).output().unwrap();
        let help = String::from_utf8(help.stdout).unwrap();
        for flag in ["--comment-aware", "--whole-word"] {
            assert!(help.contains(flag), "{sub} --help lacks {flag}:\n{help}");
        }
    }
}

#[test]
fn an_unusable_custom_pattern_warns_on_stderr() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.ts"), "// TODO a\n").unwrap();
    let cfg = t.path().join("c.json");
    std::fs::write(
        &cfg,
        r#"{"customPatterns":[{"extensions":["zz"],"lineComments":[""]}]}"#,
    )
    .unwrap();
    let out = bin()
        .args(["scan", "--json", "--config"])
        .arg(&cfg)
        .arg(t.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("warning: languages.customPatterns[0]"),
        "{err}"
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"][0]["todos"][0]["after"], "a");
}

#[test]
fn bad_regex_config_fails_cleanly() {
    let t = tempfile::tempdir().unwrap();
    let cfg = t.path().join("c.json");
    std::fs::write(&cfg, r#"{"regex":"(unclosed"}"#).unwrap();
    let out = bin()
        .args(["scan", "--config"])
        .arg(&cfg)
        .arg(t.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid regex"));
}

#[cfg(unix)]
#[test]
fn scan_through_a_symlinked_root_reports_relative_paths() {
    let t = tempfile::tempdir().unwrap();
    let real = t.path().join("real");
    std::fs::create_dir_all(real.join("src")).unwrap();
    std::fs::write(real.join("src/a.ts"), "// TODO via link\n").unwrap();
    let link = t.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let out = bin().args(["scan", "--json"]).arg(&link).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"][0]["path"], "src/a.ts");
}
