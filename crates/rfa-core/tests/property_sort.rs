//! Property tests for natural comparison (Unicode/numeric), sort stability and
//! ordering correctness across all sort keys and directions.

use std::cmp::Ordering;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

use rfa_api::{Kind, Meta, SmallText, SortDir, SortKey, SortSpec};
use rfa_core::{
    CharCollator, EntryArena, compare_entries, natural_cmp, natural_cmp_with, set_char_collator,
};

fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.0)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn pinyin(a: char, b: char) -> Ordering {
    let weight = |c| match c {
        '白' => 0,
        '大' => 1,
        '电' => 2,
        '苹' => 3,
        'あ' => 0,
        'い' => 1,
        'う' => 2,
        _ => 4,
    };
    weight(a).cmp(&weight(b))
}

struct CountingCollator {
    calls: AtomicUsize,
}

impl CharCollator for CountingCollator {
    fn compare(&self, a: char, b: char) -> Ordering {
        self.calls.fetch_add(1, AtomicOrdering::Relaxed);
        pinyin(a, b)
    }
}

/// Straightforward ASCII-only reference implementation of the documented
/// natural order (used to fuzz the optimized implementation).
fn reference_ascii_cmp(a: &str, b: &str) -> Ordering {
    fn weight(c: u8) -> u32 {
        let lower = c.to_ascii_lowercase();
        match lower {
            b'a'..=b'z' => 0x1000 + (lower - b'a') as u32 * 4,
            b'0'..=b'9' => 0x100 + lower as u32,
            _ => lower as u32,
        }
    }
    fn digits(s: &[u8], mut i: usize) -> usize {
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
        }
        i
    }
    fn cmp_run(x: &[u8], y: &[u8]) -> Ordering {
        let tx = &x[x.iter().take_while(|&&c| c == b'0').count()..];
        let ty = &y[y.iter().take_while(|&&c| c == b'0').count()..];
        tx.len()
            .cmp(&ty.len())
            .then_with(|| tx.cmp(ty))
            .then_with(|| x.len().cmp(&y.len()))
    }
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < ab.len() && j < bb.len() {
        let (ca, cb) = (ab[i], bb[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (ea, eb) = (digits(ab, i), digits(bb, j));
            let o = cmp_run(&ab[i..ea], &bb[j..eb]);
            if o != Ordering::Equal {
                return o;
            }
            i = ea;
            j = eb;
        } else {
            let (wa, wb) = (weight(ca), weight(cb));
            if wa != wb {
                return wa.cmp(&wb);
            }
            i += 1;
            j += 1;
        }
    }
    (ab.len() - i).cmp(&(bb.len() - j)).then_with(|| a.cmp(b))
}

#[test]
fn natural_cmp_agrees_with_ascii_reference_on_random_names() {
    let alphabet: &[u8] = b"abABzZ019_-~.[] xyzFILEfile";
    let mut rng = Rng(0xA11C_E501);
    let mut names = Vec::new();
    for _ in 0..120 {
        let len = 1 + rng.below(14);
        let mut name = String::new();
        for _ in 0..len {
            name.push(alphabet[rng.below(alphabet.len())] as char);
        }
        names.push(name);
    }
    // Add explicit numeric edge cases.
    names.extend(
        [
            "file1",
            "file01",
            "file001",
            "file2",
            "file02",
            "file10",
            "file9",
            "file000",
            "a99999999999999999999999",
            "a100000000000000000000000",
            "A001",
            "a1b2",
            "a1b10",
            "a10b2",
            "_x",
            "0",
            "00",
            "~",
            "[",
            "a",
            "A",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    for a in &names {
        for b in &names {
            assert_eq!(
                natural_cmp_with(&pinyin, a, b),
                reference_ascii_cmp(a, b),
                "a={a:?} b={b:?}"
            );
            assert_eq!(
                natural_cmp_with(&pinyin, a, b),
                natural_cmp_with(&pinyin, b, a).reverse(),
                "antisymmetry a={a:?} b={b:?}"
            );
        }
    }
}

#[test]
fn natural_order_is_total_over_unicode_numeric_mixed_alphabet() {
    let tokens = [
        "-",
        "_",
        "~",
        "0",
        "00",
        "1",
        "01",
        "2",
        "10",
        "a",
        "A",
        "a1",
        "a01",
        "a2",
        "a10",
        "é",
        "e",
        "e\u{0301}",
        "ç",
        "c",
        "Ç",
        "ğ",
        "g",
        "ı",
        "i",
        "İ",
        "I",
        "ö",
        "o",
        "ş",
        "s",
        "ü",
        "u",
        "z",
        "Z",
        "白",
        "大",
        "电",
        "苹",
        "あ",
        "い",
        "う",
        "苹果",
        "白菜1",
        "白菜01",
        "白菜2",
        "😀",
        "日本語",
        "한국어",
    ];
    for x in tokens {
        for y in tokens {
            let xy = natural_cmp_with(&pinyin, x, y);
            assert_eq!(
                xy,
                natural_cmp_with(&pinyin, y, x).reverse(),
                "antisymmetry {x:?} {y:?}"
            );
            for z in tokens {
                if xy == Ordering::Greater {
                    continue;
                }
                let yz = natural_cmp_with(&pinyin, y, z);
                if yz == Ordering::Greater {
                    continue;
                }
                assert_ne!(
                    natural_cmp_with(&pinyin, x, z),
                    Ordering::Greater,
                    "transitivity {x:?} <= {y:?} <= {z:?}"
                );
            }
        }
    }
    // Pinyin collator orders Han characters among themselves.
    assert_eq!(natural_cmp_with(&pinyin, "白菜", "大米"), Ordering::Less);
    assert_eq!(natural_cmp_with(&pinyin, "大米", "电脑"), Ordering::Less);
    assert_eq!(natural_cmp_with(&pinyin, "电脑", "苹果"), Ordering::Less);
    // Unicode combining sequence does not panic or break antisymmetry.
    assert_eq!(
        natural_cmp_with(&pinyin, "café", "cafe\u{0301}"),
        Ordering::Greater
    );
    // Numeric edge cases without overflow.
    assert_eq!(
        natural_cmp_with(&pinyin, "x18446744073709551616", "x18446744073709551615"),
        Ordering::Greater
    );
    assert_eq!(natural_cmp_with(&pinyin, "file2", "file10"), Ordering::Less);
    assert_eq!(natural_cmp_with(&pinyin, "file2", "file02"), Ordering::Less);
}

#[test]
fn collator_is_only_consulted_for_pairs_the_weights_cannot_place() {
    let collator = CountingCollator {
        calls: AtomicUsize::new(0),
    };
    assert_eq!(
        natural_cmp_with(&collator, "file2", "file10"),
        Ordering::Less
    );
    assert_eq!(natural_cmp_with(&collator, "é", "e"), Ordering::Greater);
    assert_eq!(
        natural_cmp_with(&collator, "_test", "1_test"),
        Ordering::Less
    );
    assert_eq!(natural_cmp_with(&collator, "苹", "a"), Ordering::Greater);
    assert_eq!(collator.calls.load(AtomicOrdering::Relaxed), 0);
    assert_eq!(natural_cmp_with(&collator, "苹", "白"), Ordering::Greater);
    assert_eq!(collator.calls.load(AtomicOrdering::Relaxed), 1);
}

#[test]
fn global_collator_hook_works_for_android_style_install() {
    set_char_collator(Arc::new(pinyin));
    assert_eq!(natural_cmp("苹果", "白菜"), Ordering::Greater);
    let mut arena = EntryArena::new();
    for name in ["苹果", "白菜", "大米", "电脑", "a.txt"] {
        arena.push_str(name, Kind::File);
    }
    arena.sort(&SortSpec::default());
    let names: Vec<&str> = arena.iter_permuted().map(|v| v.name()).collect();
    assert_eq!(names, ["a.txt", "白菜", "大米", "电脑", "苹果"]);
}

#[test]
fn sort_permutation_is_total_stable_and_dirs_first_for_random_listings() {
    let name_tokens = [
        "a",
        "A",
        "b",
        "file",
        "file1",
        "file02",
        "file2",
        "file10",
        "_x",
        "~",
        "ç",
        "Ç",
        "İ",
        "i",
        "ı",
        "白",
        "大",
        "电",
        "苹",
        "あ",
        "é",
        "e\u{0301}",
        "照片",
        "ملف",
        "Zürich",
    ];
    let mut rng = Rng(0x5EED_1234);
    let specs = [
        SortSpec::default(),
        SortSpec {
            key: SortKey::Name,
            dir: SortDir::Descending,
            dirs_first: true,
        },
        SortSpec {
            key: SortKey::Name,
            dir: SortDir::Ascending,
            dirs_first: false,
        },
        SortSpec {
            key: SortKey::Size,
            dir: SortDir::Descending,
            dirs_first: true,
        },
        SortSpec {
            key: SortKey::Size,
            dir: SortDir::Ascending,
            dirs_first: false,
        },
        SortSpec {
            key: SortKey::Modified,
            dir: SortDir::Descending,
            dirs_first: true,
        },
        SortSpec {
            key: SortKey::Modified,
            dir: SortDir::Ascending,
            dirs_first: false,
        },
        SortSpec {
            key: SortKey::Created,
            dir: SortDir::Descending,
            dirs_first: true,
        },
        SortSpec {
            key: SortKey::Type,
            dir: SortDir::Ascending,
            dirs_first: true,
        },
        SortSpec {
            key: SortKey::Type,
            dir: SortDir::Descending,
            dirs_first: false,
        },
    ];
    for trial in 0..30 {
        let mut arena = EntryArena::new();
        let n = 1 + rng.below(70);
        let mut duplicate_groups: Vec<Vec<u32>> = Vec::new();
        let mut index = 0usize;
        while index < n {
            let kind = match rng.below(8) {
                0 => Kind::Dir,
                1 => Kind::Symlink,
                2 => Kind::Other,
                _ => Kind::File,
            };
            let size = (rng.below(6) * 1000) as u64;
            let modified = 1_700_000_000_000i64 + (rng.below(5) * 60_000) as i64;
            let created = modified - (rng.below(4) * 1000) as i64;
            let mime = if rng.below(3) == 0 {
                SmallText::new("text/plain")
            } else {
                None
            };
            let duplicate = rng.below(5) == 0;
            let copies = if duplicate { 2 + rng.below(3) } else { 1 };
            let mut name = String::new();
            let parts = 1 + rng.below(3);
            for part in 0..parts {
                if part > 0 {
                    name.push_str([".", " ", "_", "-"][rng.below(4)]);
                }
                name.push_str(name_tokens[rng.below(name_tokens.len())]);
                if rng.below(2) == 0 {
                    name.push_str(&format!("{}", rng.below(30)));
                }
            }
            let mut group = Vec::new();
            for _ in 0..copies {
                if index >= n {
                    break;
                }
                let id = arena.push_str(&name, kind);
                arena.set_meta(
                    id,
                    &Meta {
                        kind,
                        size,
                        modified_ms: modified,
                        created_ms: created,
                        attributes: (rng.below(64)) as u32,
                        mime,
                    },
                );
                group.push(id);
                index += 1;
            }
            if group.len() > 1 {
                duplicate_groups.push(group);
            }
        }

        for spec in &specs {
            let mut sorted = arena.clone();
            sorted.sort_with(spec, Some(&pinyin));
            let perm = sorted.perm().to_vec();
            assert_eq!(perm.len(), n);
            let mut seen = vec![false; n];
            for &id in &perm {
                let idx = id as usize;
                assert!(idx < n && !seen[idx], "invalid permutation");
                seen[idx] = true;
            }
            // Adjacent pairs respect the comparator.
            for pair in perm.windows(2) {
                let a = sorted.view(pair[0]);
                let b = sorted.view(pair[1]);
                assert_ne!(
                    compare_entries(spec, Some(&pinyin), a, b),
                    Ordering::Greater,
                    "trial {trial} spec {spec:?}: {:?} before {:?}",
                    a.name(),
                    b.name()
                );
            }
            // Folders-first invariant.
            if spec.dirs_first {
                let mut saw_file = false;
                for &id in &perm {
                    let view = sorted.view(id);
                    if view.is_dir() {
                        assert!(!saw_file, "dir after file in dirs-first sort");
                    } else {
                        saw_file = true;
                    }
                }
            }
            // Duplicate rows (same name, kind and metadata) keep insertion order.
            for group in &duplicate_groups {
                let positions: Vec<u32> = perm
                    .iter()
                    .copied()
                    .filter(|id| group.contains(id))
                    .collect();
                let mut sorted_positions = positions.clone();
                sorted_positions.sort_unstable();
                assert_eq!(positions, sorted_positions, "unstable duplicate order");
            }
        }
    }
}

#[test]
fn type_sort_orders_by_interned_extension_then_natural_name() {
    let mut arena = EntryArena::new();
    for (name, kind) in [
        ("b.TXT", Kind::File),
        ("a.txt", Kind::File),
        ("c.bin", Kind::File),
        ("d.ZIP", Kind::File),
        ("nodot", Kind::File),
        ("adir", Kind::Dir),
    ] {
        arena.push_str(name, kind);
    }
    let spec = SortSpec {
        key: SortKey::Type,
        dir: SortDir::Ascending,
        dirs_first: true,
    };
    arena.sort_with(&spec, None);
    let names: Vec<&str> = arena.iter_permuted().map(|v| v.name()).collect();
    // dirs first, then empty extension, then bin, then txt (a.txt < b.TXT), then zip.
    assert_eq!(names, ["adir", "nodot", "c.bin", "a.txt", "b.TXT", "d.ZIP"]);
}
