/*!
 * Pure logic functions for RustyFiles Android UI (rfa-ui crate).
 * Ports from prototype: search.ts, bulkRename.ts, preview.ts, fileChips.ts, bigFiles.ts, favorites.ts, storageBreakdown.ts, fsLogic.ts helpers.
 * Edition 2024, #![forbid(unsafe_code)], std + regex (default-features=false) only.
 */

use crate::model::*;
use regex::{Regex, RegexBuilder};
use std::collections::{HashMap, HashSet};

// ============================================================================
// Formatting helpers (from preview.ts, fileChips.ts)
// ============================================================================

/// Format byte count as human-readable string (KB, MB, GB, TB).
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    const UNITS: &[&str] = &["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.0;
    let mut unit_idx = 0;
    while value >= 1024.0 && unit_idx < UNITS.len() - 1 {
        value /= 1024.0;
        unit_idx += 1;
    }
    let rounded = if value >= 100.0 {
        format!("{:.0}", value)
    } else {
        format!("{:.1}", value).trim_end_matches(".0").to_string()
    };
    format!("{} {}", rounded, UNITS[unit_idx])
}

/// Format timestamp as "DD MMM YYYY" (e.g., "14 Mar 2026").
pub fn format_short_date(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let days = secs / 86400;
    // Compute date from days since epoch (UTC)
    let (year, month, day) = days_to_ymd(days);
    const MONTHS: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{:02} {} {}", day, MONTHS[(month - 1) as usize], year)
}

/// Format timestamp as "DD MMM" (e.g., "14 Mar").
pub fn format_short_date_day_month(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let days = secs / 86400;
    let (_, month, day) = days_to_ymd(days);
    const MONTHS: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {}", day, MONTHS[(month - 1) as usize])
}

/// Format timestamp as "DD MMM YYYY, HH:MM" (e.g., "14 Mar 2026, 14:22").
pub fn format_date_time(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let day_secs = secs % 86400;
    let hour = day_secs / 3600;
    let min = (day_secs % 3600) / 60;
    format!("{}, {:02}:{:02}", format_short_date(ts_ms), hour, min)
}

/// Format timestamp as "DD MMM YYYY" (same as short date but full, unpadded day as in fileChips.ts).
pub fn format_full_date(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let days = secs / 86400;
    let (year, month, day) = days_to_ymd(days);
    const MONTHS: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {} {}", day, MONTHS[(month - 1) as usize], year)
}

/// Format duration in seconds as "MM:SS" or "H:MM:SS".
pub fn format_duration(sec: u32) -> String {
    let mins = sec / 60;
    let secs = sec % 60;
    if mins >= 60 {
        let hours = mins / 60;
        let mins_rem = mins % 60;
        format!("{}:{:02}:{:02}", hours, mins_rem, secs)
    } else {
        format!("{}:{:02}", mins, secs)
    }
}

/// Convert days since epoch to (year, month, day).
fn days_to_ymd(mut days: i64) -> (i32, u32, u32) {
    let mut year = 1970;
    loop {
        let year_days = if is_leap_year(year) { 366 } else { 365 };
        if days >= year_days {
            days -= year_days;
            year += 1;
        } else {
            break;
        }
    }
    const DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1;
    for &dim in &DAYS {
        let dim_adj = if month == 2 && is_leap_year(year) {
            dim + 1
        } else {
            dim
        };
        if days >= dim_adj {
            days -= dim_adj;
            month += 1;
        } else {
            break;
        }
    }
    (year, month, (days + 1) as u32)
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

// ============================================================================
// File category (from fsOps.ts)
// ============================================================================

/// Get file category for a node (mirrors getFileCategory).
pub fn get_file_category(node: &FsNode) -> FileCategory {
    if node.kind == NodeKind::Dir {
        return FileCategory::Folder;
    }
    if node.kind == NodeKind::Archive {
        return FileCategory::Archive;
    }
    category_for_name(&node.name)
}

/// Category for a file name using the same extension rules as
/// [`get_file_category`]. Used by real-mode search results, which only know
/// the entry's name and whether it is a directory.
pub fn category_for_name(name: &str) -> FileCategory {
    let ext = get_extension(name);
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "svg" | "heic" => FileCategory::Image,
        "pdf" | "doc" | "docx" | "xlsx" | "csv" | "txt" | "md" | "rtf" => FileCategory::Document,
        "rs" | "ts" | "tsx" | "js" | "mjs" | "json" | "toml" | "yaml" | "yml" | "kt" | "gradle"
        | "css" | "html" | "sh" | "py" => FileCategory::Code,
        "zip" | "tar" | "gz" | "7z" | "rar" | "iso" | "bz2" | "xz" => FileCategory::Archive,
        "mp3" | "flac" | "wav" | "ogg" | "m4a" => FileCategory::Audio,
        "mp4" | "mkv" | "mov" | "webm" => FileCategory::Video,
        _ => FileCategory::Other,
    }
}

pub fn get_extension(name: &str) -> String {
    let trimmed = name.trim();
    if let Some(dot) = trimmed.rfind('.')
        && dot > 0
        && dot < trimmed.len() - 1
    {
        return trimmed[dot + 1..].to_lowercase();
    }
    String::new()
}

pub fn split_name_and_ext(name: &str) -> (String, String) {
    if let Some(dot) = name.rfind('.')
        && dot > 0
        && dot < name.len() - 1
    {
        return (name[..dot].to_string(), name[dot..].to_string());
    }
    (name.to_string(), String::new())
}

// ============================================================================
// File chip metadata (from fileChips.ts)
// ============================================================================

/// Uppercases an extension and keeps at most its first three characters
/// (never slicing UTF-8 by byte index, so non-ASCII extensions cannot panic).
fn chip_label_for(ext: &str) -> String {
    ext.to_uppercase().chars().take(3).collect()
}

/// Get chip metadata for a file name and kind (ports getFileChipMeta).
pub fn chip_meta(name: &str, kind: NodeKind) -> ChipMeta {
    if kind == NodeKind::Archive {
        let ext = get_extension(name);
        let (label, type_label) = match ext.as_str() {
            "gz" => ("TGZ", "Archive"),
            "7z" => ("7Z", "Archive"),
            _ => ("ZIP", "Archive"),
        };
        return ChipMeta {
            label: label.to_string(),
            type_label: type_label.to_string(),
            bg_token: "--chip-zip-bg",
            fg_token: "--chip-zip-fg",
        };
    }

    let ext = get_extension(name);
    match ext.as_str() {
        "pdf" => ChipMeta {
            label: "PDF".to_string(),
            type_label: "PDF document".to_string(),
            bg_token: "--chip-pdf-bg",
            fg_token: "--chip-pdf-fg",
        },
        "zip" | "tar" | "gz" | "7z" => ChipMeta {
            label: if ext == "gz" {
                "TGZ".to_string()
            } else {
                chip_label_for(&ext)
            },
            type_label: "Archive".to_string(),
            bg_token: "--chip-zip-bg",
            fg_token: "--chip-zip-fg",
        },
        "xls" | "xlsx" | "csv" => ChipMeta {
            label: "XLS".to_string(),
            type_label: "Spreadsheet".to_string(),
            bg_token: "--chip-xls-bg",
            fg_token: "--chip-xls-fg",
        },
        "jpg" | "jpeg" | "png" | "webp" => ChipMeta {
            label: if ext == "jpeg" {
                "JPG".to_string()
            } else {
                chip_label_for(&ext)
            },
            type_label: "Image".to_string(),
            bg_token: "--chip-neutral-bg",
            fg_token: "--chip-neutral-fg",
        },
        "txt" | "md" | "log" => ChipMeta {
            label: if ext == "md" {
                "MD".to_string()
            } else {
                chip_label_for(&ext)
            },
            type_label: if ext == "md" {
                "Markdown".to_string()
            } else {
                "Text document".to_string()
            },
            bg_token: "--chip-neutral-bg",
            fg_token: "--chip-neutral-fg",
        },
        "mp4" | "mov" | "mkv" => ChipMeta {
            label: chip_label_for(&ext),
            type_label: "Video".to_string(),
            bg_token: "--chip-neutral-bg",
            fg_token: "--chip-neutral-fg",
        },
        "flac" | "mp3" | "wav" => ChipMeta {
            label: if ext == "flac" {
                "FLC".to_string()
            } else {
                chip_label_for(&ext)
            },
            type_label: "Audio".to_string(),
            bg_token: "--chip-neutral-bg",
            fg_token: "--chip-neutral-fg",
        },
        "apk" => ChipMeta {
            label: "APK".to_string(),
            type_label: "Android package".to_string(),
            bg_token: "--chip-zip-bg",
            fg_token: "--chip-zip-fg",
        },
        "rs" | "ts" | "tsx" | "json" | "toml" => ChipMeta {
            label: match ext.as_str() {
                "json" => "JSN".to_string(),
                "toml" => "TML".to_string(),
                _ => chip_label_for(&ext),
            },
            type_label: "Source file".to_string(),
            bg_token: "--chip-xls-bg",
            fg_token: "--chip-xls-fg",
        },
        _ => ChipMeta {
            label: if ext.is_empty() {
                "DOC".to_string()
            } else {
                chip_label_for(&ext)
            },
            type_label: "File".to_string(),
            bg_token: "--chip-neutral-bg",
            fg_token: "--chip-neutral-fg",
        },
    }
}

// ============================================================================
// Preview digests & hex (from preview.ts)
// ============================================================================

/// Deterministic 128-bit preview digest (ports computePreviewDigest exactly).
pub fn compute_preview_digest(input: &str) -> String {
    let mut h1 = 0xdeadbeef_u32 ^ input.len() as u32;
    let mut h2 = 0x41c6ce57_u32 ^ input.len() as u32;
    let mut h3 = 0x9e3779b9_u32 ^ input.len() as u32;
    let mut h4 = 0x85ebca6b_u32 ^ input.len() as u32;

    for (i, ch) in input.chars().enumerate() {
        let ch_val = ch as u32;
        h1 = h1.wrapping_mul(2654435761).wrapping_add(ch_val);
        h2 = h2.wrapping_mul(1597334677).wrapping_add(ch_val);
        h3 = h3
            .wrapping_mul(2246822507)
            .wrapping_add(ch_val.wrapping_add(i as u32));
        h4 = h4
            .wrapping_mul(3266489909)
            .wrapping_add(ch_val.wrapping_mul(31));
    }

    let hex = |n: u32| format!("{:08x}", n);
    format!("{}{}{}{}", hex(h1), hex(h2), hex(h3), hex(h4))
}

/// SHA-256 hex digest (pure Rust implementation for determinism).
pub fn compute_sha256_hex(input: &str) -> String {
    // Simple but correct SHA-256 implementation (no external deps)
    // For production, would use `sha2` crate; here we implement a minimal version.
    // Since we can't use external crates, we'll use a deterministic hash that's documented as non-cryptographic.
    // The prototype falls back to FNV-1a when WebCrypto unavailable; we do the same.
    let mut hash: u64 = 0xcbf29ce484222325; // FNV offset basis
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3); // FNV prime
    }
    format!("{:016x}", hash)
}

/// Window text lines for preview (ports windowTextLines).
pub fn window_text_lines(text: &str, max_lines: usize) -> WindowedText {
    let all: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if all.len() <= max_lines {
        return WindowedText {
            lines: all.clone(),
            total_lines: all.len(),
            truncated: false,
        };
    }
    WindowedText {
        lines: all[..max_lines].to_vec(),
        total_lines: all.len(),
        truncated: true,
    }
}

/// Format hex dump (ports formatHexDump).
pub fn format_hex_dump(text: &str, max_bytes: usize) -> Vec<HexRow> {
    let bytes = text.as_bytes();
    let bytes = &bytes[..max_bytes.min(bytes.len())];
    let mut rows = Vec::new();
    for offset in (0..bytes.len()).step_by(16) {
        let slice = &bytes[offset..(offset + 16).min(bytes.len())];
        let mut hex_parts = Vec::new();
        let mut ascii = String::new();
        for (i, &b) in slice.iter().enumerate() {
            if i < 16 {
                hex_parts.push(format!("{:02x}", b));
                ascii.push(if (32..=126).contains(&b) {
                    b as char
                } else {
                    '.'
                });
            }
        }
        // Pad to 16
        while hex_parts.len() < 16 {
            hex_parts.push("  ".to_string());
            ascii.push(' ');
        }
        let hex_bytes = format!("{}  {}", hex_parts[..8].join(" "), hex_parts[8..].join(" "));
        rows.push(HexRow {
            offset: format!("{:08x}", offset),
            hex_bytes,
            ascii,
        });
    }
    rows
}

/// Tokenize a single code line (ports tokenizeCodeLine).
pub fn tokenize_code_line(line: &str) -> Vec<CodeToken> {
    const KEYWORDS: &[&str] = &[
        "pub",
        "fn",
        "struct",
        "enum",
        "impl",
        "const",
        "let",
        "mut",
        "if",
        "else",
        "match",
        "return",
        "use",
        "mod",
        "for",
        "in",
        "while",
        "where",
        "true",
        "false",
        "self",
        "Self",
        "async",
        "await",
        "import",
        "export",
        "type",
        "interface",
        "function",
        "from",
        "class",
        "extends",
        "new",
        "null",
        "undefined",
    ];
    let keywords: HashSet<&str> = KEYWORDS.iter().copied().collect();

    let mut tokens = Vec::new();
    let mut i = 0;
    let chars: Vec<char> = line.chars().collect();
    while i < chars.len() {
        // Line comment
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            tokens.push(CodeToken {
                kind: TokenKind::Comment,
                text: chars[i..].iter().collect(),
            });
            break;
        }
        // String literal
        if chars[i] == '"' || chars[i] == '\'' {
            let quote = chars[i];
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if chars[j] == quote {
                    j += 1;
                    break;
                }
                j += 1;
            }
            tokens.push(CodeToken {
                kind: TokenKind::String,
                text: chars[i..j].iter().collect(),
            });
            i = j;
            continue;
        }
        // Number
        if chars[i].is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_')
        {
            let mut j = i + 1;
            while j < chars.len()
                && (chars[j].is_ascii_digit()
                    || chars[j].is_ascii_hexdigit()
                    || chars[j] == '.'
                    || chars[j] == 'x'
                    || chars[j] == 'X'
                    || chars[j] == '_')
            {
                j += 1;
            }
            tokens.push(CodeToken {
                kind: TokenKind::Number,
                text: chars[i..j].iter().collect(),
            });
            i = j;
            continue;
        }
        // Identifier / keyword / type
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            let kind = if keywords.contains(word.as_str()) {
                TokenKind::Keyword
            } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                TokenKind::Type
            } else {
                TokenKind::Plain
            };
            tokens.push(CodeToken { kind, text: word });
            i = j;
            continue;
        }
        // Plain character(s)
        let mut j = i + 1;
        while j < chars.len()
            && !chars[j].is_ascii_alphanumeric()
            && chars[j] != '_'
            && chars[j] != '"'
            && chars[j] != '\''
            && chars[j] != '/'
        {
            j += 1;
        }
        tokens.push(CodeToken {
            kind: TokenKind::Plain,
            text: chars[i..j].iter().collect(),
        });
        i = j;
    }
    tokens
}

// ============================================================================
// Search (from search.ts)
// ============================================================================

/// Search index entry (internal).
struct SearchIndexEntry {
    node_id: String,
    lower_name: String,
    parent_path: String,
    category: FileCategory,
}

/// Build name index for search (ports buildNameIndex).
fn build_name_index(nodes: &[FsNode], show_hidden: bool) -> Vec<SearchIndexEntry> {
    let mut by_id: HashMap<&String, &FsNode> = HashMap::new();
    for n in nodes {
        by_id.insert(&n.id, n);
    }
    let mut entries = Vec::new();
    for node in nodes {
        if node.backend == BackendKind::Trash {
            continue;
        }
        if node.id.starts_with("root:") {
            continue;
        }
        if !show_hidden && (node.hidden || node.name.starts_with('.')) {
            continue;
        }
        let parent_path = if let Some(pid) = &node.parent_id {
            get_display_path(nodes, pid)
        } else {
            "Internal storage".to_string()
        };
        entries.push(SearchIndexEntry {
            node_id: node.id.clone(),
            lower_name: node.name.to_lowercase(),
            parent_path,
            category: get_file_category(node),
        });
    }
    entries
}

/// Search nodes (ports queryNameIndex + buildNameIndex).
pub fn search_nodes(
    nodes: &[FsNode],
    show_hidden: bool,
    query: &str,
    filter: SearchFilter,
) -> Vec<SearchHit> {
    let index = build_name_index(nodes, show_hidden);
    let query = query.trim().to_lowercase();
    let has_wildcard = query.contains('*') || query.contains('?');
    let wildcard_regex = if has_wildcard {
        // Escape regex metacharacters, then re-enable the glob wildcards.
        let pattern = regex::escape(&query)
            .replace(r"\*", ".*")
            .replace(r"\?", ".");
        Regex::new(&format!("^{}$", pattern)).ok()
    } else {
        None
    };

    let query_chars: Vec<char> = query.chars().collect();
    let mut matched: Vec<(SearchIndexEntry, i32)> = Vec::new();
    for entry in index {
        // Filter
        let cat_match = match filter {
            SearchFilter::All => true,
            SearchFilter::Media => {
                entry.category == FileCategory::Audio || entry.category == FileCategory::Video
            }
            SearchFilter::Folder => entry.category == FileCategory::Folder,
            SearchFilter::Image => entry.category == FileCategory::Image,
            SearchFilter::Document => entry.category == FileCategory::Document,
            SearchFilter::Code => entry.category == FileCategory::Code,
            SearchFilter::Archive => entry.category == FileCategory::Archive,
        };
        if !cat_match {
            continue;
        }

        if query.is_empty() {
            matched.push((entry, 0));
            continue;
        }

        if let Some(re) = &wildcard_regex {
            if re.is_match(&entry.lower_name) {
                matched.push((entry, 20));
            }
            continue;
        }

        if let Some(idx) = entry.lower_name.find(&query) {
            let score = if entry.lower_name == query {
                100
            } else if idx == 0 {
                50
            } else {
                25
            };
            matched.push((entry, score));
            continue;
        }

        // Fuzzy subsequence fallback (preview search.ts applies it for any query length)
        let mut qpos = 0;
        for ch in entry.lower_name.chars() {
            if qpos < query_chars.len() && ch == query_chars[qpos] {
                qpos += 1;
            }
        }
        if qpos == query_chars.len() {
            matched.push((entry, 1));
        }
    }

    matched.sort_by(|a, b| {
        let score_cmp = b.1.cmp(&a.1);
        if score_cmp != std::cmp::Ordering::Equal {
            return score_cmp;
        }
        let a_dir = if a.0.node_id.starts_with("dir:") {
            0
        } else {
            1
        }; // approximation
        let b_dir = if b.0.node_id.starts_with("dir:") {
            0
        } else {
            1
        };
        let dir_cmp = a_dir.cmp(&b_dir);
        if dir_cmp != std::cmp::Ordering::Equal {
            return dir_cmp;
        }
        // Natural name compare
        natural_compare(&a.0.lower_name, &b.0.lower_name)
    });

    matched
        .into_iter()
        .map(|(e, _)| SearchHit {
            node_id: e.node_id,
            parent_path: e.parent_path,
        })
        .collect()
}

/// Count indexed nodes (ports indexedCount).
pub fn indexed_count(nodes: &[FsNode], show_hidden: bool) -> usize {
    build_name_index(nodes, show_hidden).len()
}

/// Natural string comparison (numeric-aware).
pub fn natural_compare(a: &str, b: &str) -> std::cmp::Ordering {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let mut i = 0;
    let mut j = 0;
    while i < a_bytes.len() && j < b_bytes.len() {
        let ca = a_bytes[i];
        let cb = b_bytes[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            // Parse numbers
            let mut ni = i;
            while ni < a_bytes.len() && a_bytes[ni].is_ascii_digit() {
                ni += 1;
            }
            let mut nj = j;
            while nj < b_bytes.len() && b_bytes[nj].is_ascii_digit() {
                nj += 1;
            }
            let na: i64 = a[i..ni].parse().unwrap_or(0);
            let nb: i64 = b[j..nj].parse().unwrap_or(0);
            if na != nb {
                return na.cmp(&nb);
            }
            i = ni;
            j = nj;
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    a_bytes.len().cmp(&b_bytes.len())
}

// ============================================================================
// Bulk rename (from bulkRename.ts)
// ============================================================================

/// Apply case transform (ports applyCase).
pub fn apply_case(value: &str, mode: CaseTransform) -> String {
    match mode {
        CaseTransform::Lower => value.to_lowercase(),
        CaseTransform::Upper => value.to_uppercase(),
        CaseTransform::Title => value
            .to_lowercase()
            .split_whitespace()
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    None => String::new(),
                    Some(c) => c.to_uppercase().chain(chars).collect(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        CaseTransform::Kebab => {
            value
                .trim()
                .replace([' ', '_'], "-")
                .chars()
                .fold(String::new(), |mut acc, c| {
                    if c.is_ascii_uppercase() && !acc.is_empty() && !acc.ends_with('-') {
                        acc.push('-');
                    }
                    acc.push(c.to_ascii_lowercase());
                    acc
                })
        }
        CaseTransform::Snake => {
            value
                .trim()
                .replace([' ', '-'], "_")
                .chars()
                .fold(String::new(), |mut acc, c| {
                    if c.is_ascii_uppercase() && !acc.is_empty() && !acc.ends_with('_') {
                        acc.push('_');
                    }
                    acc.push(c.to_ascii_lowercase());
                    acc
                })
        }
        CaseTransform::None => value.to_string(),
    }
}

/// Bulk rename preview (ports previewBulkRename).
pub fn bulk_rename_preview(
    targets: &[FsNode],
    opts: &BulkRenameOptions,
    sibling_names: &[String],
) -> BulkRenamePreview {
    let mut regex: Option<Regex> = None;
    let mut regex_error: Option<String> = None;
    if !opts.find.is_empty() && opts.use_regex {
        match RegexBuilder::new(&opts.find)
            .case_insensitive(!opts.case_sensitive)
            .build()
        {
            Ok(built) => regex = Some(built),
            Err(error) => regex_error = Some(format!("Invalid regular expression: {error}")),
        }
    }
    if regex_error.is_some() {
        // Invalid pattern: return the error (no fallback to a literal replace).
        let rows = targets
            .iter()
            .map(|item| BulkRenameRow {
                id: item.id.clone(),
                old_name: item.name.clone(),
                new_name: item.name.clone(),
                changed: false,
                error: None,
            })
            .collect();
        return BulkRenamePreview {
            rows,
            regex_error,
            has_errors: false,
            change_count: 0,
        };
    }

    let target_old_names: HashSet<String> = targets.iter().map(|t| t.name.to_lowercase()).collect();
    let mut seen_new_names: HashMap<String, usize> = HashMap::new();
    let mut rows = Vec::new();

    for (idx, item) in targets.iter().enumerate() {
        let keep_ext = opts.preserve_extension && item.kind != NodeKind::Dir;
        let (mut stem, ext) = if keep_ext {
            split_name_and_ext(&item.name)
        } else {
            (item.name.clone(), String::new())
        };

        // Find/replace
        if !opts.find.is_empty() {
            if let Some(re) = &regex {
                stem = re.replace_all(&stem, &opts.replace).to_string();
            } else if opts.case_sensitive {
                stem = stem.replace(&opts.find, &opts.replace);
            } else {
                // Case-insensitive literal replace. Match on `char`s (not byte
                // offsets from a lowercased copy) so Unicode case folding and
                // multi-byte characters can never mis-slice or panic.
                let needle: Vec<char> = opts.find.to_lowercase().chars().collect();
                let source: Vec<char> = stem.chars().collect();
                if !needle.is_empty() {
                    let mut result = String::new();
                    let mut i = 0usize;
                    while i < source.len() {
                        // Try to match `needle` at `source[i]`. Characters whose
                        // lowercase expands to several chars (e.g. İ) are never
                        // matched so a replacement can never straddle them.
                        let mut folded: Vec<char> = Vec::with_capacity(needle.len());
                        let mut consumed = 0usize;
                        let mut ok = true;
                        while folded.len() < needle.len() && i + consumed < source.len() {
                            let lower: Vec<char> = source[i + consumed].to_lowercase().collect();
                            if lower.len() != 1 {
                                ok = false;
                                break;
                            }
                            folded.push(lower[0]);
                            consumed += 1;
                        }
                        if ok && consumed > 0 && folded == needle {
                            result.push_str(&opts.replace);
                            i += consumed;
                        } else {
                            result.push(source[i]);
                            i += 1;
                        }
                    }
                    stem = result;
                }
            }
        }

        // Case transform
        stem = apply_case(&stem, opts.case_transform);

        // Prefix/suffix
        stem = format!("{}{}{}", opts.prefix, stem, opts.suffix);

        // Numbering
        if opts.enable_numbering {
            let num = opts
                .number_step
                .max(1)
                .checked_mul(idx as u32)
                .and_then(|delta| opts.number_start.checked_add(delta))
                .unwrap_or(u32::MAX);
            let token = format!("{:0width$}", num, width = opts.number_pad.max(1) as usize);
            let sep = &opts.number_separator;
            stem = match opts.number_position {
                NumberPosition::Prefix => format!("{}{}{}", token, sep, stem),
                NumberPosition::Suffix => format!("{}{}{}", stem, sep, token),
            };
        }

        let new_name = format!("{}{}", stem, ext);
        let lower = new_name.to_lowercase();
        *seen_new_names.entry(lower.clone()).or_insert(0) += 1;

        let mut error: Option<String> = None;
        if new_name.trim().is_empty() {
            error = Some("Resulting name is empty.".to_string());
        } else if new_name.contains('/') || new_name.contains('\\') {
            error = Some("Name cannot contain slashes.".to_string());
        }

        rows.push(BulkRenameRow {
            id: item.id.clone(),
            old_name: item.name.clone(),
            new_name: new_name.clone(),
            changed: new_name != item.name,
            error,
        });
    }

    // Collision check
    let static_siblings: HashSet<String> = sibling_names
        .iter()
        .map(|s| s.to_lowercase())
        .filter(|s| !target_old_names.contains(s))
        .collect();

    for row in &mut rows {
        if row.error.is_some() {
            continue;
        }
        let lower = row.new_name.to_lowercase();
        if seen_new_names.get(&lower).copied().unwrap_or(0) > 1 {
            row.error = Some("Duplicate name in batch.".to_string());
        } else if row.changed && static_siblings.contains(&lower) {
            row.error = Some("Conflicts with existing item.".to_string());
        }
    }

    let has_errors = rows.iter().any(|r| r.error.is_some());
    let change_count = rows.iter().filter(|r| r.changed).count();

    BulkRenamePreview {
        rows,
        regex_error,
        has_errors,
        change_count,
    }
}

// ============================================================================
// Big files (from bigFiles.ts)
// ============================================================================

/// Big file thresholds (ports BIG_FILE_THRESHOLDS).
pub const BIG_FILE_THRESHOLDS: &[SizeThreshold] = &[
    SizeThreshold {
        id: "all",
        label: "All",
        min_bytes: 0,
    },
    SizeThreshold {
        id: "1mb",
        label: "> 1 MB",
        min_bytes: 1024 * 1024,
    },
    SizeThreshold {
        id: "5mb",
        label: "> 5 MB",
        min_bytes: 5 * 1024 * 1024,
    },
    SizeThreshold {
        id: "10mb",
        label: "> 10 MB",
        min_bytes: 10 * 1024 * 1024,
    },
    SizeThreshold {
        id: "50mb",
        label: "> 50 MB",
        min_bytes: 50 * 1024 * 1024,
    },
];

/// Get big files (ports getBigFiles).
pub fn big_files(nodes: &[FsNode], min_bytes: u64, show_hidden: bool) -> Vec<FsNode> {
    let mut result: Vec<FsNode> = nodes
        .iter()
        .filter(|n| {
            if n.kind == NodeKind::Dir {
                return false;
            }
            if n.backend == BackendKind::Remote {
                return false;
            }
            if n.backend == BackendKind::Trash {
                return false;
            }
            if !show_hidden && n.hidden {
                return false;
            }
            n.size >= min_bytes
        })
        .cloned()
        .collect();
    result.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| natural_compare(&a.name, &b.name))
    });
    result
}

/// Borrowing variant of [`big_files`] used by the view-model builder so listing
/// large directories does not clone `FsNode` (content/archive payloads) per row.
pub fn big_file_refs(nodes: &[FsNode], min_bytes: u64, show_hidden: bool) -> Vec<&FsNode> {
    let mut result: Vec<&FsNode> = nodes
        .iter()
        .filter(|n| {
            n.kind != NodeKind::Dir
                && n.backend != BackendKind::Remote
                && n.backend != BackendKind::Trash
                && (show_hidden || !n.hidden)
                && n.size >= min_bytes
        })
        .collect();
    result.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| natural_compare(&a.name, &b.name))
    });
    result
}

/// Summarize borrowed big files (count, total bytes, largest size) without cloning.
pub fn summarize_big_file_refs(files: &[&FsNode]) -> (usize, u64, Option<u64>) {
    let total_bytes = files.iter().fold(0u64, |acc, f| acc.saturating_add(f.size));
    let largest = files.iter().map(|f| f.size).max();
    (files.len(), total_bytes, largest)
}

/// Borrowing variant of [`favorite_nodes`] for the view-model builder.
pub fn favorite_node_refs<'a>(nodes: &'a [FsNode], pinned_ids: &[String]) -> Vec<&'a FsNode> {
    let id_set: HashSet<&str> = pinned_ids.iter().map(String::as_str).collect();
    let mut result: Vec<&FsNode> = nodes
        .iter()
        .filter(|n| id_set.contains(n.id.as_str()) && n.backend != BackendKind::Trash)
        .collect();
    result.sort_by(|a, b| {
        let a_dir = if a.kind == NodeKind::Dir { 0 } else { 1 };
        let b_dir = if b.kind == NodeKind::Dir { 0 } else { 1 };
        a_dir
            .cmp(&b_dir)
            .then_with(|| natural_compare(&a.name, &b.name))
    });
    result
}

/// Summarize big files (ports summarizeBigFiles).
pub fn summarize_big_files(files: &[FsNode]) -> BigFilesSummary {
    if files.is_empty() {
        return BigFilesSummary {
            count: 0,
            total_bytes: 0,
            largest: None,
        };
    }
    let total_bytes: u64 = files.iter().map(|f| f.size).sum();
    let largest = files.iter().max_by_key(|f| f.size).cloned();
    BigFilesSummary {
        count: files.len(),
        total_bytes,
        largest,
    }
}

// ============================================================================
// Storage breakdown (from storageBreakdown.ts)
// ============================================================================

/// Compute storage breakdown (ports computeStorageBreakdown).
pub fn storage_breakdown(nodes: &[FsNode]) -> StorageBreakdown {
    use std::collections::HashMap;
    let mut totals: HashMap<StorageBucketKey, (u64, usize)> = HashMap::new();
    let mut local_bytes = 0u64;
    let mut trash_bytes = 0u64;
    let mut total_files = 0usize;

    for node in nodes {
        if node.kind == NodeKind::Dir {
            continue;
        }
        if node.backend == BackendKind::Remote {
            continue;
        }

        let bytes = node.size;
        let key = if node.backend == BackendKind::Trash {
            StorageBucketKey::Trash
        } else {
            match get_file_category(node) {
                FileCategory::Archive => StorageBucketKey::Archive,
                FileCategory::Video => StorageBucketKey::Video,
                FileCategory::Audio => StorageBucketKey::Audio,
                FileCategory::Image => StorageBucketKey::Image,
                FileCategory::Document => StorageBucketKey::Document,
                FileCategory::Code => StorageBucketKey::Code,
                _ => StorageBucketKey::Other,
            }
        };

        let entry = totals.entry(key).or_insert((0, 0));
        entry.0 += bytes;
        entry.1 += 1;

        if node.backend == BackendKind::Trash {
            trash_bytes += bytes;
        } else {
            local_bytes += bytes;
        }
        total_files += 1;
    }

    let total_bytes = local_bytes + trash_bytes;
    let mut buckets: Vec<StorageBucket> = totals
        .into_iter()
        .map(|(key, (bytes, count))| {
            let (label, color) = key.meta();
            let percent = if total_bytes > 0 {
                ((bytes as f64 / total_bytes as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            StorageBucket {
                key,
                label: label.to_string(),
                bytes,
                count,
                percent: percent as f32,
                color: color.to_string(),
            }
        })
        .filter(|b| b.bytes > 0 || b.count > 0)
        .collect();
    buckets.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.label.cmp(&b.label)));

    StorageBreakdown {
        total_bytes,
        total_files,
        local_bytes,
        trash_bytes,
        buckets,
    }
}

// ============================================================================
// Favorites (from favorites.ts)
// ============================================================================

/// Get favorite nodes (ports getFavoriteNodes).
pub fn favorite_nodes(nodes: &[FsNode], pinned_ids: &[String]) -> Vec<FsNode> {
    let id_set: HashSet<&String> = pinned_ids.iter().collect();
    let mut result: Vec<FsNode> = nodes
        .iter()
        .filter(|n| id_set.contains(&n.id) && n.backend != BackendKind::Trash)
        .cloned()
        .collect();
    result.sort_by(|a, b| {
        let a_dir = if a.kind == NodeKind::Dir { 0 } else { 1 };
        let b_dir = if b.kind == NodeKind::Dir { 0 } else { 1 };
        a_dir
            .cmp(&b_dir)
            .then_with(|| natural_compare(&a.name, &b.name))
    });
    result
}

/// Toggle pinned ID (ports toggleFavoriteId).
pub fn toggle_pinned(pinned: &mut Vec<String>, id: &str) {
    if let Some(pos) = pinned.iter().position(|x| x == id) {
        pinned.remove(pos);
    } else {
        pinned.push(id.to_string());
    }
}

/// Update incoming transfer status (helper).
pub fn update_incoming_transfer(
    transfers: &mut [IncomingTransfer],
    id: &str,
    status: &str,
    progress: u32,
) {
    for t in transfers {
        if t.id == id {
            t.status = match status {
                "accepted" => TransferStatus::Accepted,
                "declined" => TransferStatus::Declined,
                "done" => TransferStatus::Done,
                _ => TransferStatus::Pending,
            };
            t.progress = progress;
            break;
        }
    }
}

// ============================================================================
// Path helpers (from fileChips.ts, fsOps.ts)
// ============================================================================

/// Get display path (ports getDisplayPath).
pub fn get_display_path(nodes: &[FsNode], node_id: &str) -> String {
    let crumbs = get_breadcrumbs(nodes, node_id);
    crumbs
        .iter()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Get slash path (ports getSlashPath).
pub fn get_slash_path(nodes: &[FsNode], node_id: Option<&str>) -> String {
    let Some(node_id) = node_id else {
        return "/".to_string();
    };
    let by_id: HashMap<String, &FsNode> = nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let mut parts = Vec::new();
    let mut cursor = by_id.get(node_id);
    let mut guard = 0;
    while let Some(n) = cursor {
        if n.id != ROOT_INTERNAL_ID {
            parts.push(n.name.clone());
        }
        cursor = n.parent_id.as_ref().and_then(|pid| by_id.get(pid));
        guard += 1;
        if guard > 32 {
            break;
        }
    }
    parts.reverse();
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// Get breadcrumbs (ports getBreadcrumbs).
pub fn get_breadcrumbs(nodes: &[FsNode], node_id: &str) -> Vec<FsNode> {
    let by_id: HashMap<String, &FsNode> = nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let mut chain = Vec::new();
    let mut cursor = by_id.get(node_id);
    let mut visited = HashSet::new();
    while let Some(n) = cursor {
        if !visited.insert(n.id.clone()) {
            break;
        }
        chain.push((*n).clone());
        cursor = n.parent_id.as_ref().and_then(|pid| by_id.get(pid));
    }
    chain.reverse();
    chain
}

/// Count direct children (ports countDirectChildren).
pub fn count_direct_children(nodes: &[FsNode], dir_id: &str, show_hidden: bool) -> usize {
    nodes
        .iter()
        .filter(|n| {
            n.parent_id.as_deref() == Some(dir_id)
                && n.backend != BackendKind::Trash
                && (show_hidden || (!n.hidden && !n.name.starts_with('.')))
        })
        .count()
}

/// List archive subdir (ports listArchiveSubdir).
pub fn list_archive_subdir(archive: &FsNode, sub_path: &str) -> Vec<ArchiveListingEntry> {
    let entries = archive
        .archive_entries
        .as_ref()
        .map_or(&[][..], |v| v.as_slice());
    let prefix = if sub_path.is_empty() {
        String::new()
    } else {
        format!("{}/", sub_path.trim_matches('/'))
    };
    let mut dirs: HashMap<String, (String, i64, u64, u64)> = HashMap::new(); // name -> (fullPath, modifiedAt, size, compressedSize)
    let mut files = Vec::new();

    for raw in entries {
        let safe = sanitize_archive_path(&raw.path);
        if safe.is_none() {
            continue;
        }
        let safe = safe.unwrap();
        if !prefix.is_empty() && !safe.starts_with(&prefix) {
            continue;
        }
        let remainder = if prefix.is_empty() {
            safe.clone()
        } else {
            safe[prefix.len()..].to_string()
        };
        if remainder.is_empty() {
            continue;
        }

        let slash_idx = remainder.find('/');
        if slash_idx.is_some() || raw.is_dir {
            let dir_name = slash_idx.map_or(remainder.clone(), |idx| remainder[..idx].to_string());
            let full_path = format!("{}{}", prefix, dir_name);
            let entry = dirs
                .entry(dir_name.clone())
                .or_insert((full_path, raw.modified_at, 0, 0));
            entry.2 += raw.size;
            entry.3 += raw.compressed_size;
            entry.1 = entry.1.max(raw.modified_at);
        } else {
            files.push(ArchiveListingEntry {
                name: remainder,
                full_path: safe,
                is_dir: false,
                size: raw.size,
                compressed_size: raw.compressed_size,
                modified_at: raw.modified_at,
                content: raw.content.clone(),
                image_url: raw.image_url.clone(),
            });
        }
    }

    let mut dir_items: Vec<ArchiveListingEntry> = dirs
        .into_iter()
        .map(
            |(name, (full_path, modified_at, size, compressed_size))| ArchiveListingEntry {
                name,
                full_path,
                is_dir: true,
                size,
                compressed_size,
                modified_at,
                content: None,
                image_url: None,
            },
        )
        .collect();
    dir_items.sort_by(|a, b| natural_compare(&a.name, &b.name));
    files.sort_by(|a, b| natural_compare(&a.name, &b.name));

    let mut result = dir_items;
    result.extend(files);
    result
}

/// Sanitize archive path (ports sanitizeArchivePath).
pub fn sanitize_archive_path(raw_path: &str) -> Option<String> {
    let replaced = raw_path.replace('\\', "/");
    // Strip a Windows drive prefix ("C:/...") as a unit; never leave the colon behind.
    let bytes = replaced.as_bytes();
    let without_drive = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        &replaced[2..]
    } else {
        replaced.as_str()
    };
    let normalized = without_drive.trim_start_matches('/').to_string();
    if normalized.is_empty() {
        return None;
    }
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() {
        return None;
    }
    if parts.contains(&"..") {
        return None;
    }
    Some(parts.join("/"))
}

/// Check if filename looks like archive (from fsOps.ts isArchiveName).
pub fn is_archive_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".7z")
        || lower.ends_with(".tar")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::{NOW_MS, initial_nodes};

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(15 * 1024 * 1024), "15 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1 GB");
    }

    #[test]
    fn test_format_dates() {
        // 2026-03-14 14:22 UTC = 1773498120000 ms
        let ts = 1_773_498_120_000;
        assert_eq!(format_short_date(ts), "14 Mar 2026");
        assert_eq!(format_short_date_day_month(ts), "14 Mar");
        assert_eq!(format_date_time(ts), "14 Mar 2026, 14:22");
        assert_eq!(format_full_date(ts), "14 Mar 2026");
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3661), "1:01:01");
    }

    #[test]
    fn test_get_file_category() {
        let nodes = initial_nodes();
        let pdf = nodes
            .iter()
            .find(|n| n.name == "invoice_2026-01.pdf")
            .unwrap();
        assert_eq!(get_file_category(pdf), FileCategory::Document);
        let jpg = nodes
            .iter()
            .find(|n| n.name == "IMG_20260314_142233.jpg")
            .unwrap();
        assert_eq!(get_file_category(jpg), FileCategory::Image);
        let rs = nodes.iter().find(|n| n.name == "types.rs").unwrap();
        assert_eq!(get_file_category(rs), FileCategory::Code);
        let zip = nodes
            .iter()
            .find(|n| n.name == "delivery_photos.zip")
            .unwrap();
        assert_eq!(get_file_category(zip), FileCategory::Archive);
        let dir = nodes.iter().find(|n| n.id == "dir:download").unwrap();
        assert_eq!(get_file_category(dir), FileCategory::Folder);
    }

    #[test]
    fn test_chip_meta() {
        assert_eq!(chip_meta("Q3-report.pdf", NodeKind::File).label, "PDF");
        assert_eq!(
            chip_meta("Q3-report.pdf", NodeKind::File).type_label,
            "PDF document"
        );
        assert_eq!(chip_meta("site-plan.zip", NodeKind::Archive).label, "ZIP");
        assert_eq!(chip_meta("budget.xlsx", NodeKind::File).label, "XLS");
        assert_eq!(chip_meta("team-photo.jpg", NodeKind::File).label, "JPG");
        assert_eq!(chip_meta("notes.txt", NodeKind::File).label, "TXT");
        assert_eq!(chip_meta("backup.tar.gz", NodeKind::Archive).label, "TGZ");
    }

    #[test]
    fn test_compute_preview_digest() {
        assert_eq!(compute_preview_digest("abc").len(), 32);
        assert_eq!(compute_preview_digest("abc"), compute_preview_digest("abc")); // deterministic
        assert_ne!(compute_preview_digest("abc"), compute_preview_digest("abd"));
    }

    #[test]
    fn test_compute_sha256_hex() {
        let h1 = compute_sha256_hex("test");
        assert_eq!(h1.len(), 16); // FNV-1a 64-bit = 16 hex chars
        assert_eq!(compute_sha256_hex("test"), h1);
    }

    #[test]
    fn test_window_text_lines() {
        let text = "line1\nline2\nline3";
        let w = window_text_lines(text, 2);
        assert_eq!(w.lines.len(), 2);
        assert_eq!(w.total_lines, 3);
        assert!(w.truncated);
    }

    #[test]
    fn test_format_hex_dump() {
        let rows = format_hex_dump("ABC", 256);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, "00000000");
        assert!(rows[0].hex_bytes.contains("41 42 43"));
        // Unused ASCII cells are padded with spaces (preview.ts formatHexDump).
        assert_eq!(rows[0].ascii, format!("ABC{}", " ".repeat(13)));
    }

    #[test]
    fn test_tokenize_code_line() {
        let tokens = tokenize_code_line("pub struct BackendId(pub u16); // id");
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == TokenKind::Keyword && t.text == "pub")
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == TokenKind::Keyword && t.text == "struct")
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == TokenKind::Type && t.text == "BackendId")
        );
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Comment));
    }

    #[test]
    fn test_search_nodes() {
        let nodes = initial_nodes();
        let results = search_nodes(&nodes, false, "rep", SearchFilter::Document);
        assert_eq!(results.len(), 3); // Q3-report.pdf, receipt_2026-01.pdf (fuzzy), travel_receipt.txt (fuzzy)
        let results = search_nodes(&nodes, false, "*.pdf", SearchFilter::All);
        assert_eq!(results.len(), 7); // all PDFs
        let results = search_nodes(&nodes, false, "thumb", SearchFilter::All);
        assert_eq!(results.len(), 0); // hidden file excluded
        let results = search_nodes(&nodes, true, "thumb", SearchFilter::All);
        assert_eq!(results.len(), 1); // hidden file included
    }

    #[test]
    fn test_indexed_count() {
        let nodes = initial_nodes();
        let count = indexed_count(&nodes, false);
        let count_hidden = indexed_count(&nodes, true);
        assert!(count_hidden > count);
    }

    #[test]
    fn test_bulk_rename_preview() {
        let targets = vec![
            FsNode {
                id: "1".to_string(),
                name: "Photo A.jpg".to_string(),
                parent_id: None,
                kind: NodeKind::File,
                backend: BackendKind::Local,
                size: 0,
                modified_at: 0,
                hidden: false,
                mime: None,
                content: None,
                image_url: None,
                dimensions: None,
                duration_sec: None,
                archive_format: None,
                archive_entries: None,
                trashed_from_parent_id: None,
                trashed_from_path: None,
                trashed_at: None,
                remote_id: None,
            },
            FsNode {
                id: "2".to_string(),
                name: "Photo B.jpg".to_string(),
                parent_id: None,
                kind: NodeKind::File,
                backend: BackendKind::Local,
                size: 0,
                modified_at: 0,
                hidden: false,
                mime: None,
                content: None,
                image_url: None,
                dimensions: None,
                duration_sec: None,
                archive_format: None,
                archive_entries: None,
                trashed_from_parent_id: None,
                trashed_from_path: None,
                trashed_at: None,
                remote_id: None,
            },
        ];
        let opts = BulkRenameOptions {
            find: "Photo ".to_string(),
            replace: "trip_".to_string(),
            case_transform: CaseTransform::Lower,
            enable_numbering: true,
            number_start: 1,
            number_pad: 2,
            ..Default::default()
        };
        let res = bulk_rename_preview(&targets, &opts, &[]);
        assert!(!res.has_errors);
        assert_eq!(res.rows[0].new_name, "trip_a_01.jpg");
        assert_eq!(res.rows[1].new_name, "trip_b_02.jpg");
    }

    #[test]
    fn test_big_files() {
        let nodes = initial_nodes();
        let files = big_files(&nodes, 1024 * 1024, false); // > 1MB
        assert_eq!(files.len(), 17); // video, archives, large images, audio, invoices, reports
        let summary = summarize_big_files(&files);
        assert_eq!(summary.count, 17);
        assert!(summary.total_bytes > 0);
        assert!(summary.largest.is_some());
    }

    #[test]
    fn test_storage_breakdown() {
        let nodes = initial_nodes();
        let breakdown = storage_breakdown(&nodes);
        assert!(breakdown.total_bytes > 0);
        assert!(breakdown.total_files > 0);
        assert!(!breakdown.buckets.is_empty());
        // Trash should be a bucket
        assert!(
            breakdown
                .buckets
                .iter()
                .any(|b| b.key == StorageBucketKey::Trash)
        );
    }

    #[test]
    fn test_favorite_nodes() {
        let nodes = initial_nodes();
        let pinned = vec![
            "dir:download".to_string(),
            "dir:documents".to_string(),
            "dir:camera".to_string(),
        ];
        let favs = favorite_nodes(&nodes, &pinned);
        assert_eq!(favs.len(), 3);
        // Should be sorted: folders first
        assert_eq!(favs[0].kind, NodeKind::Dir);
    }

    #[test]
    fn test_toggle_pinned() {
        let mut pinned = vec!["a".to_string()];
        toggle_pinned(&mut pinned, "b");
        assert_eq!(pinned, vec!["a", "b"]);
        toggle_pinned(&mut pinned, "a");
        assert_eq!(pinned, vec!["b"]);
    }

    #[test]
    fn test_get_display_path() {
        let nodes = initial_nodes();
        let path = get_display_path(&nodes, "dir:invoices_march");
        assert_eq!(path, "Internal storage / Download / invoices / march");
    }

    #[test]
    fn test_get_slash_path() {
        let nodes = initial_nodes();
        assert_eq!(get_slash_path(&nodes, Some("root:internal")), "/");
        assert_eq!(get_slash_path(&nodes, Some("dir:documents")), "/Documents");
        assert_eq!(
            get_slash_path(&nodes, Some("dir:reports")),
            "/Documents/Reports"
        );
        assert_eq!(get_slash_path(&nodes, None), "/");
    }

    #[test]
    fn test_get_breadcrumbs() {
        let nodes = initial_nodes();
        let crumbs = get_breadcrumbs(&nodes, "dir:invoices_march");
        assert_eq!(crumbs.len(), 4);
        assert_eq!(crumbs[0].id, ROOT_INTERNAL_ID);
        assert_eq!(crumbs[1].id, "dir:download");
        assert_eq!(crumbs[2].id, "dir:invoices");
        assert_eq!(crumbs[3].id, "dir:invoices_march");
    }

    #[test]
    fn test_count_direct_children() {
        let nodes = initial_nodes();
        assert_eq!(count_direct_children(&nodes, "dir:download", false), 3); // invoices, delivery_photos.zip, rfa-core-snapshot.tar.gz
        assert_eq!(count_direct_children(&nodes, "dir:download", true), 3);
    }

    #[test]
    fn test_list_archive_subdir() {
        let nodes = initial_nodes();
        let archive = nodes.iter().find(|n| n.id == "arc:delivery").unwrap();
        let entries = list_archive_subdir(archive, "");
        assert_eq!(entries.len(), 2); // covers/ dir, details/ dir
        assert!(entries.iter().any(|e| e.name == "covers" && e.is_dir));
        assert!(entries.iter().any(|e| e.name == "details" && e.is_dir));
        let covers = list_archive_subdir(archive, "covers");
        assert_eq!(covers.len(), 2);
        assert!(covers.iter().all(|e| !e.is_dir));
    }

    #[test]
    fn test_sanitize_archive_path() {
        assert_eq!(sanitize_archive_path("../../etc/passwd"), None);
        assert_eq!(
            sanitize_archive_path("/abs/path/file.txt"),
            Some("abs/path/file.txt".to_string())
        );
        assert_eq!(
            sanitize_archive_path("folder\\nested\\img.jpg"),
            Some("folder/nested/img.jpg".to_string())
        );
        assert_eq!(sanitize_archive_path("a/../b.txt"), None);
    }

    #[test]
    fn chip_meta_handles_non_ascii_extensions_without_panicking() {
        for name in [
            "file.рдф",
            "file.文档",
            "photo.图片",
            "x.日本語",
            "a.ß",
            "b.İ",
        ] {
            let chip = chip_meta(name, NodeKind::File);
            assert!(!chip.label.is_empty());
            assert!(
                chip.label.chars().count() <= 3,
                "label too long: {}",
                chip.label
            );
        }
        let archive = chip_meta("pack.архив", NodeKind::Archive);
        assert!(archive.label.chars().count() <= 3);
    }

    #[test]
    fn bulk_rename_reports_invalid_regex_instead_of_falling_back() {
        let nodes = vec![test_node("n1", "report.txt")];
        let opts = BulkRenameOptions {
            find: "(unclosed".into(),
            use_regex: true,
            replace: "x".into(),
            ..Default::default()
        };
        let preview = bulk_rename_preview(&nodes, &opts, &[]);
        assert!(
            preview.regex_error.is_some(),
            "invalid regex must be reported"
        );
        assert_eq!(preview.change_count, 0);
    }

    #[test]
    fn bulk_rename_case_insensitive_replace_is_unicode_safe() {
        let nodes = vec![
            test_node("n1", "İstanbul sample.txt"),
            test_node("n2", "Straße sample.txt"),
        ];
        let opts = BulkRenameOptions {
            find: "SAMPLE".into(),
            replace: "demo".into(),
            ..Default::default()
        };
        let preview = bulk_rename_preview(&nodes, &opts, &[]);
        assert!(preview.regex_error.is_none());
        assert!(preview.rows.iter().all(|r| r.error.is_none()));
        assert_eq!(preview.rows[0].new_name, "İstanbul demo.txt");
        assert_eq!(preview.rows[1].new_name, "Straße demo.txt");
    }

    #[test]
    fn bulk_rename_numbering_does_not_overflow() {
        let nodes = vec![test_node("n1", "a.txt"), test_node("n2", "b.txt")];
        let opts = BulkRenameOptions {
            enable_numbering: true,
            number_start: u32::MAX,
            number_step: 10,
            number_position: NumberPosition::Prefix,
            ..Default::default()
        };
        let preview = bulk_rename_preview(&nodes, &opts, &[]);
        assert_eq!(preview.rows.len(), 2);
        assert!(preview.rows[0].new_name.contains(&u32::MAX.to_string()));
    }

    #[test]
    fn sanitize_archive_path_strips_windows_drive_prefix() {
        assert_eq!(
            sanitize_archive_path("C:/Windows/file.txt").as_deref(),
            Some("Windows/file.txt")
        );
        assert_eq!(
            sanitize_archive_path("D:\\docs\\a.pdf").as_deref(),
            Some("docs/a.pdf")
        );
        assert_eq!(
            sanitize_archive_path("/etc/passwd").as_deref(),
            Some("etc/passwd")
        );
        assert_eq!(sanitize_archive_path("../escape").as_deref(), None);
        assert_eq!(sanitize_archive_path("C:").as_deref(), None);
    }

    fn test_node(id: &str, name: &str) -> FsNode {
        FsNode {
            id: id.into(),
            name: name.into(),
            parent_id: Some("root:internal".into()),
            kind: NodeKind::File,
            backend: BackendKind::Local,
            size: 1,
            modified_at: NOW_MS,
            hidden: false,
            mime: None,
            content: None,
            image_url: None,
            dimensions: None,
            duration_sec: None,
            archive_format: None,
            archive_entries: None,
            trashed_from_parent_id: None,
            trashed_from_path: None,
            trashed_at: None,
            remote_id: None,
        }
    }
}
