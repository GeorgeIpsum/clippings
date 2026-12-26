//! Comment syntax per file: single-line leaders for extra lines and block
//! markers for the primary text. The built-in table is a port of the parts
//! of the `comment-patterns` table todo-tree uses; `languages.customPatterns`
//! entries are laid over it.

use crate::config::CoreConfig;
use globset::{Glob, GlobBuilder, GlobMatcher, GlobSet, GlobSetBuilder};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentSyntax {
    pub line: Vec<String>,
    /// Opener and closer pairs.
    pub block: Vec<(String, String)>,
}

impl CommentSyntax {
    fn of(line: &[&str], block: &[(&str, &str)]) -> Self {
        Self {
            line: line.iter().map(|l| l.to_string()).collect(),
            block: block
                .iter()
                .map(|(o, c)| (o.to_string(), c.to_string()))
                .collect(),
        }
    }
}

/// The built-in syntaxes. The label table knows those up to `Lua`; the others
/// exist only for comment-aware detection, where a comment kind that is missing
/// costs todos.
#[derive(Clone, Copy, Debug)]
enum Builtin {
    CLike,
    Hash,
    Html,
    Dash,
    Semi,
    Percent,
    Quote,
    Haskell,
    Python,
    Lua,
    Mixed,
    Php,
    Mdx,
    Sql,
    Terraform,
    /// `.m` is MATLAB or Objective-C.
    DotM,
}

impl Builtin {
    /// Every built-in syntax, indexed by `Builtin as usize`.
    fn syntaxes() -> Vec<CommentSyntax> {
        use Builtin::*;
        let all = [
            CLike, Hash, Html, Dash, Semi, Percent, Quote, Haskell, Python, Lua, Mixed, Php, Mdx,
            Sql, Terraform, DotM,
        ];
        all.iter()
            .map(|b| match b {
                CLike => CommentSyntax::of(&["//"], &[("/*", "*/")]),
                Hash => CommentSyntax::of(&["#"], &[]),
                Html => CommentSyntax::of(&[], &[("<!--", "-->")]),
                Dash => CommentSyntax::of(&["--"], &[]),
                Semi => CommentSyntax::of(&[";"], &[]),
                Percent => CommentSyntax::of(&["%"], &[]),
                Quote => CommentSyntax::of(&["\""], &[]),
                Haskell => CommentSyntax::of(&["--"], &[("{-", "-}")]),
                Python => CommentSyntax::of(&["#"], &[("\"\"\"", "\"\"\""), ("'''", "'''")]),
                Lua => CommentSyntax::of(&["--"], &[("--[[", "]]")]),
                Mixed => CommentSyntax::of(&["//"], &[("<!--", "-->"), ("/*", "*/")]),
                Php => CommentSyntax::of(&["//", "#"], &[("/*", "*/"), ("<!--", "-->")]),
                Mdx => CommentSyntax::of(&[], &[("<!--", "-->"), ("/*", "*/")]),
                Sql => CommentSyntax::of(&["--"], &[("/*", "*/")]),
                Terraform => CommentSyntax::of(&["#", "//"], &[("/*", "*/")]),
                DotM => CommentSyntax::of(&["%", "//"], &[("/*", "*/")]),
            })
            .collect()
    }

    /// By lowercased file name: its extension, or for a name without one a
    /// few well-known names such as `Dockerfile`. `aware` adds the
    /// syntaxes of comment-aware detection.
    fn for_name(name: &str, aware: bool) -> Option<Builtin> {
        use Builtin::*;
        // As `Path::extension`: a leading dot alone does not start one.
        let ext = match name.rfind('.') {
            None | Some(0) => {
                return match name {
                    "dockerfile" | "makefile" | "rakefile" | "gemfile" => Some(Hash),
                    _ => None,
                }
            }
            Some(i) => &name[i + 1..],
        };
        if aware {
            match ext {
                "html" | "htm" | "vue" | "svelte" => return Some(Mixed),
                "php" => return Some(Php),
                "mdx" => return Some(Mdx),
                "sql" => return Some(Sql),
                "tf" => return Some(Terraform),
                "m" => return Some(DotM),
                _ => {}
            }
        }
        Some(match ext {
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "cs" | "java" | "js" | "jsx" | "mjs"
            | "cjs" | "ts" | "tsx" | "mts" | "cts" | "jsonc" | "go" | "rs" | "swift" | "kt"
            | "kts" | "scala" | "dart" | "php" | "css" | "scss" | "less" | "groovy" | "gradle"
            | "proto" | "zig" | "sol" | "prisma" => CLike,
            "py" | "pyw" => Python,
            "sh" | "bash" | "zsh" | "fish" | "rb" | "pl" | "pm" | "r" | "yaml" | "yml" | "toml"
            | "ini" | "cfg" | "conf" | "dockerfile" | "mk" | "cmake" | "nix" | "ps1" | "tf"
            | "ex" | "exs" | "jl" => Hash,
            "html" | "htm" | "xml" | "svg" | "vue" | "md" | "markdown" | "svelte" => Html,
            "sql" | "ada" | "elm" => Dash,
            "lua" => Lua,
            "hs" => Haskell,
            "lisp" | "clj" | "cljs" | "el" | "scm" | "asm" => Semi,
            "tex" | "erl" | "m" => Percent,
            "vim" => Quote,
            _ => return None,
        })
    }

    /// By editor language id. Used only under comment-aware detection.
    fn for_language_id(id: &str) -> Option<Builtin> {
        use Builtin::*;
        Some(match id {
            "c" | "cpp" | "csharp" | "java" | "javascript" | "javascriptreact" | "typescript"
            | "typescriptreact" | "jsonc" | "go" | "rust" | "swift" | "kotlin" | "scala"
            | "dart" | "css" | "scss" | "less" | "groovy" | "proto3" | "zig" | "solidity"
            | "prisma" => CLike,
            "python" => Python,
            "shellscript" | "ruby" | "perl" | "r" | "yaml" | "toml" | "ini" | "properties"
            | "dockerfile" | "makefile" | "cmake" | "nix" | "powershell" | "elixir" | "julia" => {
                Hash
            }
            "terraform" => Terraform,
            "xml" | "markdown" => Html,
            "html" | "vue" | "svelte" => Mixed,
            "php" => Php,
            "mdx" => Mdx,
            "sql" => Sql,
            "ada" | "elm" => Dash,
            "lua" => Lua,
            "haskell" => Haskell,
            "lisp" | "clojure" | "scheme" => Semi,
            "latex" | "tex" | "erlang" | "matlab" => Percent,
            "viml" => Quote,
            _ => return None,
        })
    }
}

/// The earlier of two entry indexes.
fn earlier(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// A configured extension without its one optional leading dot.
fn bare_extension(ext: &str) -> &str {
    ext.strip_prefix('.').unwrap_or(ext)
}

/// Extensions mapped to entry indexes. An extension matches a file name that
/// ends with `.` plus the extension, so `d.ts` matches `a.d.ts`.
#[derive(Debug, Default)]
struct Extensions {
    /// Extensions without a dot, lowercased: one hash lookup.
    single: HashMap<String, usize>,
    /// Extensions with a dot inside, lowercased. Walked only when configured.
    dotted: Vec<(String, usize)>,
}

impl Extensions {
    fn add(&mut self, ext: &str, entry: usize) {
        let ext = bare_extension(ext).to_ascii_lowercase();
        if ext.is_empty() {
            return;
        }
        if ext.contains('.') {
            self.dotted.push((ext, entry));
        } else {
            self.single.entry(ext).or_insert(entry);
        }
    }

    /// `name` is a lowercased file name.
    fn find(&self, name: &str) -> Option<usize> {
        let single = name
            .rfind('.')
            .and_then(|i| self.single.get(&name[i + 1..]))
            .copied();
        let dotted = self
            .dotted
            .iter()
            .filter(|(ext, _)| {
                name.len() > ext.len()
                    && name.ends_with(ext.as_str())
                    && name.as_bytes()[name.len() - ext.len() - 1] == b'.'
            })
            .map(|(_, entry)| *entry)
            .min();
        earlier(single, dotted)
    }
}

/// One `filenamePatterns` glob of a language association.
#[derive(Debug)]
struct AssociationPattern {
    glob: GlobMatcher,
    /// A pattern with a `/` is matched against the whole path, any other
    /// against the file name.
    whole_path: bool,
    entry: usize,
}

/// Names longer than this are lowercased on the heap.
const NAME_BUFFER: usize = 256;

/// `name` in ASCII lowercase, without allocating: `buf` holds the copy when
/// one is needed. `name` must fit in `buf`.
fn lowercase<'a>(name: &'a str, buf: &'a mut [u8; NAME_BUFFER]) -> &'a str {
    if !name.bytes().any(|b| b.is_ascii_uppercase()) {
        return name;
    }
    let copy: &'a mut [u8] = &mut buf[..name.len()];
    copy.copy_from_slice(name.as_bytes());
    copy.make_ascii_lowercase();
    // ASCII lowercasing keeps UTF-8 valid.
    std::str::from_utf8(copy).unwrap_or(name)
}

/// Which comment syntax a file has: the built-in table with the usable
/// `languages.customPatterns` entries laid over it. Built once per
/// configuration by [`SyntaxTable::new`].
#[derive(Debug)]
pub struct SyntaxTable {
    builtin: Vec<CommentSyntax>,
    /// Comment-aware detection is active: its own built-in syntaxes and the
    /// built-in language ids apply.
    aware: bool,
    /// The syntaxes of the usable custom entries, in array order. The maps
    /// below hold indexes into it; where two entries claim one key the
    /// earlier wins.
    custom: Vec<CommentSyntax>,
    language_ids: HashMap<String, usize>,
    /// Lowercased exact file names.
    filenames: HashMap<String, usize>,
    /// `filenameGlobs` and, per glob, its entry. `None` without globs.
    globs: Option<(GlobSet, Vec<usize>)>,
    extensions: Extensions,
    /// What the editor associates with the custom `languageIds`.
    association_filenames: HashMap<String, usize>,
    association_patterns: Vec<AssociationPattern>,
    association_extensions: Extensions,
}

impl SyntaxTable {
    /// The table for `cfg` and a warning for every custom entry that cannot
    /// be used. Such an entry is skipped; the others apply.
    pub fn new(cfg: &CoreConfig) -> (SyntaxTable, Vec<String>) {
        let mut t = SyntaxTable {
            builtin: Builtin::syntaxes(),
            aware: cfg.comment_aware_active(),
            custom: Vec::new(),
            language_ids: HashMap::new(),
            filenames: HashMap::new(),
            globs: None,
            extensions: Extensions::default(),
            association_filenames: HashMap::new(),
            association_patterns: Vec::new(),
            association_extensions: Extensions::default(),
        };
        let mut warnings = Vec::new();
        let mut globs: Vec<(Glob, usize)> = Vec::new();
        for (i, e) in cfg.custom_patterns.iter().enumerate() {
            let at = format!("languages.customPatterns[{i}]");
            let seen = warnings.len();
            // A blank matcher can match no file, so it counts as absent.
            let usable = e.language_ids.iter().any(|id| !id.is_empty())
                || e.extensions
                    .iter()
                    .any(|ext| !bare_extension(ext).is_empty())
                || e.filenames.iter().any(|name| !name.is_empty())
                || e.filename_globs.iter().any(|glob| !glob.is_empty());
            if !usable {
                warnings.push(format!(
                    "{at}: no languageIds, extensions, filenames or filenameGlobs"
                ));
            }
            if e.line_comments.is_empty() && e.block_comments.is_empty() {
                warnings.push(format!("{at}: no lineComments or blockComments"));
            }
            for (j, leader) in e.line_comments.iter().enumerate() {
                if leader.is_empty() {
                    warnings.push(format!("{at}.lineComments[{j}]: empty leader"));
                }
            }
            for (j, (open, close)) in e.block_comments.iter().enumerate() {
                if open.is_empty() || close.is_empty() {
                    warnings.push(format!("{at}.blockComments[{j}]: empty marker"));
                }
            }
            let mut entry_globs = Vec::new();
            for (j, g) in e.filename_globs.iter().enumerate() {
                if g.is_empty() {
                    continue;
                }
                match GlobBuilder::new(g).case_insensitive(true).build() {
                    Ok(glob) => entry_globs.push(glob),
                    Err(err) => warnings.push(format!("{at}.filenameGlobs[{j}]: {err}")),
                }
            }
            if warnings.len() != seen {
                continue;
            }
            let entry = t.custom.len();
            t.custom.push(CommentSyntax {
                line: e.line_comments.clone(),
                block: e.block_comments.clone(),
            });
            for name in e.filenames.iter().filter(|name| !name.is_empty()) {
                t.filenames
                    .entry(name.to_ascii_lowercase())
                    .or_insert(entry);
            }
            globs.extend(entry_globs.into_iter().map(|g| (g, entry)));
            for ext in &e.extensions {
                t.extensions.add(ext, entry);
            }
            for id in e.language_ids.iter().filter(|id| !id.is_empty()) {
                t.language_ids.entry(id.clone()).or_insert(entry);
                t.associate(cfg, id, entry);
            }
        }
        if !globs.is_empty() {
            let mut b = GlobSetBuilder::new();
            let mut entries = Vec::with_capacity(globs.len());
            for (glob, entry) in globs {
                b.add(glob);
                entries.push(entry);
            }
            match b.build() {
                Ok(set) => t.globs = Some((set, entries)),
                Err(err) => warnings.push(format!("languages.customPatterns: {err}")),
            }
        }
        (t, warnings)
    }

    /// Turns the editor's associations for language `id` into path matchers
    /// for `entry`.
    fn associate(&mut self, cfg: &CoreConfig, id: &str, entry: usize) {
        let Some(a) = cfg.language_associations.get(id) else {
            return;
        };
        for name in &a.filenames {
            self.association_filenames
                .entry(name.to_ascii_lowercase())
                .or_insert(entry);
        }
        for pattern in &a.filename_patterns {
            let built = GlobBuilder::new(pattern)
                .case_insensitive(true)
                .literal_separator(true)
                .build();
            match built {
                Ok(glob) => self.association_patterns.push(AssociationPattern {
                    glob: glob.compile_matcher(),
                    whole_path: pattern.contains('/'),
                    entry,
                }),
                // Not a warning: the user did not write this pattern.
                Err(err) => tracing::debug!("language association for {id}: {err}"),
            }
        }
        for ext in &a.extensions {
            self.association_extensions.add(ext, entry);
        }
    }

    /// The comment syntax of a document, `None` when it is unknown.
    ///
    /// A non-empty `language_id` decides first: a custom entry naming it,
    /// else, under comment-aware detection, the built-in language ids. When
    /// it finds nothing, or there is none, the file name of `path` decides:
    /// custom `filenames`, custom `filenameGlobs`, custom `extensions`, the
    /// editor's associations for custom `languageIds`, then the built-in
    /// table. A custom entry replaces the built-in syntax. Names and
    /// extensions compare ASCII case-insensitively.
    ///
    /// Does not allocate, except for a name longer than 256 bytes and when a
    /// custom glob matches.
    pub fn resolve(&self, path: &str, language_id: Option<&str>) -> Option<&CommentSyntax> {
        if let Some(syntax) = language_id.and_then(|id| self.by_language_id(id)) {
            return Some(syntax);
        }
        let name = Path::new(path).file_name()?.to_str()?;
        let mut buf = [0u8; NAME_BUFFER];
        let long;
        let name = if name.len() > NAME_BUFFER {
            long = name.to_ascii_lowercase();
            long.as_str()
        } else {
            lowercase(name, &mut buf)
        };
        if let Some(entry) = self.custom_entry(path, name) {
            return Some(&self.custom[entry]);
        }
        Builtin::for_name(name, self.aware).map(|b| &self.builtin[b as usize])
    }

    /// The syntax that a language id names, custom entries first.
    fn by_language_id(&self, id: &str) -> Option<&CommentSyntax> {
        if id.is_empty() {
            return None;
        }
        if let Some(&entry) = self.language_ids.get(id) {
            return Some(&self.custom[entry]);
        }
        let builtin = self.aware.then(|| Builtin::for_language_id(id))??;
        Some(&self.builtin[builtin as usize])
    }

    /// Whether a document is Markdown, in the order of [`Self::resolve`]: by its
    /// language id when that is `markdown` or `mdx` or names a syntax, else by
    /// the extension `md`, `markdown` or `mdx`.
    pub fn is_markdown(&self, path: &str, language_id: Option<&str>) -> bool {
        if let Some(id) = language_id {
            if matches!(id, "markdown" | "mdx") {
                return true;
            }
            if self.by_language_id(id).is_some() {
                return false;
            }
        }
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                ["md", "markdown", "mdx"]
                    .iter()
                    .any(|m| e.eq_ignore_ascii_case(m))
            })
    }

    /// The custom entry for a path, by its lowercased file name.
    fn custom_entry(&self, path: &str, name: &str) -> Option<usize> {
        if self.custom.is_empty() {
            return None;
        }
        if let Some(&entry) = self.filenames.get(name) {
            return Some(entry);
        }
        if let Some((set, entries)) = &self.globs {
            if set.is_match(name) {
                if let Some(entry) = set.matches(name).into_iter().map(|g| entries[g]).min() {
                    return Some(entry);
                }
            }
        }
        if let Some(entry) = self.extensions.find(name) {
            return Some(entry);
        }
        let by_name = self.association_filenames.get(name).copied();
        let by_pattern = self
            .association_patterns
            .iter()
            .filter(|p| p.glob.is_match(if p.whole_path { path } else { name }))
            .map(|p| p.entry)
            .min();
        earlier(
            earlier(by_name, by_pattern),
            self.association_extensions.find(name),
        )
    }
}

/// Trims `text` and strips one leading single-line comment leader.
pub fn strip_line_comment(text: &str, syntax: Option<&CommentSyntax>) -> String {
    let t = text.trim();
    for leader in syntax.map_or(&[][..], |s| &s.line) {
        if let Some(rest) = t.strip_prefix(leader.as_str()) {
            return rest.trim().to_string();
        }
    }
    t.to_string()
}

/// Strips a leading block-comment opener and trailing closer from `text`.
pub fn strip_block_comment(text: &str, syntax: Option<&CommentSyntax>) -> String {
    let t = text.trim();
    for (open, close) in syntax.map_or(&[][..], |s| &s.block) {
        if let Some(rest) = t.strip_prefix(open.as_str()) {
            let rest = rest.trim_end();
            return rest
                .strip_suffix(close.as_str())
                .unwrap_or(rest)
                .trim()
                .to_string();
        }
    }
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CustomPattern, LanguageAssociation};
    use serde_json::json;

    fn table(cfg: &CoreConfig) -> SyntaxTable {
        SyntaxTable::new(cfg).0
    }

    fn line(t: &SyntaxTable, p: &str) -> Vec<String> {
        t.resolve(p, None)
            .map(|s| s.line.clone())
            .unwrap_or_default()
    }

    fn entry(json: serde_json::Value) -> CustomPattern {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn the_default_table_is_the_old_lookup() {
        let t = table(&CoreConfig::default());
        assert_eq!(line(&t, "a/b.c/Dockerfile"), ["#"]);
        assert_eq!(line(&t, "Makefile"), ["#"]);
        assert_eq!(line(&t, "x/Rakefile"), ["#"]);
        assert_eq!(line(&t, "x/Gemfile"), ["#"]);
        assert_eq!(line(&t, "a/b.RS"), ["//"]);
        assert!(t.resolve("x.dir/README", None).is_none());
        assert!(t.resolve("CMakeLists.txt", None).is_none());
        assert!(t.resolve("a.unknown", None).is_none());
        // A name that is only a leading dot and an extension has no extension.
        assert!(t.resolve("x/.vim", None).is_none());
        // Nothing this work adds is visible with the defaults.
        let php = t.resolve("a.php", None).unwrap();
        assert_eq!((php.line.len(), php.block.len()), (1, 1));
        assert!(t.resolve("a.vue", None).unwrap().line.is_empty());
        assert!(t.resolve("a.mdx", None).is_none());
        assert!(t
            .resolve("untitled:Untitled-1", Some("typescript"))
            .is_none());
        // An untitled document with a path resolves by the path, as it does today.
        assert_eq!(
            t.resolve("untitled:/w/new.ts", Some("typescript"))
                .unwrap()
                .line,
            ["//"]
        );
    }

    #[test]
    fn strips_use_the_resolved_syntax() {
        let t = table(&CoreConfig::default());
        assert_eq!(
            strip_line_comment("   // more text ", t.resolve("a.ts", None)),
            "more text"
        );
        assert_eq!(
            strip_line_comment("# more", t.resolve("a.py", None)),
            "more"
        );
        assert_eq!(
            strip_line_comment("-- more", t.resolve("q.sql", None)),
            "more"
        );
        assert_eq!(
            strip_line_comment("// kept", t.resolve("a.unknown", None)),
            "// kept"
        );
        assert_eq!(
            strip_block_comment("/* TODO x */", t.resolve("a.c", None)),
            "TODO x"
        );
        assert_eq!(
            strip_block_comment("<!-- TODO y -->", t.resolve("a.md", None)),
            "TODO y"
        );
        assert_eq!(
            strip_block_comment("{- TODO z -}", t.resolve("a.hs", None)),
            "TODO z"
        );
    }

    #[test]
    fn custom_entries_resolve_filenames_then_globs_then_extensions_then_language_ids() {
        let mut cfg = CoreConfig {
            custom_patterns: vec![
                entry(json!({"languageIds": ["foo"], "lineComments": ["L"]})),
                entry(json!({"extensions": ["x"], "lineComments": ["E"]})),
                entry(json!({"filenameGlobs": ["build.*"], "lineComments": ["G"]})),
                entry(json!({"filenames": ["build.x"], "lineComments": ["F"]})),
                entry(json!({"extensions": [".x"], "lineComments": ["late"]})),
            ],
            ..Default::default()
        };
        cfg.language_associations.insert(
            "foo".into(),
            LanguageAssociation {
                extensions: vec![".x".into(), ".foo".into()],
                filenames: vec!["Foofile".into()],
                filename_patterns: vec!["*.foo.tmpl".into(), "**/gen/*.out".into()],
            },
        );
        let t = table(&cfg);
        assert_eq!(line(&t, "/w/build.x"), ["F"]);
        assert_eq!(line(&t, "/w/build.y"), ["G"]);
        assert_eq!(
            line(&t, "/w/other.x"),
            ["E"],
            "the earlier entry wins within a level"
        );
        assert_eq!(line(&t, "/w/a.foo"), ["L"]);
        assert_eq!(line(&t, "/w/foofile"), ["L"]);
        assert_eq!(line(&t, "/w/a.foo.tmpl"), ["L"]);
        assert_eq!(line(&t, "/w/gen/a.out"), ["L"]);
        assert!(t.resolve("/w/a.out", None).is_none());
        // A path pattern's `*` stays within one path segment.
        assert!(t.resolve("/w/gen/sub/a.out", None).is_none());
    }

    #[test]
    fn a_custom_entry_replaces_the_builtin_syntax() {
        let cfg = CoreConfig {
            custom_patterns: vec![entry(json!({"extensions": ["py"], "lineComments": [";"]}))],
            ..Default::default()
        };
        let py = table(&cfg);
        let py = py.resolve("a.py", None).unwrap();
        assert_eq!(py.line, [";"]);
        assert!(py.block.is_empty());
    }

    #[test]
    fn matching_is_case_insensitive_and_takes_dotted_extensions() {
        let cfg = CoreConfig {
            custom_patterns: vec![
                entry(json!({"extensions": [".BICEP", "d.ts"], "lineComments": ["//!"]})),
                entry(
                    json!({"filenames": ["Justfile"], "filenameGlobs": ["*.JUST"], "lineComments": ["#"]}),
                ),
                entry(json!({"extensions": ["ts"], "lineComments": ["late"]})),
            ],
            ..Default::default()
        };
        let t = table(&cfg);
        assert_eq!(line(&t, "Main.Bicep"), ["//!"]);
        assert_eq!(line(&t, "types/a.d.ts"), ["//!"]);
        assert_eq!(line(&t, "types/A.D.TS"), ["//!"]);
        assert_eq!(line(&t, "types/ad.ts"), ["late"]);
        assert_eq!(line(&t, "x/justfile"), ["#"]);
        assert_eq!(line(&t, "x/a.just"), ["#"]);
        // A name longer than the lowercase buffer is lowercased on the heap.
        let long = "n".repeat(300);
        assert_eq!(line(&t, &format!("{long}.bicep")), ["//!"]);
        assert_eq!(line(&t, &format!("{long}.rs")), ["//"]);
        assert_eq!(line(&t, &format!("{long}.BICEP")), ["//!"]);
        assert_eq!(line(&t, &format!("{long}.RS")), ["//"]);
    }

    #[test]
    fn a_language_id_decides_first_and_the_path_is_the_fallback() {
        let cfg = CoreConfig {
            comment_aware: true,
            custom_patterns: vec![entry(
                json!({"languageIds": ["bicep"], "lineComments": ["//"]}),
            )],
            ..Default::default()
        };
        let t = table(&cfg);
        assert!(t.resolve("untitled:Untitled-1", None).is_none());
        assert_eq!(
            t.resolve("untitled:Untitled-1", Some("bicep"))
                .unwrap()
                .line,
            ["//"]
        );
        assert_eq!(
            t.resolve("vscode-notebook-cell:/w/nb.ipynb#c1", Some("python"))
                .unwrap()
                .line,
            ["#"]
        );
        // An id that resolves to nothing falls back to the path; an id that resolves wins over it.
        assert_eq!(
            t.resolve("a.ts", Some("no-such-language")).unwrap().line,
            ["//"]
        );
        assert_eq!(
            t.resolve("untitled:/w/new.ts", Some("plaintext"))
                .unwrap()
                .line,
            ["//"]
        );
        assert_eq!(
            t.resolve("untitled:/w/new.ts", Some("python"))
                .unwrap()
                .line,
            ["#"]
        );
        assert_eq!(t.resolve("a.ts", Some("")).unwrap().line, ["//"]);
        assert!(t
            .resolve("untitled:Untitled-1", Some("no-such-language"))
            .is_none());
        // A language id nobody contributes has no path matchers.
        assert!(t.resolve("/w/a.bicep", None).is_none());
    }

    #[test]
    fn comment_aware_adds_mixed_syntaxes_and_mdx() {
        let t = table(&CoreConfig {
            comment_aware: true,
            ..Default::default()
        });
        for p in ["a.html", "a.htm", "a.vue", "a.svelte"] {
            let s = t.resolve(p, None).unwrap();
            assert_eq!(s.line, ["//"], "{p}");
            assert_eq!(s.block.len(), 2, "{p}");
        }
        let php = t.resolve("a.php", None).unwrap();
        assert_eq!(php.line, ["//", "#"]);
        assert_eq!(php.block.len(), 2);
        assert!(t.resolve("a.mdx", None).is_some());
        for (names, line, blocks) in [
            (["a.sql", "sql"], &["--"][..], 1),
            (["a.tf", "terraform"], &["#", "//"], 1),
            (["a.m", ""], &["%", "//"], 1),
        ] {
            let by_path = t.resolve(names[0], None).unwrap();
            assert_eq!(by_path.line, line, "{names:?}");
            assert_eq!(by_path.block.len(), blocks, "{names:?}");
            if !names[1].is_empty() {
                assert_eq!(t.resolve("x", Some(names[1])), Some(by_path), "{names:?}");
            }
        }
        // With the defaults these files keep the label table's syntax.
        let defaults = table(&CoreConfig::default());
        for (path, line) in [("a.sql", "--"), ("a.tf", "#"), ("a.m", "%")] {
            let s = defaults.resolve(path, None).unwrap();
            assert_eq!(s.line, [line], "{path}");
            assert!(s.block.is_empty(), "{path}");
        }
        // The additions need comment-aware to be active, not just switched on.
        let ignored = table(&CoreConfig {
            comment_aware: true,
            regex: r"($TAGS)".into(),
            ..Default::default()
        });
        assert!(ignored.resolve("a.mdx", None).is_none());
        assert!(ignored.resolve("x", Some("python")).is_none());
    }

    #[test]
    fn markdown_follows_the_resolution_order() {
        let t = table(&CoreConfig {
            comment_aware: true,
            custom_patterns: vec![entry(
                json!({"languageIds": ["foo"], "lineComments": ["#"]}),
            )],
            ..Default::default()
        });
        assert!(t.is_markdown("docs/A.MDX", None) && t.is_markdown("x", Some("markdown")));
        assert!(t.is_markdown("untitled:/w/new.mdx", Some("mdx")));
        assert!(t.is_markdown("a.md", Some("")));
        assert!(!t.is_markdown("a.txt", None) && !t.is_markdown("a.txt", Some("plaintext")));
        // An id that names no syntax leaves the choice to the path, as `resolve` does.
        assert!(t.is_markdown("a.md", Some("plaintext")));
        // An id that names one, built in or custom, wins over the path.
        assert!(!t.is_markdown("a.md", Some("python")));
        assert!(!t.is_markdown("a.md", Some("foo")));
    }

    #[test]
    fn unusable_entries_are_skipped_with_warnings() {
        let cfg = CoreConfig {
            custom_patterns: vec![
                entry(json!({"lineComments": ["#"]})),
                entry(json!({"extensions": ["a"]})),
                entry(json!({"extensions": ["b"], "lineComments": ["#", ""]})),
                entry(json!({"extensions": ["c"], "blockComments": [["/*", ""]]})),
                entry(json!({"filenameGlobs": ["[", "ok"], "lineComments": ["#"]})),
                entry(json!({"extensions": ["good"], "lineComments": ["%%"]})),
            ],
            ..Default::default()
        };
        let (t, w) = SyntaxTable::new(&cfg);
        assert_eq!(w.len(), 5);
        assert_eq!(
            w[0],
            "languages.customPatterns[0]: no languageIds, extensions, filenames or filenameGlobs"
        );
        assert_eq!(
            w[1],
            "languages.customPatterns[1]: no lineComments or blockComments"
        );
        assert_eq!(
            w[2],
            "languages.customPatterns[2].lineComments[1]: empty leader"
        );
        assert_eq!(
            w[3],
            "languages.customPatterns[3].blockComments[0]: empty marker"
        );
        assert!(
            w[4].starts_with("languages.customPatterns[4].filenameGlobs[0]: "),
            "{}",
            w[4]
        );
        assert_eq!(line(&t, "x.good"), ["%%"]);
        assert!(t.resolve("x.b", None).is_none() && t.resolve("ok", None).is_none());
        assert!(SyntaxTable::new(&CoreConfig::default()).1.is_empty());
    }

    #[test]
    fn an_entry_with_only_blank_matchers_has_no_matcher() {
        let cfg = CoreConfig {
            custom_patterns: vec![
                entry(json!({"extensions": ["."], "lineComments": ["#"]})),
                entry(json!({"extensions": [""], "lineComments": ["#"]})),
                entry(json!({"filenames": [""], "lineComments": ["#"]})),
                entry(json!({"filenameGlobs": [""], "lineComments": ["#"]})),
                entry(json!({"languageIds": [""], "lineComments": ["#"]})),
                // One usable matcher is enough; the blank ones are ignored.
                entry(
                    json!({"extensions": ["", "good"], "filenames": [""], "lineComments": ["%%"]}),
                ),
            ],
            ..Default::default()
        };
        let (t, w) = SyntaxTable::new(&cfg);
        let expected: Vec<String> = (0..5)
            .map(|i| {
                format!(
                    "languages.customPatterns[{i}]: no languageIds, extensions, filenames or filenameGlobs"
                )
            })
            .collect();
        assert_eq!(w, expected);
        assert_eq!(t.custom.len(), 1);
        assert_eq!(line(&t, "x.good"), ["%%"]);
    }
}
