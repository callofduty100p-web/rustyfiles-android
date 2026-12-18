//! Natural, case-insensitive name sorting and sort permutations.
//!
//! The comparison weights, digit-run handling and collator-hook semantics are
//! adapted from gelenmedya/rustyfiles `crates/rf-core/src/sort.rs` (commit
//! `2fab328136c265ca2cedc6781af96cbe281e33af`, MIT, copyright (c) 2026 Özer
//! Güzel (gelenmedya)). Changes for `rfa-core`: operates on `EntryView` rows in
//! the struct-of-arrays arena, sorts a `u32` permutation with a stable
//! original-index tie-break, takes an explicit `&dyn CharCollator` hook (plus a
//! process-wide Android-friendly install hook), and drops the unused
//! upper/lower/title helpers and multi-column chains.
//!
//! Ordering rules (Explorer-like):
//! - ASCII punctuation/symbols < digits < letters; case-insensitive.
//! - Digit runs compare numerically ("file2" < "file10"), arbitrary length,
//!   shorter zero-padded run first as a stable tie-break ("file02" > "file2").
//! - Latin letters in alphabet order; Turkish `ç ğ ı ö ş ü` sit next to their
//!   base letter. Turkish `I`/`i` casing is opt-in via [`set_turkish_collation`].
//! - Everything else sorts after letters by code point, unless both characters
//!   are in that "other" class and a collator is installed; then the collator
//!   orders that pair (Android `java.text.Collator` gives pinyin/kana order).
//!   The collator is never consulted for a pair the built-in weights place, so
//!   there is one source of order per pair and the order stays total.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, OnceLock};

use rfa_api::{SortDir, SortKey, SortSpec};

use crate::arena::{EntryArena, EntryView};

/// Locale/collation hook for characters the built-in weights cannot place.
///
/// Android installs an implementation backed by `java.text.Collator` (pinyin,
/// kana, ...) once at startup through [`set_char_collator`]; tests pass an
/// explicit collator to [`natural_cmp_with`] / `EntryArena::sort_with`.
pub trait CharCollator: Send + Sync {
    fn compare(&self, a: char, b: char) -> Ordering;
}

impl<F> CharCollator for F
where
    F: Fn(char, char) -> Ordering + Send + Sync,
{
    fn compare(&self, a: char, b: char) -> Ordering {
        self(a, b)
    }
}

static COLLATOR: OnceLock<Arc<dyn CharCollator>> = OnceLock::new();

/// Installs the process-wide collator (first call wins; ignored afterwards, like
/// the upstream `OnceLock` hook). Characters the weights cannot place keep code
/// point order until this is called.
pub fn set_char_collator(collator: Arc<dyn CharCollator>) {
    let _ = COLLATOR.set(collator);
}

fn global_collator() -> Option<&'static dyn CharCollator> {
    COLLATOR.get().map(|c| c.as_ref())
}

static TURKISH: AtomicBool = AtomicBool::new(false);

/// Enables Turkish `I`/`i` casing rules for name comparison (set once at startup
/// from the user locale). Default is off.
pub fn set_turkish_collation(on: bool) {
    TURKISH.store(on, AtomicOrdering::Relaxed);
}

/// Natural name comparison using the process-wide collator hook, if installed.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    natural_cmp_inner(global_collator(), a, b)
}

/// Natural name comparison with an explicit collator (does not read or modify
/// the process-wide hook).
pub fn natural_cmp_with(collator: &dyn CharCollator, a: &str, b: &str) -> Ordering {
    natural_cmp_inner(Some(collator), a, b)
}

/// Natural comparison with an optional collator.
pub fn natural_cmp_opt(collator: Option<&dyn CharCollator>, a: &str, b: &str) -> Ordering {
    natural_cmp_inner(collator, a, b)
}

fn natural_cmp_inner(collator: Option<&dyn CharCollator>, a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return natural_ascii(a.as_bytes(), b.as_bytes()).then_with(|| a.cmp(b));
    }
    let mut ai = a.char_indices().peekable();
    let mut bi = b.char_indices().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b), // exact-byte tie-break
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some((ia, ca)), Some((ib, cb))) => {
                if ca.is_ascii_digit() && cb.is_ascii_digit() {
                    let ea = digit_end(a.as_bytes(), ia);
                    let eb = digit_end(b.as_bytes(), ib);
                    let ordering = cmp_digits(&a.as_bytes()[ia..ea], &b.as_bytes()[ib..eb]);
                    if ordering != Ordering::Equal {
                        return ordering;
                    }
                    while ai.peek().is_some_and(|(i, _)| *i < ea) {
                        ai.next();
                    }
                    while bi.peek().is_some_and(|(i, _)| *i < eb) {
                        bi.next();
                    }
                } else {
                    let (la, lb) = (rank(ca), rank(cb));
                    if la != lb {
                        if la >= OTHER
                            && lb >= OTHER
                            && let Some(order) = collator
                                .map(|c| c.compare(ca, cb))
                                .filter(|o| *o != Ordering::Equal)
                        {
                            return order;
                        }
                        return la.cmp(&lb);
                    }
                    ai.next();
                    bi.next();
                }
            }
        }
    }
}

fn digit_end(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// Numeric comparison of two digit runs of any length (no overflow), then the
/// shorter zero-padded run first.
fn cmp_digits(x: &[u8], y: &[u8]) -> Ordering {
    let tx = &x[x.iter().take_while(|&&c| c == b'0').count()..];
    let ty = &y[y.iter().take_while(|&&c| c == b'0').count()..];
    tx.len()
        .cmp(&ty.len())
        .then_with(|| tx.cmp(ty))
        .then_with(|| x.len().cmp(&y.len()))
}

fn natural_ascii(a: &[u8], b: &[u8]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (ea, eb) = (digit_end(a, i), digit_end(b, j));
            let ordering = cmp_digits(&a[i..ea], &b[j..eb]);
            if ordering != Ordering::Equal {
                return ordering;
            }
            i = ea;
            j = eb;
        } else {
            let (la, lb) = (rank(ca as char), rank(cb as char));
            if la != lb {
                return la.cmp(&lb);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// First weight of a character the built-in table cannot place: every placed
/// character sorts below this, so pairs above it belong to the collator.
const OTHER: u32 = 0x10000;

#[inline]
fn rank(c: char) -> u32 {
    const LETTERS: u32 = 0x1000;
    const DIGITS: u32 = 0x100;
    let r = |b: char| LETTERS + (b as u32 - 'a' as u32) * 4;
    let c = match c {
        'I' if TURKISH.load(AtomicOrdering::Relaxed) => 'ı',
        'İ' => 'i',
        _ => c,
    };
    let l = if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    };
    match l {
        'a'..='z' => r(l),
        '0'..='9' => DIGITS + l as u32,
        'ç' => r('c') + 2,
        'ğ' => r('g') + 2,
        'ı' => r('i') - 2,
        'ö' => r('o') + 2,
        'ş' => r('s') + 2,
        'ü' => r('u') + 2,
        _ if l.is_ascii() => l as u32,
        _ => OTHER + l as u32,
    }
}

fn directed(dir: SortDir, ordering: Ordering) -> Ordering {
    match dir {
        SortDir::Ascending => ordering,
        SortDir::Descending => ordering.reverse(),
    }
}

/// Compare two entry views under `spec` and an optional collator. Folders-first
/// is independent of direction (folders stay above files in both directions,
/// matching upstream). Ties on key and name fall back to ascending arena id so
/// the order is total and stable even for duplicate names.
pub fn compare_entries(
    spec: &SortSpec,
    collator: Option<&dyn CharCollator>,
    a: EntryView<'_>,
    b: EntryView<'_>,
) -> Ordering {
    if spec.dirs_first && a.is_dir() != b.is_dir() {
        return if a.is_dir() {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let by_name = || natural_cmp_opt(collator, a.name(), b.name());
    let primary = match spec.key {
        SortKey::Name => by_name(),
        SortKey::Modified => a.modified_ms().cmp(&b.modified_ms()).then_with(by_name),
        SortKey::Created => a.created_ms().cmp(&b.created_ms()).then_with(by_name),
        SortKey::Size => a.size().cmp(&b.size()).then_with(by_name),
        SortKey::Type => a.extension().cmp(b.extension()).then_with(by_name),
    };
    directed(spec.dir, primary).then_with(|| a.index().cmp(&b.index()))
}

impl EntryArena {
    /// Sort the `u32` permutation in place for `spec`, using the process-wide
    /// collator hook if one was installed. No heap allocation per row; the
    /// permutation vector is moved out and back rather than reallocated.
    pub fn sort(&mut self, spec: &SortSpec) {
        let collator = global_collator();
        self.sort_perm(spec, collator);
    }

    /// Sort with an explicit collator (`None` = built-in weights only).
    pub fn sort_with(&mut self, spec: &SortSpec, collator: Option<&dyn CharCollator>) {
        self.sort_perm(spec, collator);
    }

    fn sort_perm(&mut self, spec: &SortSpec, collator: Option<&dyn CharCollator>) {
        if self.len() <= 1 {
            return;
        }
        let mut perm = self.take_perm();
        if perm.len() != self.len() {
            // Defensive: perm is always kept in sync by insert/clear/reset.
            perm.clear();
            perm.extend(0..self.len() as u32);
        }
        let arena: &EntryArena = self;
        perm.sort_unstable_by(|&a, &b| {
            compare_entries(spec, collator, arena.view(a), arena.view(b))
        });
        self.put_perm(perm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::{Kind, Meta, SortDir, SortKey, SortSpec};

    fn e(arena: &mut EntryArena, name: &str, kind: Kind, size: u64, modified: i64) -> u32 {
        let id = arena.push_str(name, kind);
        arena.set_meta(
            id,
            &Meta {
                kind,
                size,
                modified_ms: modified,
                created_ms: modified,
                attributes: 0,
                mime: None,
            },
        );
        id
    }

    fn sorted_names(arena: &mut EntryArena, spec: &SortSpec) -> Vec<String> {
        arena.sort(spec);
        arena.iter_permuted().map(|v| v.name().to_owned()).collect()
    }

    #[test]
    fn natural_order_matches_upstream_examples() {
        let mut v = vec!["file10", "File2", "file1", "a", "B", "file02"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["a", "B", "file1", "File2", "file02", "file10"]);

        let mut t = vec!["dosya10", "Çalışma2", "dosya2", "çalışma10", "Dosya1"];
        t.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            t,
            vec!["Çalışma2", "çalışma10", "Dosya1", "dosya2", "dosya10"]
        );

        assert_eq!(
            natural_cmp("x99999999999999999999999", "x100000000000000000000000"),
            Ordering::Less
        );

        let mut tr = vec![
            "Zebra", "Çanta", "Dosya", "Ceket", "Şeker", "Su", "Tuz", "Ödev", "Ov", "Üzüm", "Uçak",
            "Vazo", "ılık", "iki", "hava", "ğ", "h",
        ];
        tr.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            tr,
            vec![
                "Ceket", "Çanta", "Dosya", "ğ", "h", "hava", "ılık", "iki", "Ov", "Ödev", "Su",
                "Şeker", "Tuz", "Uçak", "Üzüm", "Vazo", "Zebra"
            ]
        );

        let words = [
            "a", "B", "_x", "ç", "c", "I", "ı", "i", "İ", "z", "10", "9", "~", "é", "e",
        ];
        for x in words {
            for y in words {
                assert_eq!(natural_cmp(x, y), natural_cmp(y, x).reverse(), "{x} {y}");
            }
        }
    }

    #[test]
    fn signs_before_digits_and_digits_before_letters() {
        let mut v = vec![
            "2_test.txt",
            "a.txt",
            "1_test.txt",
            "_test.txt",
            "~x",
            "[x]",
            "9",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            vec![
                "[x]",
                "_test.txt",
                "~x",
                "1_test.txt",
                "2_test.txt",
                "9",
                "a.txt"
            ]
        );
        assert_eq!(natural_cmp("a_1", "a1"), Ordering::Less);
    }

    #[test]
    fn collator_orders_other_scripts_and_is_never_asked_for_placed_pairs() {
        fn pinyin(a: char, b: char) -> Ordering {
            let weight = |c| match c {
                '白' => 0,
                '大' => 1,
                '电' => 2,
                '苹' => 3,
                _ => 4,
            };
            weight(a).cmp(&weight(b))
        }
        let mut v = vec!["苹果", "白菜", "大米", "电脑"];
        v.sort_by(|a, b| natural_cmp_with(&pinyin, a, b));
        assert_eq!(v, vec!["白菜", "大米", "电脑", "苹果"]);

        fn never(_: char, _: char) -> Ordering {
            panic!("placed characters must not ask the collator")
        }
        assert_eq!(natural_cmp_with(&never, "file2", "file10"), Ordering::Less);
        assert_eq!(
            natural_cmp_with(&never, "苹.txt", "a.txt"),
            Ordering::Greater
        );
        assert_eq!(
            natural_cmp_with(&never, "苹.txt", "1.txt"),
            Ordering::Greater
        );
    }

    #[test]
    fn sort_spec_keys_and_directions() {
        let mut arena = EntryArena::new();
        e(&mut arena, "zdir", Kind::Dir, 0, 1);
        e(&mut arena, "adir", Kind::Dir, 0, 2);
        e(&mut arena, "big.bin", Kind::File, 100, 1);
        e(&mut arena, "small.bin", Kind::File, 100, 1);
        e(&mut arena, "doc.pdf", Kind::File, 30, 9);

        let name = SortSpec::default();
        assert_eq!(
            sorted_names(&mut arena, &name),
            ["adir", "zdir", "big.bin", "doc.pdf", "small.bin"]
        );

        let size_desc = SortSpec {
            key: SortKey::Size,
            dir: SortDir::Descending,
            dirs_first: true,
        };
        // Ties on the key (including the name tie-break) follow the direction,
        // matching upstream rf-core: descending reverses equal-size names too.
        assert_eq!(
            sorted_names(&mut arena, &size_desc),
            ["zdir", "adir", "small.bin", "big.bin", "doc.pdf"]
        );

        let no_dirs_first = SortSpec {
            dirs_first: false,
            ..size_desc
        };
        assert_eq!(
            sorted_names(&mut arena, &no_dirs_first),
            ["small.bin", "big.bin", "doc.pdf", "zdir", "adir"]
        );

        let type_asc = SortSpec {
            key: SortKey::Type,
            dir: SortDir::Ascending,
            dirs_first: true,
        };
        assert_eq!(
            sorted_names(&mut arena, &type_asc),
            ["adir", "zdir", "big.bin", "small.bin", "doc.pdf"]
        );

        let created_desc = SortSpec {
            key: SortKey::Created,
            dir: SortDir::Descending,
            dirs_first: false,
        };
        assert_eq!(
            sorted_names(&mut arena, &created_desc),
            ["doc.pdf", "adir", "zdir", "small.bin", "big.bin"]
        );
    }

    #[test]
    fn duplicate_entries_keep_insertion_order_under_any_key() {
        let mut arena = EntryArena::new();
        for _ in 0..4 {
            e(&mut arena, "same", Kind::File, 5, 7);
        }
        e(&mut arena, "other", Kind::File, 5, 7);
        let spec = SortSpec {
            key: SortKey::Size,
            dir: SortDir::Descending,
            dirs_first: false,
        };
        arena.sort(&spec);
        let ids: Vec<u32> = arena.perm().to_vec();
        // equal key+name first four preserve 0,1,2,3; different name follows
        assert_eq!(&ids[..4], &[0, 1, 2, 3]);
        assert_eq!(ids[4], 4);
    }
}
