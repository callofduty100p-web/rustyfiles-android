//! Small, dependency-free glob matcher for backup include/exclude patterns.
//!
//! Supported syntax (applied to `/`-separated relative paths):
//! - `*` matches any run of characters except `/`.
//! - `**` matches any run of characters including `/`; `**/` also matches zero directories.
//! - `?` matches one character except `/`.
//! - Every other character matches itself (case-sensitive).
//!
//! A pattern without `/` is matched against the file or directory base name at any depth
//! (for example `*.tmp` excludes temp files everywhere). A pattern containing `/` is matched
//! against the full relative path (for example `docs/**/*.pdf`).

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Star,
    DoubleStar,
    AnyChar,
    Literal(char),
}

#[derive(Debug, Clone)]
struct Pattern {
    tokens: Vec<Token>,
    basename_only: bool,
}

impl Pattern {
    fn parse(raw: &str) -> Option<Self> {
        let mut source = raw.trim();
        while let Some(rest) = source.strip_prefix("./") {
            source = rest;
        }
        while let Some(rest) = source.strip_suffix('/') {
            source = rest;
        }
        if source.is_empty() {
            return None;
        }
        let basename_only = !source.contains('/');
        let chars: Vec<char> = source.chars().collect();
        let mut tokens = Vec::with_capacity(chars.len());
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '*' => {
                    if i + 1 < chars.len() && chars[i + 1] == '*' {
                        while i < chars.len() && chars[i] == '*' {
                            i += 1;
                        }
                        tokens.push(Token::DoubleStar);
                    } else {
                        i += 1;
                        tokens.push(Token::Star);
                    }
                }
                '?' => {
                    i += 1;
                    tokens.push(Token::AnyChar);
                }
                other => {
                    i += 1;
                    tokens.push(Token::Literal(other));
                }
            }
        }
        Some(Self {
            tokens,
            basename_only,
        })
    }

    fn matches(&self, rel_path: &str) -> bool {
        if self.basename_only {
            let base = rel_path.rsplit('/').next().unwrap_or(rel_path);
            tokens_match(&self.tokens, base)
        } else {
            tokens_match(&self.tokens, rel_path)
        }
    }
}

fn tokens_match(tokens: &[Token], text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let pn = tokens.len();
    let tn = chars.len();
    // dp[pi][ti] = tokens[pi..] matches chars[ti..]
    let mut dp = vec![vec![false; tn + 1]; pn + 1];
    dp[pn][tn] = true;
    for pi in (0..pn).rev() {
        for ti in (0..=tn).rev() {
            dp[pi][ti] = match &tokens[pi] {
                Token::Literal(expected) => {
                    ti < tn && chars[ti] == *expected && dp[pi + 1][ti + 1]
                }
                Token::AnyChar => ti < tn && chars[ti] != '/' && dp[pi + 1][ti + 1],
                Token::Star => {
                    dp[pi + 1][ti] || (ti < tn && chars[ti] != '/' && dp[pi][ti + 1])
                }
                Token::DoubleStar => {
                    if matches!(tokens.get(pi + 1), Some(Token::Literal('/'))) {
                        // `**/` matches zero directories or any prefix ending at a `/`.
                        let mut matched = dp[pi + 2][ti];
                        if !matched {
                            let mut j = ti;
                            while j < tn {
                                if chars[j] == '/' && dp[pi + 2][j + 1] {
                                    matched = true;
                                    break;
                                }
                                j += 1;
                            }
                        }
                        matched
                    } else {
                        dp[pi + 1][ti] || (ti < tn && dp[pi][ti + 1])
                    }
                }
            };
        }
    }
    dp[0][0]
}

/// Compiled include/exclude patterns for one backup profile.
#[derive(Debug, Clone)]
pub struct PatternSet {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl PatternSet {
    /// Compiles patterns. Blank patterns are ignored.
    pub fn new(include: &[String], exclude: &[String]) -> Self {
        Self {
            include: include.iter().filter_map(|p| Pattern::parse(p)).collect(),
            exclude: exclude.iter().filter_map(|p| Pattern::parse(p)).collect(),
        }
    }

    /// True when `rel_path` matches any exclude pattern.
    pub fn is_excluded(&self, rel_path: &str, _is_dir: bool) -> bool {
        self.exclude.iter().any(|pattern| pattern.matches(rel_path))
    }

    /// True when the include list is empty or `rel_path` matches an include pattern.
    pub fn is_included(&self, rel_path: &str, _is_dir: bool) -> bool {
        self.include.is_empty() || self.include.iter().any(|pattern| pattern.matches(rel_path))
    }

    /// True when a regular file at `rel_path` should be backed up/synced.
    pub fn accepts_file(&self, rel_path: &str) -> bool {
        !self.is_excluded(rel_path, false) && self.is_included(rel_path, false)
    }

    /// True when the scanner may descend into the directory at `rel_path`.
    ///
    /// Include patterns are not used to prune directories because children may still match.
    pub fn should_descend(&self, rel_dir: &str) -> bool {
        !self.is_excluded(rel_dir, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_patterns_match_expected_paths() {
        let set = PatternSet::new(&[], &["*.tmp".into(), "cache".into(), ".hidden/**".into()]);
        assert!(set.is_excluded("a.tmp", false));
        assert!(set.is_excluded("dir/sub/a.tmp", false));
        assert!(set.is_excluded("cache", true));
        assert!(set.is_excluded("deep/cache", true));
        assert!(set.is_excluded(".hidden/x/y.bin", false));
        assert!(!set.is_excluded(".hidden", true));
        assert!(!set.is_excluded("a.txt", false));
        assert!(!set.is_excluded("dir/tmp/a.bin", false));
    }

    #[test]
    fn include_patterns_filter_files() {
        let set = PatternSet::new(
            &["*.jpg".into(), "docs/**/*.pdf".into(), "notes.txt".into()],
            &["*.tmp".into()],
        );
        assert!(set.accepts_file("photo.jpg"));
        assert!(!set.accepts_file("trip/photo.JPG"), "case sensitive");
        assert!(set.accepts_file("docs/a.pdf"));
        assert!(set.accepts_file("docs/sub/deep/a.pdf"));
        assert!(set.accepts_file("notes.txt"));
        assert!(!set.accepts_file("notes.md"));
        assert!(!set.accepts_file("other/a.pdf"));
        assert!(!set.accepts_file("docs/a.tmp"));
    }

    #[test]
    fn globstar_and_question_mark() {
        let set = PatternSet::new(&["**/*.rs".into(), "src/?.txt".into(), "a/**/b.txt".into()], &[]);
        assert!(set.accepts_file("main.rs"));
        assert!(set.accepts_file("src/lib/main.rs"));
        assert!(set.accepts_file("src/a.txt"));
        assert!(!set.accepts_file("src/ab.txt"));
        assert!(set.accepts_file("a/b.txt"));
        assert!(set.accepts_file("a/x/y/b.txt"));
        assert!(!set.accepts_file("a/x/y/c.txt"));
        // `*` must not cross `/`.
        let flat = PatternSet::new(&["src/*.txt".into()], &[]);
        assert!(flat.accepts_file("src/a.txt"));
        assert!(!flat.accepts_file("src/sub/a.txt"));
        // `**` alone matches everything.
        let all = PatternSet::new(&["**".into()], &[]);
        assert!(all.accepts_file("a/b/c"));
    }

    #[test]
    fn directory_pruning() {
        let set = PatternSet::new(&[], &["build/*".into(), "node_modules".into()]);
        assert!(!set.should_descend("node_modules"));
        assert!(!set.should_descend("app/node_modules"));
        // build itself is not excluded by `build/*`; its children are.
        assert!(set.should_descend("build"));
        assert!(set.is_excluded("build/out.o", false));
        assert!(!set.is_excluded("build/nested/out.o", false));
    }
}
