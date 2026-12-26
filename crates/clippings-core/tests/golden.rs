mod support;

use clippings_core::admission::Admission;
use clippings_core::config::{CoreConfig, CustomPattern};
use clippings_core::fs::NativeFs;
use clippings_core::pattern;
use clippings_core::report::{scan_report, ScanReport};
use clippings_core::walker::walk_and_scan;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(t.path()).unwrap().join("ws");
    std::fs::create_dir(&root).unwrap();
    support::build_fixture(&root);
    (t, root)
}

#[test]
fn default_scan_matches_golden() {
    let (_t, root) = fixture();
    let report = scan_report(&[root], &CoreConfig::default(), Arc::new(NativeFs)).unwrap();
    insta::assert_json_snapshot!("default_scan", report);
}

#[test]
fn sub_tag_and_multi_line_scan_matches_golden() {
    let (_t, root) = fixture();
    let cfg = CoreConfig {
        sub_tag_regex: r"^\s*\((.*?)\)".into(),
        regex: r"(//|#|<!--|;|/\*|^|^[ \t]*(-|\d+.))\s*($TAGS).*(\n\s*//\s{2,}.*)*".into(),
        ..Default::default()
    };
    let report = scan_report(&[root], &cfg, Arc::new(NativeFs)).unwrap();
    insta::assert_json_snapshot!("sub_tag_multi_line_scan", report);
}

fn detection_fixture() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(t.path()).unwrap().join("ws");
    std::fs::create_dir(&root).unwrap();
    support::build_detection_fixture(&root);
    (t, root)
}

/// Scans a fresh copy of the detection fixture under `cfg`.
fn scan(cfg: &CoreConfig) -> ScanReport {
    let (_t, root) = detection_fixture();
    scan_report(&[root], cfg, Arc::new(NativeFs)).unwrap()
}

/// The two entries of the detection spec's example (section 2.1).
fn custom() -> Vec<CustomPattern> {
    vec![
        CustomPattern {
            language_ids: vec!["bicep".into()],
            extensions: vec!["bicep".into()],
            line_comments: vec!["//".into()],
            block_comments: vec![("/*".into(), "*/".into())],
            ..Default::default()
        },
        CustomPattern {
            filenames: vec!["Justfile".into()],
            filename_globs: vec!["*.just".into()],
            line_comments: vec!["#".into()],
            ..Default::default()
        },
    ]
}

/// `(path, [after, ...])` per file of a report, in report order.
fn afters(report: &ScanReport) -> Vec<(String, Vec<String>)> {
    report
        .files
        .iter()
        .map(|f| {
            (
                f.path.clone(),
                f.todos.iter().map(|t| t.after.clone()).collect(),
            )
        })
        .collect()
}

#[test]
fn detection_fixture_regex_scan_matches_golden() {
    let cfg = CoreConfig {
        custom_patterns: custom(),
        ..Default::default()
    };
    insta::assert_json_snapshot!("detection_regex_scan", scan(&cfg));
}

#[test]
fn detection_fixture_comment_aware_scan_matches_golden() {
    let cfg = CoreConfig {
        comment_aware: true,
        custom_patterns: custom(),
        ..Default::default()
    };
    let report = scan(&cfg);
    assert_eq!(
        afters(&report),
        [
            ("Justfile", vec!["just recipe"]),
            (
                "docs/guide.md",
                vec!["task item", "numbered", "inside html"]
            ),
            ("infra/main.bicep", vec!["bicep line", "bicep block"]),
            (
                "java/Doc.java",
                vec!["javadoc line", "closes here", "trailing"]
            ),
            ("notes.txt", vec!["plain file"]),
            ("src/strings.ts", vec!["after a string"]),
            ("src/words.ts", vec!["real"]),
            ("web/App.vue", vec!["markup", "script"]),
        ]
        .map(|(p, a)| (p.to_string(), a.into_iter().map(String::from).collect()))
    );
    insta::assert_json_snapshot!("detection_comment_aware_scan", report);
}

#[test]
fn detection_fixture_whole_word_scan_matches_golden() {
    let custom_only = CoreConfig {
        custom_patterns: custom(),
        ..Default::default()
    };
    let cfg = CoreConfig {
        whole_word: true,
        ..custom_only.clone()
    };
    let report = scan(&cfg);
    // src/words.ts has exactly one todo, "BUG real"; every other file equals
    // the regex-mode report.
    let words: Vec<(&str, &str)> = report
        .files
        .iter()
        .filter(|f| f.path == "src/words.ts")
        .flat_map(|f| &f.todos)
        .map(|t| (t.tag.as_str(), t.after.as_str()))
        .collect();
    assert_eq!(words, [("BUG", "real")]);
    let others = |r: &ScanReport| {
        let files: Vec<_> = r
            .files
            .iter()
            .filter(|f| f.path != "src/words.ts")
            .collect();
        serde_json::to_value(files).unwrap()
    };
    assert_eq!(others(&report), others(&scan(&custom_only)));
    insta::assert_json_snapshot!("detection_whole_word_scan", report);
}

#[test]
fn walk_and_admission_agree_on_every_file() {
    let (_t, root) = fixture();
    let mut mismatches = Vec::new();
    for cfg in [
        CoreConfig::default(),
        CoreConfig {
            include_hidden_files: true,
            ..Default::default()
        },
        CoreConfig {
            ignore_git_submodules: true,
            ..Default::default()
        },
        CoreConfig {
            built_in_excludes: vec![],
            include_hidden_files: true,
            ..Default::default()
        },
        CoreConfig {
            respect_ignore_files: false,
            ..Default::default()
        },
    ] {
        let p = pattern::build(&cfg).unwrap();
        let fs = Arc::new(NativeFs);
        let walk = walk_and_scan(
            &cfg,
            std::slice::from_ref(&root),
            &p,
            fs.clone(),
            &AtomicBool::new(false),
        )
        .unwrap();
        let admission = Admission::new(&cfg, vec![root.clone()], fs).unwrap();
        for entry in walkdir(&root) {
            let binary = entry.extension().is_some_and(|e| e == "bin" || e == "dat");
            let admitted = admission.admits_disk(&entry);
            let walked = walk.seen.binary_search(&entry).is_ok();
            if !binary && admitted != walked {
                mismatches.push(format!(
                    "{}: admitted={admitted} walked={walked} under {cfg:?}",
                    entry.strip_prefix(&root).unwrap().display()
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

fn walkdir(root: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                stack.push(p)
            } else {
                out.push(p)
            }
        }
    }
    out
}
