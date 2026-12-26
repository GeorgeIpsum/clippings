//! Performance checks for spec section 13. Run with
//! `cargo test --release -p clippings-core --test perf -- --ignored --nocapture`.

use clippings_core::decorations::decorate;
use clippings_core::index::{EffectiveFile, SourcedTodo};
use clippings_core::pattern;
use clippings_core::problems::{diagnostics, fingerprint};
use clippings_core::scanner::scan_text;
use clippings_core::settings::Settings;
use clippings_core::uri::file_uri;
use clippings_core::view::delta::delta;
use clippings_core::view::render::View;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

#[test]
#[ignore]
fn view_rebuild_and_diff_with_10k_todos_under_15ms() {
    let s = Settings::default();
    let p = pattern::build(&s.core()).unwrap();
    // 500 files x 20 todos in 50 folders.
    let text: String = (0..20)
        .map(|i| format!("code();\n// TODO item {i}\n"))
        .collect();
    let todos = scan_text(&p, text.as_bytes(), "a.ts", None);
    let paths: Vec<PathBuf> = (0..500)
        .map(|i| PathBuf::from(format!("/w/d{}/f{i}.ts", i % 50)))
        .collect();
    let files: Vec<EffectiveFile> = paths
        .iter()
        .map(|path| EffectiveFile {
            path: Some(path.as_path()),
            uri: None,
            todos: todos
                .iter()
                .map(|todo| SourcedTodo {
                    buffer_uri: None,
                    todo,
                })
                .collect(),
        })
        .collect();
    let roots = vec![PathBuf::from("/w")];
    let mut old = View::build(&s, &files, &roots);
    let mut times = Vec::new();
    for _ in 0..15 {
        let start = Instant::now();
        let new = View::build(&s, &files, &roots);
        let _ = delta(&old, &new, false);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        old = new;
    }
    let m = median(times);
    println!("view rebuild + diff, 10,000 todos: {m:.2} ms");
    assert!(m < 15.0, "{m:.2} ms");
}

#[test]
#[ignore]
fn decorations_for_a_50k_line_buffer_under_20ms() {
    let s = Settings::default();
    let p = pattern::build(&s.core()).unwrap();
    let text: String = (0..50_000)
        .map(|i| {
            if i % 100 == 0 {
                format!("// TODO {i}\n")
            } else {
                format!("let x{i} = {i};\n")
            }
        })
        .collect();
    let mut times = Vec::new();
    for _ in 0..15 {
        let start = Instant::now();
        let todos = scan_text(&p, text.as_bytes(), "a.ts", None);
        let d = decorate(text.as_bytes(), &todos, &s, &p);
        assert_eq!(d["TODO"].len(), 500);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let m = median(times);
    println!("scan + decorations, 50,000 lines: {m:.2} ms");
    assert!(m < 20.0, "{m:.2} ms");
}

/// Unicode `\b` is slow on non-ASCII text, so the main matcher must not
/// carry it: one long line with a few such bytes, as in a minified bundle's
/// source map, costs about the same with whole-word matching as without.
#[test]
#[ignore]
fn whole_word_on_a_long_non_ascii_line_within_twice_the_regex_time() {
    use clippings_core::config::CoreConfig;
    let mut line = String::from("\"");
    for i in 0..40_000 {
        line.push_str("var a = b(c); // d\\n");
        match i {
            20_000 => line.push_str("// TODOS "),
            _ if i % 1_000 == 0 => line.push_str("é → DEBUG"),
            _ => {}
        }
    }
    line.push_str("\" // TODO end\n");
    let time = |whole_word: bool| {
        let cfg = CoreConfig {
            whole_word,
            ..Default::default()
        };
        let p = pattern::build(&cfg).unwrap();
        let mut found = 0;
        let mut times = Vec::new();
        for _ in 0..15 {
            let start = Instant::now();
            found = scan_text(&p, line.as_bytes(), "a.map", None).len();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        (median(times), found)
    };
    let (regex, regex_found) = time(false);
    let (whole, whole_found) = time(true);
    println!(
        "one {} KB line: {regex:.2} ms, whole-word {whole:.2} ms",
        line.len() / 1024
    );
    assert_eq!((regex_found, whole_found), (2, 1));
    assert!(whole < regex * 2.0, "{whole:.2} ms against {regex:.2} ms");
}

/// The comment lexer reads a line once, also when it is full of escaped quotes
/// that no quote closes, as JSON in a single-quoted string is, or of markers
/// that turn out not to be comments. Quadratic lexing takes minutes here.
#[test]
#[ignore]
fn comment_aware_on_a_long_line_of_quotes_or_markers_is_linear() {
    use clippings_core::config::CoreConfig;
    let p = pattern::build(&CoreConfig {
        comment_aware: true,
        ..Default::default()
    })
    .unwrap();
    for unit in [
        r#"\"a"#, r"\'a", r"\`a", "/*a", "/* ", "<!--a/*a", "x//", "/", "*", "#", " # a", "'",
    ] {
        for (before, after) in [("x=", ""), ("x='", "' */ -->"), ("x=\"", "")] {
            let line = format!("{before}{}{after} // TODO", unit.repeat(300_000));
            // The second line starts inside a block when the first has an opener.
            let text = format!("{line} one\n{line} two\n*/ -->\n");
            let start = Instant::now();
            scan_text(&p, text.as_bytes(), "a.php", None);
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            println!("{} KB of {before}{unit}: {ms:.2} ms", text.len() / 1024);
            assert!(ms < 1000.0, "{before}{unit}: {ms:.2} ms");
        }
    }
    let line = format!("x='{}' // TODO end\n", r#"\"a"#.repeat(300_000));
    assert_eq!(scan_text(&p, line.as_bytes(), "a.js", None).len(), 1);
}

/// Going to the next todo searches the whole text at once. A regex whose tail
/// could cross a line break must not make each whole-word check read on to
/// the end of the text.
#[test]
#[ignore]
fn whole_word_navigation_with_an_open_ended_regex_within_ten_times_the_regex_time() {
    use clippings_core::config::CoreConfig;
    use clippings_core::navigate::{navigate, Direction};
    use clippings_core::position::Position;
    let text = "// TODO mend this thing here soon please\n".repeat(4_000);
    let time = |whole_word: bool| {
        let cfg = CoreConfig {
            regex: r"//\s*($TAGS)[^x]*".into(),
            whole_word,
            ..Default::default()
        };
        let p = pattern::build(&cfg).unwrap();
        let cursor = [Position {
            line: 3_000,
            character: 5,
        }];
        let mut times = Vec::new();
        for _ in 0..15 {
            let start = Instant::now();
            let hit = navigate(text.as_bytes(), &p, None, &cursor, Direction::Next);
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(hit.unwrap()[0].start.line, 3_001);
        }
        median(times)
    };
    let (regex, whole) = (time(false), time(true));
    println!("next todo, 4,000 todo lines: {regex:.2} ms, whole-word {whole:.2} ms");
    assert!(whole < regex * 10.0, "{whole:.2} ms against {regex:.2} ms");
}

#[test]
#[ignore]
fn problems_pass_for_10k_todos_in_1000_files_under_10ms() {
    let s = Settings::default();
    let p = pattern::build(&s.core()).unwrap();
    // 1,000 files x 10 todos in 50 folders.
    let text: String = (0..10)
        .map(|i| format!("code();\n// TODO item {i}\n"))
        .collect();
    let todos = scan_text(&p, text.as_bytes(), "a.ts", None);
    assert_eq!(todos.len(), 10);
    let paths: Vec<PathBuf> = (0..1000)
        .map(|i| PathBuf::from(format!("/w/d{}/f{i}.ts", i % 50)))
        .collect();
    let recorded: BTreeMap<String, u64> = paths
        .iter()
        .map(|path| (file_uri(path), fingerprint(&diagnostics(&todos, &s))))
        .collect();
    let mut times = Vec::new();
    for _ in 0..15 {
        let start = Instant::now();
        for path in &paths {
            let uri = file_uri(path);
            assert_eq!(recorded[&uri], fingerprint(&diagnostics(&todos, &s)));
        }
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let m = median(times);
    println!("problems pass, 10,000 todos unchanged: {m:.2} ms");
    assert!(m < 10.0, "{m:.2} ms");
}
