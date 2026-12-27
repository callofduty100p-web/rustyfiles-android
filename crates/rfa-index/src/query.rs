//! Structured search query engine for P5 (name patterns + metadata filters).
//!
//! Supports substring, wildcard/glob (`*`, `?`, `[abc]`, `[a-z]`), simple regex
//! (via the workspace's existing `regex` crate), extension lists, kind, size and
//! modified-date ranges, hidden/empty options, basic AND/OR combination, plus
//! deterministic scoring/ranking helpers. It operates on [`SearchCandidate`]
//! values so it can be used over the name index, analyzer or cleanup scanners
//! without touching disk on the caller's thread.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

/// How a single name clause should be interpreted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NameMatchMode {
    /// `re:` prefix -> regex, wildcard characters -> wildcard, otherwise substring.
    #[default]
    Auto,
    /// Case handling follows [`SearchQuery::case_sensitive`].
    Substring,
    /// Glob syntax: `*`, `?` and `[...]` character classes.
    Wildcard,
    /// Regular expression compiled with the `regex` crate.
    Regex,
    /// Whole-name equality.
    Exact,
}

/// Basic boolean combination for clauses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoolOp {
    #[default]
    And,
    Or,
}

/// Kind filter for candidates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KindFilter {
    #[default]
    Any,
    Files,
    Folders,
}

impl KindFilter {
    pub fn allows(self, is_dir: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Files => !is_dir,
            Self::Folders => is_dir,
        }
    }
}

/// One name-matching clause.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameClause {
    pub pattern: String,
    pub mode: NameMatchMode,
}

impl NameClause {
    pub fn new(pattern: impl Into<String>, mode: NameMatchMode) -> Self {
        Self {
            pattern: pattern.into(),
            mode,
        }
    }
}

/// Metadata filters. Lists are normalized (lowercase, no leading dot) on compile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilter {
    /// If non-empty, only files with one of these extensions match.
    pub extensions: Vec<String>,
    /// Files with any of these extensions are excluded.
    pub exclude_extensions: Vec<String>,
    pub kind: KindFilter,
    /// Inclusive minimum size in bytes.
    pub min_size: Option<u64>,
    /// Inclusive maximum size in bytes.
    pub max_size: Option<u64>,
    /// Inclusive lower bound on modified time (Unix ms).
    pub modified_after_ms: Option<i64>,
    /// Inclusive upper bound on modified time (Unix ms).
    pub modified_before_ms: Option<i64>,
    /// Include hidden entries (default false).
    pub include_hidden: bool,
    /// Include zero-byte files / candidates marked empty (default true).
    pub include_empty: bool,
}

impl Default for SearchFilter {
    fn default() -> Self {
        Self {
            extensions: Vec::new(),
            exclude_extensions: Vec::new(),
            kind: KindFilter::Any,
            min_size: None,
            max_size: None,
            modified_after_ms: None,
            modified_before_ms: None,
            include_hidden: false,
            include_empty: true,
        }
    }
}

impl SearchFilter {
    pub fn with_extensions<I, S>(mut self, exts: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.extensions = exts.into_iter().map(Into::into).collect();
        self
    }

    pub fn validate(&self) -> Result<(), QueryError> {
        if let (Some(min), Some(max)) = (self.min_size, self.max_size)
            && min > max
        {
            return Err(QueryError::InvalidSizeRange { min, max });
        }
        if let (Some(after_ms), Some(before_ms)) = (self.modified_after_ms, self.modified_before_ms)
            && after_ms > before_ms
        {
            return Err(QueryError::InvalidDateRange {
                after_ms,
                before_ms,
            });
        }
        Ok(())
    }
}

/// Entry metadata handed to the query engine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchCandidate {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified_ms: Option<i64>,
    pub is_dir: bool,
    pub is_hidden: bool,
    /// Set for empty folders or callers that already know emptiness.
    pub is_empty: bool,
}

impl SearchCandidate {
    pub fn file(name: impl Into<String>, path: impl Into<String>, size: u64) -> Self {
        Self {
            name: name.into(),
            path: path.into(),
            size,
            modified_ms: None,
            is_dir: false,
            is_hidden: false,
            is_empty: size == 0,
        }
    }

    pub fn dir(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: path.into(),
            size: 0,
            modified_ms: None,
            is_dir: true,
            is_hidden: false,
            is_empty: false,
        }
    }

    pub fn with_modified(mut self, modified_ms: i64) -> Self {
        self.modified_ms = Some(modified_ms);
        self
    }

    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.is_hidden = hidden;
        self
    }

    pub fn with_empty(mut self, empty: bool) -> Self {
        self.is_empty = empty;
        self
    }

    pub fn is_effectively_empty(&self) -> bool {
        self.is_empty || (!self.is_dir && self.size == 0)
    }
}

/// User-facing search query: name clauses + metadata filter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub clauses: Vec<NameClause>,
    pub combine: BoolOp,
    pub case_sensitive: bool,
    pub filter: SearchFilter,
}

impl SearchQuery {
    pub fn new(pattern: impl Into<String>, mode: NameMatchMode) -> Self {
        Self {
            clauses: vec![NameClause::new(pattern, mode)],
            combine: BoolOp::And,
            case_sensitive: false,
            filter: SearchFilter::default(),
        }
    }

    pub fn auto(pattern: impl Into<String>) -> Self {
        Self::new(pattern, NameMatchMode::Auto)
    }
    pub fn substring(pattern: impl Into<String>) -> Self {
        Self::new(pattern, NameMatchMode::Substring)
    }
    pub fn wildcard(pattern: impl Into<String>) -> Self {
        Self::new(pattern, NameMatchMode::Wildcard)
    }
    pub fn regex(pattern: impl Into<String>) -> Self {
        Self::new(pattern, NameMatchMode::Regex)
    }
    pub fn exact(pattern: impl Into<String>) -> Self {
        Self::new(pattern, NameMatchMode::Exact)
    }

    pub fn with_filter(mut self, filter: SearchFilter) -> Self {
        self.filter = filter;
        self
    }

    pub fn with_case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = case_sensitive;
        self
    }

    pub fn with_combine(mut self, combine: BoolOp) -> Self {
        self.combine = combine;
        self
    }

    /// Adds a clause and sets the combination to AND.
    pub fn and(mut self, pattern: impl Into<String>, mode: NameMatchMode) -> Self {
        self.clauses.push(NameClause::new(pattern, mode));
        self.combine = BoolOp::And;
        self
    }

    /// Adds a clause and sets the combination to OR.
    pub fn or(mut self, pattern: impl Into<String>, mode: NameMatchMode) -> Self {
        self.clauses.push(NameClause::new(pattern, mode));
        self.combine = BoolOp::Or;
        self
    }

    /// Compiles and validates the query once for repeated matching/ranking.
    pub fn compile(&self) -> Result<CompiledQuery, QueryError> {
        if self.clauses.is_empty() {
            return Err(QueryError::EmptyPattern);
        }
        let mut filter = self.filter.clone();
        filter.validate()?;
        filter.extensions = normalize_extensions(&filter.extensions);
        filter.exclude_extensions = normalize_extensions(&filter.exclude_extensions);

        let mut clauses = Vec::with_capacity(self.clauses.len());
        for clause in &self.clauses {
            if clause.pattern.is_empty() || clause.pattern.trim().is_empty() {
                return Err(QueryError::EmptyPattern);
            }
            clauses.push(CompiledClause::compile(clause, self.case_sensitive)?);
        }
        Ok(CompiledQuery {
            clauses,
            combine: self.combine,
            case_sensitive: self.case_sensitive,
            filter,
        })
    }

    pub fn matches_name(&self, name: &str) -> Result<bool, QueryError> {
        Ok(self.compile()?.matches_name(name))
    }

    pub fn matches(&self, candidate: &SearchCandidate) -> Result<bool, QueryError> {
        Ok(self.compile()?.matches(candidate))
    }
}

/// Typed query errors.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum QueryError {
    #[error("empty query pattern")]
    EmptyPattern,
    #[error("invalid wildcard pattern: {0}")]
    InvalidWildcard(String),
    #[error("invalid regular expression: {0}")]
    InvalidRegex(String),
    #[error("invalid size range: min {min} > max {max}")]
    InvalidSizeRange { min: u64, max: u64 },
    #[error("invalid date range: after {after_ms} > before {before_ms}")]
    InvalidDateRange { after_ms: i64, before_ms: i64 },
}

#[derive(Clone, Debug)]
enum WildcardToken {
    Literal(char),
    AnyChar,
    AnySeq,
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

#[derive(Clone, Debug)]
enum CompiledClause {
    Substring {
        needle: String,
        fold: bool,
    },
    Exact {
        needle: String,
        fold: bool,
    },
    Wildcard {
        tokens: Vec<WildcardToken>,
        fold: bool,
    },
    Regex {
        regex: Regex,
    },
}

impl CompiledClause {
    fn compile(clause: &NameClause, case_sensitive: bool) -> Result<Self, QueryError> {
        let (mode, pattern) = resolve_mode(clause.mode, &clause.pattern)?;
        if pattern.is_empty() || pattern.trim().is_empty() {
            return Err(QueryError::EmptyPattern);
        }
        let fold = !case_sensitive;
        match mode {
            NameMatchMode::Substring => Ok(Self::Substring {
                needle: if fold {
                    pattern.to_lowercase()
                } else {
                    pattern.to_string()
                },
                fold,
            }),
            NameMatchMode::Exact => Ok(Self::Exact {
                needle: if fold {
                    pattern.to_lowercase()
                } else {
                    pattern.to_string()
                },
                fold,
            }),
            NameMatchMode::Wildcard => Ok(Self::Wildcard {
                tokens: parse_wildcard(pattern)?,
                fold,
            }),
            NameMatchMode::Regex => {
                let regex = RegexBuilder::new(pattern)
                    .case_insensitive(!case_sensitive)
                    .size_limit(1 << 20)
                    .dfa_size_limit(1 << 20)
                    .build()
                    .map_err(|e| QueryError::InvalidRegex(e.to_string()))?;
                Ok(Self::Regex { regex })
            }
            NameMatchMode::Auto => unreachable!("resolve_mode removes Auto"),
        }
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Self::Substring { needle, fold } => {
                if *fold {
                    name.to_lowercase().contains(needle)
                } else {
                    name.contains(needle)
                }
            }
            Self::Exact { needle, fold } => {
                if *fold {
                    name.to_lowercase() == *needle
                } else {
                    name == needle
                }
            }
            Self::Wildcard { tokens, fold } => wildcard_matches(name, tokens, *fold),
            Self::Regex { regex } => regex.is_match(name),
        }
    }

    fn quality(&self, name: &str) -> i64 {
        match self {
            Self::Substring { needle, fold } => {
                let hay = if *fold {
                    name.to_lowercase()
                } else {
                    name.to_string()
                };
                if hay == *needle {
                    1000
                } else if hay.starts_with(needle.as_str()) {
                    750
                } else {
                    500
                }
            }
            Self::Exact { .. } => 1000,
            Self::Wildcard { tokens, fold } => {
                let has_magic = tokens
                    .iter()
                    .any(|t| !matches!(t, WildcardToken::Literal(_)));
                if has_magic {
                    350
                } else {
                    let lit: String = tokens
                        .iter()
                        .filter_map(|t| match t {
                            WildcardToken::Literal(c) => Some(*c),
                            _ => None,
                        })
                        .collect();
                    if name == lit || (*fold && name.to_lowercase() == lit.to_lowercase()) {
                        1000
                    } else {
                        350
                    }
                }
            }
            Self::Regex { regex } => match regex.find(name) {
                Some(m) if m.start() == 0 && m.end() == name.len() => 600,
                _ => 350,
            },
        }
    }
}

fn resolve_mode(mode: NameMatchMode, pattern: &str) -> Result<(NameMatchMode, &str), QueryError> {
    if mode != NameMatchMode::Auto {
        return Ok((mode, pattern));
    }
    if let Some(rest) = pattern.strip_prefix("re:") {
        if rest.is_empty() {
            return Err(QueryError::EmptyPattern);
        }
        return Ok((NameMatchMode::Regex, rest));
    }
    if pattern.contains('*') || pattern.contains('?') || pattern.contains('[') {
        Ok((NameMatchMode::Wildcard, pattern))
    } else {
        Ok((NameMatchMode::Substring, pattern))
    }
}

fn parse_wildcard(pattern: &str) -> Result<Vec<WildcardToken>, QueryError> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => {
                if !matches!(tokens.last(), Some(WildcardToken::AnySeq)) {
                    tokens.push(WildcardToken::AnySeq);
                }
                i += 1;
            }
            '?' => {
                tokens.push(WildcardToken::AnyChar);
                i += 1;
            }
            '[' => {
                let mut j = i + 1;
                let mut negated = false;
                if j < chars.len() && (chars[j] == '!' || chars[j] == '^') {
                    negated = true;
                    j += 1;
                }
                let start = j;
                while j < chars.len() && chars[j] != ']' {
                    j += 1;
                }
                if j >= chars.len() {
                    return Err(QueryError::InvalidWildcard(
                        "unclosed character class".into(),
                    ));
                }
                let class = &chars[start..j];
                if class.is_empty() {
                    return Err(QueryError::InvalidWildcard("empty character class".into()));
                }
                let mut ranges = Vec::new();
                let mut k = 0;
                while k < class.len() {
                    if k + 2 < class.len() && class[k + 1] == '-' {
                        if class[k] > class[k + 2] {
                            return Err(QueryError::InvalidWildcard(
                                "character class range out of order".into(),
                            ));
                        }
                        ranges.push((class[k], class[k + 2]));
                        k += 3;
                    } else {
                        ranges.push((class[k], class[k]));
                        k += 1;
                    }
                }
                tokens.push(WildcardToken::Class { negated, ranges });
                i = j + 1;
            }
            c => {
                tokens.push(WildcardToken::Literal(c));
                i += 1;
            }
        }
    }
    Ok(tokens)
}

fn chars_eq(a: char, b: char, fold: bool) -> bool {
    if a == b {
        return true;
    }
    if !fold {
        return false;
    }
    a.to_lowercase().eq(b.to_lowercase())
}

fn token_matches(tok: &WildcardToken, c: char, fold: bool) -> bool {
    match tok {
        WildcardToken::Literal(lit) => chars_eq(c, *lit, fold),
        WildcardToken::AnyChar | WildcardToken::AnySeq => true,
        WildcardToken::Class { negated, ranges } => {
            let cf = if fold {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                c
            };
            let hit = ranges.iter().any(|&(lo, hi)| {
                if fold {
                    let l = lo.to_lowercase().next().unwrap_or(lo);
                    let h = hi.to_lowercase().next().unwrap_or(hi);
                    cf >= l && cf <= h
                } else {
                    cf >= lo && cf <= hi
                }
            });
            if *negated { !hit } else { hit }
        }
    }
}

fn wildcard_matches(name: &str, tokens: &[WildcardToken], fold: bool) -> bool {
    let text: Vec<char> = name.chars().collect();
    let n = text.len();
    let mut dp = vec![false; n + 1];
    dp[0] = true;
    for tok in tokens {
        let mut next = vec![false; n + 1];
        if matches!(tok, WildcardToken::AnySeq) {
            let mut any = false;
            for j in 0..=n {
                any |= dp[j];
                next[j] = any;
            }
        } else {
            for j in 1..=n {
                if dp[j - 1] && token_matches(tok, text[j - 1], fold) {
                    next[j] = true;
                }
            }
        }
        dp = next;
    }
    dp[n]
}

fn normalize_extensions(exts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for ext in exts {
        let norm = ext.trim().trim_start_matches('.').to_lowercase();
        if !norm.is_empty() && !out.contains(&norm) {
            out.push(norm);
        }
    }
    out
}

/// Extension of a file name, lowercased, without the dot. Dotfiles without an
/// additional dot have no extension.
pub fn candidate_extension_lower(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_lowercase())
}

/// Validated, compiled query.
#[derive(Clone, Debug)]
pub struct CompiledQuery {
    clauses: Vec<CompiledClause>,
    combine: BoolOp,
    case_sensitive: bool,
    filter: SearchFilter,
}

impl CompiledQuery {
    pub fn filter(&self) -> &SearchFilter {
        &self.filter
    }

    pub fn combine(&self) -> BoolOp {
        self.combine
    }

    pub fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }

    pub fn matches_name(&self, name: &str) -> bool {
        match self.combine {
            BoolOp::And => self.clauses.iter().all(|c| c.matches(name)),
            BoolOp::Or => self.clauses.iter().any(|c| c.matches(name)),
        }
    }

    pub fn filter_matches(&self, item: &SearchCandidate) -> bool {
        let f = &self.filter;
        if item.is_hidden && !f.include_hidden {
            return false;
        }
        if !f.include_empty && item.is_effectively_empty() {
            return false;
        }
        if !f.kind.allows(item.is_dir) {
            return false;
        }
        let ext = candidate_extension_lower(&item.name);
        if !f.extensions.is_empty() {
            match &ext {
                Some(e) if f.extensions.iter().any(|want| want == e) => {}
                _ => return false,
            }
        }
        if let Some(e) = &ext
            && f.exclude_extensions.iter().any(|skip| skip == e)
        {
            return false;
        }
        if let Some(min) = f.min_size
            && item.size < min
        {
            return false;
        }
        if let Some(max) = f.max_size
            && item.size > max
        {
            return false;
        }
        if f.modified_after_ms.is_some() || f.modified_before_ms.is_some() {
            let Some(ms) = item.modified_ms else {
                return false;
            };
            if let Some(after_ms) = f.modified_after_ms
                && ms < after_ms
            {
                return false;
            }
            if let Some(before_ms) = f.modified_before_ms
                && ms > before_ms
            {
                return false;
            }
        }
        true
    }

    pub fn matches(&self, item: &SearchCandidate) -> bool {
        self.filter_matches(item) && self.matches_name(&item.name)
    }

    /// Returns a deterministic score (higher is better), or `None` if no match.
    pub fn score(&self, item: &SearchCandidate) -> Option<i64> {
        if !self.filter_matches(item) {
            return None;
        }
        let qualities: Vec<i64> = self
            .clauses
            .iter()
            .filter(|c| c.matches(&item.name))
            .map(|c| c.quality(&item.name))
            .collect();
        let base = match self.combine {
            BoolOp::And => {
                if qualities.len() != self.clauses.len() {
                    return None;
                }
                qualities.iter().sum::<i64>()
            }
            BoolOp::Or => {
                if qualities.is_empty() {
                    return None;
                }
                *qualities.iter().max().unwrap_or(&0)
            }
        };
        let name_len = item.name.chars().count().min(100) as i64;
        let depth = item.path.matches('/').count();
        let depth_bonus = 50i64
            .saturating_sub((depth as i64).saturating_mul(5))
            .max(0);
        Some(base + (100 - name_len) + depth_bonus)
    }

    /// Ranks matching candidates by score descending, then path/name ascending.
    pub fn rank<'a>(
        &self,
        candidates: impl IntoIterator<Item = &'a SearchCandidate>,
    ) -> Vec<RankedCandidate<'a>> {
        let mut ranked: Vec<RankedCandidate<'a>> = candidates
            .into_iter()
            .filter_map(|candidate| {
                self.score(candidate)
                    .map(|score| RankedCandidate { candidate, score })
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.candidate.path.cmp(&b.candidate.path))
                .then_with(|| a.candidate.name.cmp(&b.candidate.name))
        });
        ranked
    }
}

/// A candidate with its computed ranking score.
#[derive(Clone, Debug)]
pub struct RankedCandidate<'a> {
    pub candidate: &'a SearchCandidate,
    pub score: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str) -> SearchCandidate {
        SearchCandidate::file(name, format!("dir/{name}"), 100)
    }

    #[test]
    fn substring_is_case_insensitive_by_default() {
        let q = SearchQuery::substring("report").compile().unwrap();
        assert!(q.matches(&f("Annual_Report.pdf")));
        assert!(!q.matches(&f("notes.txt")));
        let cs = SearchQuery::substring("report")
            .with_case_sensitive(true)
            .compile()
            .unwrap();
        assert!(!cs.matches(&f("Annual_Report.pdf")));
    }

    #[test]
    fn wildcard_glob_supports_star_question_and_classes() {
        let q = SearchQuery::wildcard("img_??.[pj]*").compile().unwrap();
        assert!(q.matches(&f("img_01.png")));
        assert!(q.matches(&f("IMG_99.JPG")));
        assert!(!q.matches(&f("img_1.png")));
        let class = SearchQuery::wildcard("[a-c]at.txt").compile().unwrap();
        assert!(class.matches(&f("bat.txt")));
        assert!(!class.matches(&f("dat.txt")));
        let neg = SearchQuery::wildcard("[!0-9]*.log").compile().unwrap();
        assert!(neg.matches(&f("abc.log")));
        assert!(!neg.matches(&f("1abc.log")));
    }

    #[test]
    fn regex_simple_and_errors() {
        let q = SearchQuery::regex(r"^photo_\d{4}\.(jpg|png)$")
            .compile()
            .unwrap();
        assert!(q.matches(&f("photo_2024.jpg")));
        assert!(!q.matches(&f("photo_24.jpg")));
        let auto = SearchQuery::auto("re:^a+$").compile().unwrap();
        assert!(auto.matches(&f("aaa")));
        assert!(matches!(
            SearchQuery::regex("(").compile(),
            Err(QueryError::InvalidRegex(_))
        ));
        assert!(matches!(
            SearchQuery::wildcard("[abc").compile(),
            Err(QueryError::InvalidWildcard(_))
        ));
        assert!(matches!(
            SearchQuery::substring("").compile(),
            Err(QueryError::EmptyPattern)
        ));
    }

    #[test]
    fn filter_extensions_kind_size_date_hidden_empty() {
        let filter = SearchFilter {
            extensions: vec![".TXT".into(), "md".into()],
            exclude_extensions: vec!["md".into()],
            kind: KindFilter::Files,
            min_size: Some(10),
            max_size: Some(100),
            modified_after_ms: Some(1_000),
            modified_before_ms: Some(2_000),
            include_hidden: false,
            include_empty: true,
        };
        let q = SearchQuery::substring("a")
            .with_filter(filter)
            .compile()
            .unwrap();
        let mut good = SearchCandidate::file("a.txt", "p/a.txt", 50).with_modified(1_500);
        assert!(q.matches(&good));
        assert!(!q.filter_matches(&SearchCandidate::dir("a", "p/a")));
        let mut hidden = good.clone();
        hidden.is_hidden = true;
        assert!(!q.matches(&hidden));
        let mut wrong_ext = good.clone();
        wrong_ext.name = "a.md".into();
        assert!(!q.filter_matches(&wrong_ext));
        let mut small = good.clone();
        small.size = 5;
        assert!(!q.filter_matches(&small));
        let mut old = good.clone();
        old.modified_ms = Some(500);
        assert!(!q.filter_matches(&old));
        let mut no_date = good.clone();
        no_date.modified_ms = None;
        assert!(!q.filter_matches(&no_date));
        good.size = 50;
        assert!(q.matches(&good));
    }

    #[test]
    fn include_hidden_and_empty_options() {
        let mut hidden = f(".secret");
        hidden.is_hidden = true;
        assert!(
            !SearchQuery::substring("secret")
                .compile()
                .unwrap()
                .matches(&hidden)
        );
        let qh = SearchQuery::substring("secret")
            .with_filter(SearchFilter {
                include_hidden: true,
                ..Default::default()
            })
            .compile()
            .unwrap();
        assert!(qh.matches(&hidden));
        let empty_file = SearchCandidate::file("zero.txt", "zero.txt", 0);
        assert!(
            SearchQuery::substring("zero")
                .compile()
                .unwrap()
                .matches(&empty_file)
        );
        let qe = SearchQuery::substring("zero")
            .with_filter(SearchFilter {
                include_empty: false,
                ..Default::default()
            })
            .compile()
            .unwrap();
        assert!(!qe.matches(&empty_file));
    }

    #[test]
    fn and_or_combination() {
        let and = SearchQuery::substring("foo")
            .and("bar", NameMatchMode::Substring)
            .compile()
            .unwrap();
        assert!(and.matches(&f("foo_bar.txt")));
        assert!(!and.matches(&f("foo_baz.txt")));
        let or = SearchQuery::substring("foo")
            .or("bar*", NameMatchMode::Wildcard)
            .compile()
            .unwrap();
        assert!(or.matches(&f("bar.txt")));
        assert!(!or.matches(&f("baz.txt")));
    }

    #[test]
    fn range_validation_errors() {
        let size_bad = SearchQuery::substring("x")
            .with_filter(SearchFilter {
                min_size: Some(10),
                max_size: Some(1),
                ..Default::default()
            })
            .compile();
        assert!(matches!(size_bad, Err(QueryError::InvalidSizeRange { .. })));
        let date_bad = SearchQuery::substring("x")
            .with_filter(SearchFilter {
                modified_after_ms: Some(20),
                modified_before_ms: Some(10),
                ..Default::default()
            })
            .compile();
        assert!(matches!(date_bad, Err(QueryError::InvalidDateRange { .. })));
    }

    #[test]
    fn ranking_prefers_exact_prefix_then_shorter() {
        let q = SearchQuery::substring("foo").compile().unwrap();
        let items = [
            SearchCandidate::file("barfoo.txt", "very/deep/dir/barfoo.txt", 1),
            SearchCandidate::file("foobar.txt", "foo/foobar.txt", 1),
            SearchCandidate::file("foo.txt", "foo.txt", 1),
        ];
        let ranked = q.rank(items.iter());
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].candidate.name, "foo.txt");
        assert_eq!(ranked[1].candidate.name, "foobar.txt");
        assert_eq!(ranked[2].candidate.name, "barfoo.txt");
        assert!(ranked[0].score > ranked[1].score);
        assert!(ranked[1].score > ranked[2].score);
    }

    #[test]
    fn candidate_extension_helper() {
        assert_eq!(candidate_extension_lower("A.TXT"), Some("txt".into()));
        assert_eq!(candidate_extension_lower(".bashrc"), None);
        assert_eq!(candidate_extension_lower("noext"), None);
        assert_eq!(candidate_extension_lower("a.tar.gz"), Some("gz".into()));
    }
}
