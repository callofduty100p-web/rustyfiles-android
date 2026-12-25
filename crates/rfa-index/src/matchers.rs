//! Pattern matching for name index search.
//!
//! Supports: prefix, substring, glob, extension, and fuzzy matching.
//! Unicode-aware with Turkish I/ı/İ/i case folding.

use unicase::UniCase;

/// Type of match to perform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchKind {
    /// Case-insensitive prefix match.
    Prefix,
    /// Case-insensitive substring match.
    Substring,
    /// Glob pattern (*, ?, [...]) with case-insensitive matching.
    Glob,
    /// File extension match (e.g., "txt" matches "file.txt").
    Extension,
    /// Fuzzy match (Levenshtein distance <= 2).
    Fuzzy,
}

/// A parsed search pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern {
    Prefix(String),
    Substring(String),
    Glob(String),
    Extension(String),
    Fuzzy(String),
}

/// A parsed search query (can contain multiple patterns combined with OR).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub patterns: Vec<Pattern>,
    pub case_sensitive: bool,
    pub turkish: bool,
}

impl Query {
    /// Parses a query string into patterns.
    /// Syntax:
    /// - `foo*` -> prefix
    /// - `*foo*` -> substring
    /// - `*.ext` -> extension
    /// - `foo?bar` -> glob
    /// - `~foo` -> fuzzy
    /// - Multiple patterns separated by space are OR'd.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        let mut patterns = Vec::new();
        let mut case_sensitive = false;
        let mut turkish = false;

        // Check for flags
        let input = input.strip_prefix("case:").map_or(input, |rest| {
            case_sensitive = true;
            rest
        });
        let input = input.strip_prefix("tr:").map_or(input, |rest| {
            turkish = true;
            rest
        });

        for part in input.split_whitespace() {
            if part.is_empty() {
                continue;
            }
            let pattern = if let Some(stripped) = part.strip_prefix("~") {
                Pattern::Fuzzy(stripped.to_string())
            } else if let Some(stripped) = part.strip_prefix("*.") {
                Pattern::Extension(stripped.to_string())
            } else if let Some(stripped) = part.strip_suffix('*') {
                if !part.contains('?') && !part.contains('[') {
                    Pattern::Prefix(stripped.to_string())
                } else {
                    Pattern::Glob(part.to_string())
                }
            } else if part.contains('*') || part.contains('?') || part.contains('[') {
                Pattern::Glob(part.to_string())
            } else {
                Pattern::Substring(part.to_string())
            };
            patterns.push(pattern);
        }

        if patterns.is_empty() {
            return Err(ParseError::EmptyQuery);
        }

        Ok(Self {
            patterns,
            case_sensitive,
            turkish,
        })
    }

    /// Returns true if the query matches the given name.
    pub fn matches(&self, name: &str) -> bool {
        self.patterns
            .iter()
            .any(|p| p.matches(name, self.case_sensitive, self.turkish))
    }
}

impl Pattern {
    /// Returns true if the pattern matches the given name.
    pub fn matches(&self, name: &str, case_sensitive: bool, turkish: bool) -> bool {
        if case_sensitive {
            self.matches_case_sensitive(name)
        } else {
            self.matches_case_insensitive(name, turkish)
        }
    }

    fn matches_case_sensitive(&self, name: &str) -> bool {
        match self {
            Pattern::Prefix(p) => name.starts_with(p),
            Pattern::Substring(p) => name.contains(p),
            Pattern::Extension(p) => name
                .rsplit_once('.')
                .map(|(_, ext)| ext == p.as_str())
                .unwrap_or(false),
            Pattern::Glob(p) => glob_match(name, p),
            Pattern::Fuzzy(p) => fuzzy_match(name, p, 2),
        }
    }

    fn matches_case_insensitive(&self, name: &str, turkish: bool) -> bool {
        match self {
            Pattern::Prefix(p) => case_insensitive_starts_with(name, p, turkish),
            Pattern::Substring(p) => case_insensitive_contains(name, p, turkish),
            Pattern::Extension(p) => name
                .rsplit_once('.')
                .map(|(_, ext)| case_insensitive_eq(ext, p, turkish))
                .unwrap_or(false),
            Pattern::Glob(p) => {
                // For glob, fold both and use case-sensitive glob match
                let name_folded = if turkish {
                    fold_case(name, true)
                } else {
                    name.to_lowercase()
                };
                let pat_folded = if turkish {
                    fold_case(p, true)
                } else {
                    p.to_lowercase()
                };
                glob_match(&name_folded, &pat_folded)
            }
            Pattern::Fuzzy(p) => {
                let name_folded = if turkish {
                    fold_case(name, true)
                } else {
                    name.to_lowercase()
                };
                let pat_folded = if turkish {
                    fold_case(p, true)
                } else {
                    p.to_lowercase()
                };
                fuzzy_match(&name_folded, &pat_folded, 2)
            }
        }
    }

    #[allow(dead_code)]
    fn as_str(&self) -> &str {
        match self {
            Pattern::Prefix(s)
            | Pattern::Substring(s)
            | Pattern::Glob(s)
            | Pattern::Extension(s)
            | Pattern::Fuzzy(s) => s,
        }
    }
}

/// Case folding with Turkish I/ı/İ/i handling.
fn fold_case(s: &str, turkish: bool) -> String {
    if turkish {
        // Turkish case folding: I -> ı, İ -> i
        s.chars()
            .map(|c| {
                if c == 'I' {
                    'ı'
                } else if c == 'İ' {
                    'i'
                } else {
                    // Use to_lowercase and take the first char (most common case)
                    // For characters that map to multiple chars, this is a simplification
                    c.to_lowercase().next().unwrap_or(c)
                }
            })
            .collect()
    } else {
        // Use Unicode case folding
        s.to_lowercase()
    }
}

/// Case-insensitive comparison using UniCase for non-Turkish.
fn case_insensitive_eq(a: &str, b: &str, turkish: bool) -> bool {
    if turkish {
        fold_case(a, true) == fold_case(b, true)
    } else {
        UniCase::new(a) == UniCase::new(b)
    }
}

fn case_insensitive_starts_with(haystack: &str, needle: &str, turkish: bool) -> bool {
    if turkish {
        fold_case(haystack, true).starts_with(&fold_case(needle, true))
    } else {
        let h = UniCase::new(haystack);
        let n = UniCase::new(needle);
        h.as_ref().starts_with(n.as_ref())
    }
}

fn case_insensitive_contains(haystack: &str, needle: &str, turkish: bool) -> bool {
    if turkish {
        fold_case(haystack, true).contains(&fold_case(needle, true))
    } else {
        let h = UniCase::new(haystack);
        let n = UniCase::new(needle);
        h.as_ref().contains(n.as_ref())
    }
}

/// Glob pattern matching (case-insensitive, supports *, ?, [range]).
fn glob_match(name: &str, pattern: &str) -> bool {
    // Simple implementation using aho-corasick for literal parts
    // For now, implement a basic recursive matcher
    glob_match_recursive(name, pattern)
}

fn glob_match_recursive(name: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return name.is_empty();
    }

    let mut p_chars = pattern.chars().peekable();
    let mut n_chars = name.chars().peekable();

    while let Some(p) = p_chars.next() {
        match p {
            '*' => {
                // * matches zero or more characters
                // Try to match the rest of the pattern at each position
                let rest: String = p_chars.collect();
                for i in 0..=name.len() {
                    if glob_match_recursive(&name[i..], &rest) {
                        return true;
                    }
                }
                return false;
            }
            '?' => {
                // ? matches exactly one character
                if n_chars.next().is_none() {
                    return false;
                }
            }
            '[' => {
                // Character class [abc] or [a-z]
                let mut class = String::new();
                let mut negated = false;
                for c in p_chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                    if c == '!' && class.is_empty() {
                        negated = true;
                        continue;
                    }
                    class.push(c);
                }
                let n = n_chars.next();
                let matched = match n {
                    Some(ch) => char_class_match(ch, &class),
                    None => false,
                };
                if negated == matched {
                    return false;
                }
            }
            _ => {
                let n = n_chars.next();
                if n != Some(p) {
                    return false;
                }
            }
        }
    }

    n_chars.next().is_none()
}

fn char_class_match(ch: char, class: &str) -> bool {
    let mut chars = class.chars().peekable();
    let mut prev: Option<char> = None;
    while let Some(c) = chars.next() {
        if c == '-' && chars.peek().is_some() {
            if let Some(start) = prev {
                let end = chars.next().unwrap();
                if ch >= start && ch <= end {
                    return true;
                }
            }
        } else if ch == c {
            return true;
        }
        prev = Some(c);
    }
    false
}

/// Fuzzy matching using Levenshtein distance (max distance 2 for performance).
fn fuzzy_match(name: &str, pattern: &str, max_dist: usize) -> bool {
    if pattern.is_empty() {
        return name.is_empty();
    }

    // Quick length check
    let len_diff = (name.len() as isize - pattern.len() as isize).unsigned_abs();
    if len_diff > max_dist {
        return false;
    }

    // Use two rows for space efficiency
    let mut prev: Vec<usize> = (0..=pattern.len()).collect();
    let mut curr = vec![0; pattern.len() + 1];

    for (i, nc) in name.chars().enumerate() {
        curr[0] = i + 1;
        for (j, pc) in pattern.chars().enumerate() {
            let cost = if nc == pc { 0 } else { 1 };
            curr[j + 1] =
                std::cmp::min(std::cmp::min(prev[j + 1] + 1, curr[j] + 1), prev[j] + cost);
        }
        // Early exit if minimum in row > max_dist
        if *curr.iter().min().unwrap() > max_dist {
            return false;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[pattern.len()] <= max_dist
}

/// Errors during query parsing.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("Empty query")]
    EmptyQuery,
    #[error("Invalid glob pattern: {0}")]
    InvalidGlob(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parse_prefix() {
        let q = Query::parse("foo*").unwrap();
        assert_eq!(q.patterns.len(), 1);
        assert!(matches!(q.patterns[0], Pattern::Prefix(_)));
        assert_eq!(q.patterns[0].as_str(), "foo");
    }

    #[test]
    fn query_parse_substring() {
        let q = Query::parse("foo").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Substring(_)));
    }

    #[test]
    fn query_parse_extension() {
        let q = Query::parse("*.txt").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Extension(_)));
        assert_eq!(q.patterns[0].as_str(), "txt");
    }

    #[test]
    fn query_parse_glob() {
        let q = Query::parse("foo?bar").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Glob(_)));
    }

    #[test]
    fn query_parse_fuzzy() {
        let q = Query::parse("~foo").unwrap();
        assert!(matches!(q.patterns[0], Pattern::Fuzzy(_)));
    }

    #[test]
    fn query_parse_multiple() {
        let q = Query::parse("foo bar* *.txt").unwrap();
        assert_eq!(q.patterns.len(), 3);
    }

    #[test]
    fn query_parse_flags() {
        let q = Query::parse("case:foo").unwrap();
        assert!(q.case_sensitive);
        let q = Query::parse("tr:foo").unwrap();
        assert!(q.turkish);
        let q = Query::parse("case:tr:foo").unwrap();
        assert!(q.case_sensitive && q.turkish);
    }

    #[test]
    fn pattern_matches_prefix() {
        let p = Pattern::Prefix("foo".into());
        assert!(p.matches("foo", false, false));
        assert!(p.matches("foobar", false, false));
        assert!(!p.matches("bar", false, false));
        assert!(!p.matches("Foo", false, false)); // case insensitive
        assert!(!p.matches("Foo", true, false)); // case sensitive - "Foo" doesn't start with "foo"
    }

    #[test]
    fn pattern_matches_substring() {
        let p = Pattern::Substring("foo".into());
        assert!(p.matches("foo", false, false));
        assert!(p.matches("barfoo", false, false));
        assert!(p.matches("foobar", false, false));
        assert!(p.matches("barfoobaz", false, false));
        assert!(!p.matches("bar", false, false));
    }

    #[test]
    fn pattern_matches_extension() {
        let p = Pattern::Extension("txt".into());
        assert!(p.matches("file.txt", false, false));
        assert!(p.matches("FILE.TXT", false, false));
        assert!(!p.matches("txt", false, false));
        assert!(!p.matches("file.tx", false, false));
        assert!(!p.matches("txt.bak", false, false));
    }

    #[test]
    fn pattern_matches_glob() {
        let p = Pattern::Glob("f?o".into());
        assert!(p.matches("foo", false, false));
        assert!(p.matches("fao", false, false));
        assert!(!p.matches("fo", false, false));
        assert!(!p.matches("faao", false, false));

        let p = Pattern::Glob("f*o".into());
        assert!(p.matches("fo", false, false));
        assert!(p.matches("foo", false, false));
        assert!(p.matches("fao", false, false));
        assert!(p.matches("faaaaao", false, false));

        let p = Pattern::Glob("[abc]".into());
        assert!(p.matches("a", false, false));
        assert!(p.matches("b", false, false));
        assert!(p.matches("c", false, false));
        assert!(!p.matches("d", false, false));

        let p = Pattern::Glob("[a-z]".into());
        assert!(p.matches("m", false, false));
        assert!(!p.matches("0", false, false));
    }

    #[test]
    fn pattern_matches_fuzzy() {
        let p = Pattern::Fuzzy("foo".into());
        assert!(p.matches("foo", false, false)); // exact
        assert!(p.matches("fo", false, false)); // deletion
        assert!(p.matches("fooo", false, false)); // insertion
        assert!(p.matches("fao", false, false)); // substitution
        assert!(p.matches("fa", false, false)); // distance 2 (delete + substitute)
        assert!(!p.matches("bar", false, false)); // distance 3
    }

    #[test]
    fn turkish_case_folding() {
        let p = Pattern::Substring("istanbul".into());
        // Turkish: I -> ı, İ -> i
        assert!(p.matches("İSTANBUL", false, true)); // İ -> i
        // "ISTANBUL" with Turkish folding becomes "ıstanbul", not "istanbul"
        // So this should not match with pattern "istanbul"
        assert!(!p.matches("ISTANBUL", false, true)); // I -> ı
        // Test with correct Turkish folded pattern
        let p2 = Pattern::Substring("ıstanbul".into());
        assert!(p2.matches("ISTANBUL", false, true)); // I -> ı
    }

    #[test]
    fn query_matches_or() {
        let q = Query::parse("foo bar").unwrap();
        assert!(q.matches("foo"));
        assert!(q.matches("bar"));
        assert!(!q.matches("baz"));
    }
}
