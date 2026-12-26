//! Resolved configuration that the core needs. Field names mirror the
//! `clippings.*` settings; serde uses camelCase so the extension can send
//! the object as-is.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_REGEX: &str = r"(//|#|<!--|;|/\*|^|^[ \t]*(-|\d+.))\s*($TAGS)";

pub const DEFAULT_TAGS: [&str; 7] = ["BUG", "HACK", "FIXME", "TODO", "XXX", "[ ]", "[x]"];

pub const DEFAULT_BUILT_IN_EXCLUDES: [&str; 25] = [
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".pnpm-store",
    ".yarn/cache",
    ".claude",
    ".next",
    ".nuxt",
    ".output",
    ".turbo",
    ".cache",
    ".parcel-cache",
    ".svelte-kit",
    ".angular",
    ".vercel",
    ".sst",
    ".terraform",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".gradle",
    ".idea",
    ".vs",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ScanMode {
    #[default]
    #[serde(rename = "workspace")]
    Workspace,
    #[serde(rename = "workspace only")]
    WorkspaceOnly,
    #[serde(rename = "open files")]
    OpenFiles,
    #[serde(rename = "current file")]
    CurrentFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UseBuiltInExcludes {
    #[default]
    #[serde(rename = "none")]
    None,
    #[serde(rename = "file excludes")]
    FileExcludes,
    #[serde(rename = "search excludes")]
    SearchExcludes,
    #[serde(rename = "file and search excludes")]
    FileAndSearchExcludes,
}

/// One entry of `clippings.languages.customPatterns`: the comment syntax of
/// the files it selects. Validation happens when the syntax table is built.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomPattern {
    pub language_ids: Vec<String>,
    pub extensions: Vec<String>,
    pub filenames: Vec<String>,
    pub filename_globs: Vec<String>,
    pub line_comments: Vec<String>,
    /// Opener and closer pairs.
    pub block_comments: Vec<(String, String)>,
}

/// What the editor associates with one language id. Not a user setting: the
/// client computes it for the ids that `custom_patterns` names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LanguageAssociation {
    pub extensions: Vec<String>,
    pub filenames: Vec<String>,
    pub filename_patterns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CoreConfig {
    pub tags: Vec<String>,
    pub regex: String,
    pub regex_case_sensitive: bool,
    pub sub_tag_regex: String,
    pub enable_multi_line: bool,
    pub tag_groups: BTreeMap<String, Vec<String>>,
    pub include_globs: Vec<String>,
    pub exclude_globs: Vec<String>,
    pub temp_include_globs: Vec<String>,
    pub temp_exclude_globs: Vec<String>,
    /// Keys of `files.exclude` whose value is exactly `true`.
    pub files_exclude: Vec<String>,
    /// Keys of `search.exclude` whose value is exactly `true`.
    pub search_exclude: Vec<String>,
    pub use_built_in_excludes: UseBuiltInExcludes,
    pub built_in_excludes: Vec<String>,
    pub include_hidden_files: bool,
    pub ignore_git_submodules: bool,
    pub root_folder: String,
    pub included_workspaces: Vec<String>,
    pub excluded_workspaces: Vec<String>,
    pub scan_mode: ScanMode,
    /// Not a user setting: `clippings scan --no-ignore` turns it off.
    pub respect_ignore_files: bool,
    /// `regex.commentAware`. See `comment_aware_active` for when it applies.
    pub comment_aware: bool,
    /// `regex.wholeWord`.
    pub whole_word: bool,
    /// `regex.wholeWordByTag`: a per-tag override of the whole-word choice.
    pub whole_word_by_tag: BTreeMap<String, bool>,
    /// `languages.customPatterns`.
    pub custom_patterns: Vec<CustomPattern>,
    /// Editor associations by language id, for `CustomPattern::language_ids`.
    pub language_associations: BTreeMap<String, LanguageAssociation>,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            tags: DEFAULT_TAGS.iter().map(|s| s.to_string()).collect(),
            regex: DEFAULT_REGEX.to_string(),
            regex_case_sensitive: true,
            sub_tag_regex: String::new(),
            enable_multi_line: false,
            tag_groups: BTreeMap::new(),
            include_globs: Vec::new(),
            exclude_globs: vec!["**/node_modules/*/**".to_string()],
            temp_include_globs: Vec::new(),
            temp_exclude_globs: Vec::new(),
            files_exclude: Vec::new(),
            search_exclude: Vec::new(),
            use_built_in_excludes: UseBuiltInExcludes::None,
            built_in_excludes: DEFAULT_BUILT_IN_EXCLUDES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            include_hidden_files: false,
            ignore_git_submodules: false,
            root_folder: String::new(),
            included_workspaces: Vec::new(),
            excluded_workspaces: Vec::new(),
            scan_mode: ScanMode::Workspace,
            respect_ignore_files: true,
            comment_aware: false,
            whole_word: false,
            whole_word_by_tag: BTreeMap::new(),
            custom_patterns: Vec::new(),
            language_associations: BTreeMap::new(),
        }
    }
}

impl CoreConfig {
    /// Tags to search for: `tags`, or `["TODO"]` when empty.
    pub fn effective_tags(&self) -> Vec<String> {
        if self.tags.is_empty() {
            vec!["TODO".to_string()]
        } else {
            self.tags.clone()
        }
    }

    /// The VS Code exclude keys that `use_built_in_excludes` pulls in.
    pub fn vscode_excludes(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self.use_built_in_excludes {
            UseBuiltInExcludes::None => {}
            UseBuiltInExcludes::FileExcludes => out.extend(self.files_exclude.iter().cloned()),
            UseBuiltInExcludes::SearchExcludes => out.extend(self.search_exclude.iter().cloned()),
            UseBuiltInExcludes::FileAndSearchExcludes => {
                out.extend(self.files_exclude.iter().cloned());
                out.extend(self.search_exclude.iter().cloned());
            }
        }
        out
    }

    /// Whether comment-aware detection runs: the setting is on and the regex
    /// is the default one. With any other regex the regex path runs as before.
    pub fn comment_aware_active(&self) -> bool {
        self.comment_aware && self.regex == DEFAULT_REGEX
    }

    /// The setting is on but has no effect, because the regex is not the default.
    pub fn comment_aware_ignored(&self) -> bool {
        self.comment_aware && !self.comment_aware_active()
    }

    /// Whether `tag` matches as a whole word: its `whole_word_by_tag` entry
    /// if present, else `true` under comment-aware detection, else `whole_word`.
    pub fn whole_word_for(&self, tag: &str) -> bool {
        match self.whole_word_by_tag.get(tag) {
            Some(&whole) => whole,
            None => self.comment_aware_active() || self.whole_word,
        }
    }

    /// Group name for a tag, if `tag_groups` maps it.
    pub fn group_of(&self, tag: &str) -> Option<&str> {
        self.tag_groups
            .iter()
            .find(|(_, tags)| tags.iter().any(|t| t == tag))
            .map(|(group, _)| group.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_aware_is_active_only_with_the_default_regex() {
        let on = CoreConfig {
            comment_aware: true,
            ..Default::default()
        };
        assert!(on.comment_aware_active());
        assert!(!CoreConfig::default().comment_aware_active());
        let custom = CoreConfig {
            comment_aware: true,
            regex: r"($TAGS)".into(),
            ..Default::default()
        };
        assert!(!custom.comment_aware_active());
        // The setting is on but does nothing: this is what the server's info line reports.
        assert!(custom.comment_aware_ignored());
        assert!(!on.comment_aware_ignored() && !CoreConfig::default().comment_aware_ignored());
        let off_custom = CoreConfig {
            regex: r"($TAGS)".into(),
            ..Default::default()
        };
        assert!(!off_custom.comment_aware_ignored());
    }

    #[test]
    fn whole_word_formula() {
        let mut c = CoreConfig::default();
        assert!(!c.whole_word_for("TODO"));
        c.whole_word = true;
        assert!(c.whole_word_for("TODO"));
        c.whole_word_by_tag.insert("TODO".into(), false);
        assert!(!c.whole_word_for("TODO") && c.whole_word_for("BUG"));
        let mut aware = CoreConfig {
            comment_aware: true,
            ..Default::default()
        };
        assert!(
            aware.whole_word_for("BUG"),
            "comment-aware implies whole-word"
        );
        aware.whole_word_by_tag.insert("BUG".into(), false);
        assert!(!aware.whole_word_for("BUG"), "the per-tag map wins");
    }

    #[test]
    fn defaults_match_todo_tree() {
        let c = CoreConfig::default();
        assert_eq!(
            c.tags,
            vec!["BUG", "HACK", "FIXME", "TODO", "XXX", "[ ]", "[x]"]
        );
        assert_eq!(c.regex, r"(//|#|<!--|;|/\*|^|^[ \t]*(-|\d+.))\s*($TAGS)");
        assert!(c.regex_case_sensitive);
        assert_eq!(c.exclude_globs, vec!["**/node_modules/*/**"]);
        assert_eq!(c.built_in_excludes.len(), 25);
        assert_eq!(c.scan_mode, ScanMode::Workspace);
    }

    #[test]
    fn deserializes_camel_case_with_defaults() {
        let c: CoreConfig = serde_json::from_str(
            r#"{"tags":["TODO"],"scanMode":"workspace only","useBuiltInExcludes":"file excludes","filesExclude":["**/.git"]}"#,
        )
        .unwrap();
        assert_eq!(c.tags, vec!["TODO"]);
        assert_eq!(c.scan_mode, ScanMode::WorkspaceOnly);
        assert_eq!(c.vscode_excludes(), vec!["**/.git"]);
        assert!(c.regex_case_sensitive);
    }

    #[test]
    fn empty_tags_mean_todo() {
        let c = CoreConfig {
            tags: vec![],
            ..Default::default()
        };
        assert_eq!(c.effective_tags(), vec!["TODO"]);
    }

    #[test]
    fn group_lookup() {
        let mut c = CoreConfig::default();
        c.tag_groups
            .insert("FIX".into(), vec!["FIXME".into(), "BUG".into()]);
        assert_eq!(c.group_of("BUG"), Some("FIX"));
        assert_eq!(c.group_of("TODO"), None);
    }
}
