//! Deterministic benchmark fixture generator (std only; host and Android/device usable).
//!
//! Usage:
//!   rfa-fixture-gen --root <dir> [--sets 1k,10k,100k,deep,unicode,longnames,mixed,symlinks]
//!                   [--seed 20261219] [--deep-depth 24] [--symlinks auto|on|off] [--out <file>]
//!
//! `--sets all` expands to 1k,10k,100k,1m,deep,unicode,longnames,mixed,symlinks.
//! Writes a JSON manifest (`rfa-fixtures/1`) to stdout (and `--out`). No fixture data is
//! committed; everything is generated on demand. Deterministic for a given (seed, sets, depth).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const WORDS: &[&str] = &[
    "alpha",
    "bravo",
    "charlie",
    "delta",
    "echo",
    "foxtrot",
    "golf",
    "hotel",
    "india",
    "juliet",
    "kilo",
    "lima",
    "mike",
    "november",
    "oscar",
    "papa",
    "quebec",
    "romeo",
    "sierra",
    "tango",
    "uniform",
    "victor",
    "whiskey",
    "xray",
    "yankee",
    "zulu",
    "report",
    "invoice",
    "photo",
    "backup",
    "project",
    "draft",
    "final",
    "notes",
    "budget",
    "scan",
    "archive",
    "meeting",
    "résumé",
    "café",
    "naïve",
    "straße",
    "İstanbul",
    "ğüneş",
    "日本語",
    "ファイル",
    "ملف",
    "документ",
    "한국어",
    "data",
    "video",
    "music",
    "config",
    "readme",
];

const EXTS: &[&str] = &[
    "txt", "md", "rs", "c", "json", "toml", "log", "bin", "jpg", "png", "pdf", "mp4", "mp3", "zip",
    "tar.gz", "JPG", "TXT", "",
];

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[derive(Default)]
struct SetStats {
    name: String,
    dir: String,
    count: usize,
    files: usize,
    dirs: usize,
    symlinks: usize,
    skipped: usize,
    elapsed_ms: f64,
}

struct Generator {
    root: PathBuf,
    deep_depth: usize,
    symlink_mode: String,
    symlinks_supported: bool,
    symlinks_created: usize,
    total_skipped: usize,
    skipped_names: Vec<String>,
}

impl Generator {
    fn skip(&mut self, what: &str, err: &std::io::Error) {
        self.total_skipped += 1;
        if self.skipped_names.len() < 64 {
            self.skipped_names.push(format!("{what}: {err}"));
        }
    }

    fn write_patterned(
        &mut self,
        path: &Path,
        size: usize,
        idx: usize,
    ) -> Result<(), std::io::Error> {
        let mut f = File::create(path)?;
        if size == 0 {
            return Ok(());
        }
        // Deterministic repeating 64 KiB pattern keyed by `idx`.
        let mut chunk = vec![0u8; 65_536.min(size)];
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = ((idx.wrapping_mul(31).wrapping_add(i * 7)) & 0xFF) as u8;
        }
        let mut remaining = size;
        while remaining > 0 {
            let n = remaining.min(chunk.len());
            f.write_all(&chunk[..n])?;
            remaining -= n;
        }
        Ok(())
    }

    fn flat_name(&mut self, rng: &mut Rng, idx: usize) -> String {
        if idx.is_multiple_of(97) {
            // Some compound and unicode names among the flat entries.
            let w1 = WORDS[rng.below(WORDS.len())];
            let w2 = WORDS[rng.below(WORDS.len())];
            format!("{w1}-{w2}")
        } else {
            WORDS[rng.below(WORDS.len())].to_string()
        }
    }

    fn create_flat(&mut self, rng: &mut Rng, set: &str, dirname: &str, count: usize) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: set.to_string(),
            dir: dirname.to_string(),
            ..Default::default()
        };
        let dir = self.root.join(dirname);
        if let Err(e) = fs::create_dir_all(&dir) {
            self.skip(dirname, &e);
            st.skipped += 1;
            st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
            return st;
        }
        for idx in 0..count {
            let base = self.flat_name(rng, idx);
            if idx % 13 == 0 {
                let name = format!("d_{base}_{idx:07}");
                match fs::create_dir(dir.join(&name)) {
                    Ok(()) => st.dirs += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.dirs += 1,
                    Err(e) => {
                        self.skip(&name, &e);
                        st.skipped += 1;
                    }
                }
            } else {
                let ext = EXTS[rng.below(EXTS.len())];
                let name = if ext.is_empty() {
                    format!("{base}_{idx:07}")
                } else {
                    format!("{base}_{idx:07}.{ext}")
                };
                let size = if idx % 997 == 0 { 32 } else { 0 };
                let path = dir.join(&name);
                let res = if size == 0 {
                    File::create(&path).map(|_| ())
                } else {
                    self.write_patterned(&path, size, idx)
                };
                match res {
                    Ok(()) => st.files += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.files += 1,
                    Err(e) => {
                        self.skip(&name, &e);
                        st.skipped += 1;
                    }
                }
            }
        }
        st.count = st.files + st.dirs + st.symlinks;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }

    fn create_deep(&mut self) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: "deep".to_string(),
            dir: "deep".to_string(),
            ..Default::default()
        };
        let mut cur = self.root.join("deep");
        for level in 0..self.deep_depth {
            let d = cur.join(format!("d{level:02}"));
            match fs::create_dir_all(&d) {
                Ok(()) => st.dirs += 1,
                Err(e) => {
                    self.skip(&format!("deep/d{level:02}"), &e);
                    st.skipped += 1;
                    break;
                }
            }
            for (stem, ext) in [("f", "txt"), ("n", "md")] {
                let name = format!("{stem}{level:02}.{ext}");
                match File::create(d.join(&name)) {
                    Ok(_) => st.files += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.files += 1,
                    Err(e) => {
                        self.skip(&name, &e);
                        st.skipped += 1;
                    }
                }
            }
            cur = d;
        }
        // A few leaf files at the deepest directory.
        for i in 0..5 {
            let name = format!("leaf-{i}.bin");
            match File::create(cur.join(&name)) {
                Ok(_) => st.files += 1,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.files += 1,
                Err(e) => {
                    self.skip(&name, &e);
                    st.skipped += 1;
                }
            }
        }
        st.count = st.files + st.dirs;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }

    fn create_unicode(&mut self) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: "unicode".to_string(),
            dir: "unicode".to_string(),
            ..Default::default()
        };
        let dir = self.root.join("unicode");
        if let Err(e) = fs::create_dir_all(&dir) {
            self.skip("unicode", &e);
            st.skipped += 1;
            return st;
        }
        let names: &[&str] = &[
            "ğüneş-ışığı.txt",
            "İstanbul-İzmir.TXT",
            "ıspanak-İĞÜŞÖÇ.md",
            "çay-şeker-öğün.txt",
            "straße-café.txt",
            "naïve-résumé.md",
            "résumé.pdf",
            "café.jpg",
            "日本語のファイル.txt",
            "ファイル名.md",
            "中文文件.txt",
            "한국어-파일.txt",
            "документ.txt",
            "файл-копия.md",
            "ملف-عربي.txt",
            "ملف ثانٍ.md",
            "ελληνικά.txt",
            "עברית.txt",
            "हिन्दी.txt",
            "ไทย.txt",
            "emoji-😀-📁-🚀.txt",
            "emoji-👨‍👩‍👧‍👦.jpg",
            "math-∑-∞-√.md",
            "space in name.txt",
            "two  spaces.txt",
            "dots..inside.txt",
            "e\u{0301}-combining.txt",
            "\u{00e9}-precomposed.txt",
            "\u{0041}\u{030a}-ring.txt",
            ".hidden-unicode-ğ.txt",
            "..double-dot-start.txt",
            "UPPER-lower-MiXeD.TxT",
            "no-extension-ğüneş",
            "trailing.dot.name.txt",
            "digits-٠١٢٣-١٢٣.txt",
            "fullwidth-ＡＢＣ-１２３.txt",
        ];
        for (idx, name) in names.iter().enumerate() {
            let path = dir.join(name);
            let res = File::create(&path).and_then(|mut f| {
                if idx % 5 == 0 {
                    f.write_all(format!("unicode fixture {idx}\n").as_bytes())
                } else {
                    Ok(())
                }
            });
            match res {
                Ok(()) => st.files += 1,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.files += 1,
                Err(e) => {
                    self.skip(name, &e);
                    st.skipped += 1;
                }
            }
        }
        st.count = st.files;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }

    fn create_longnames(&mut self) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: "longnames".to_string(),
            dir: "longnames".to_string(),
            ..Default::default()
        };
        let dir = self.root.join("longnames");
        if let Err(e) = fs::create_dir_all(&dir) {
            self.skip("longnames", &e);
            st.skipped += 1;
            return st;
        }
        // All names stay <= 255 UTF-8 bytes (ext4 / NTFS component limit) with a safe margin.
        let mut names: Vec<String> = Vec::new();
        names.push(format!("{}.txt", "a".repeat(240)));
        names.push(format!("{}-{}.md", "x".repeat(100), "y".repeat(140)));
        names.push(format!("{}.txt", "日".repeat(70))); // 210 + 4 bytes
        names.push(format!("{}-{}.txt", "ğ".repeat(60), "ş".repeat(60))); // 240 + 4
        names.push(format!("{}.tar.gz", "longname".repeat(26))); // 208 + 7
        names.push(format!("{}.verylongextension", "e".repeat(90)));
        names.push(format!("{}.bin", "z".repeat(251))); // exactly 255 bytes
        names.push(format!(
            "mixed-{}-{}.json",
            "q".repeat(120),
            "😀".repeat(20)
        )); // 140 + 80 + 11
        names.push(format!("{}.txt", "a".repeat(120)));
        names.push(format!("{}.txt", "a".repeat(180)));
        names.push(format!("{}.txt", "a".repeat(220)));
        names.push("K".repeat(120) + ".TXT");
        for name in &names {
            match File::create(dir.join(name)) {
                Ok(_) => st.files += 1,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => st.files += 1,
                Err(e) => {
                    self.skip(name, &e);
                    st.skipped += 1;
                }
            }
        }
        // Long directory name with a file inside.
        let long_dir = "D".repeat(200);
        match fs::create_dir_all(dir.join(&long_dir)) {
            Ok(()) => {
                st.dirs += 1;
                let inner = format!("{}.txt", "i".repeat(60));
                match File::create(dir.join(&long_dir).join(&inner)) {
                    Ok(_) => st.files += 1,
                    Err(e) => {
                        self.skip(&inner, &e);
                        st.skipped += 1;
                    }
                }
            }
            Err(e) => {
                self.skip(&long_dir, &e);
                st.skipped += 1;
            }
        }
        st.count = st.files + st.dirs;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }

    fn create_mixed(&mut self) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: "mixed".to_string(),
            dir: "mixed".to_string(),
            ..Default::default()
        };
        let dir = self.root.join("mixed");
        let subdirs = [
            "docs",
            "media",
            "archive",
            "hidden",
            "empty-dir",
            "nested/a/b/c",
        ];
        for d in subdirs {
            match fs::create_dir_all(dir.join(d)) {
                Ok(()) => st.dirs += d.matches('/').count() + 1,
                Err(e) => {
                    self.skip(d, &e);
                    st.skipped += 1;
                }
            }
        }
        let files: &[(&str, usize)] = &[
            ("README.md", 1024),
            ("LICENSE", 1090),
            ("notes.txt", 0),
            ("Cargo.toml", 512),
            ("main.rs", 2048),
            ("lib.c", 4096),
            ("index.html", 65_536),
            ("styles.css", 4096),
            ("app.js", 65_536),
            ("data.json", 65_536),
            ("config.xml", 1024),
            ("image.png", 65_536),
            ("photo.jpg", 262_144),
            ("anim.gif", 4096),
            ("icon.svg", 512),
            ("video.mp4", 1_048_576),
            ("song.mp3", 262_144),
            ("audio.flac", 1_048_576),
            ("doc.pdf", 65_536),
            ("bundle.zip", 262_144),
            ("archive.tar.gz", 65_536),
            ("archive.7z", 65_536),
            ("disc.iso", 1_048_576),
            ("app.apk", 262_144),
            ("libfoo.so", 65_536),
            ("UPPER.TXT", 1024),
            ("Photo.JPG", 262_144),
            ("mix.TxT", 7),
            (".env", 64),
            (".hidden.txt", 32),
            (".nomedia", 0),
            ("two.tar.gz", 1024),
            ("noext_readme", 100),
            ("with space.txt", 40),
            ("unicode-ğüneş-日本語.txt", 256),
        ];
        let sub_files: &[(&str, &str, usize)] = &[
            ("docs", "guide.md", 2048),
            ("docs", "changelog.txt", 1024),
            ("media", "clip.mp4", 131_072),
            ("media", "cover.png", 16_384),
            ("archive", "old.zip", 32_768),
            ("archive", "backup.tar.gz", 16_384),
            ("hidden", ".secret", 16),
            ("nested/a/b/c", "deep-leaf.txt", 8),
        ];
        let mut idx = 0usize;
        for (name, size) in files {
            idx += 1;
            match self.write_patterned(&dir.join(name), *size, idx) {
                Ok(()) => st.files += 1,
                Err(_) => match File::create(dir.join(name)) {
                    Ok(_) => st.files += 1,
                    Err(e) => {
                        self.skip(name, &e);
                        st.skipped += 1;
                    }
                },
            }
        }
        for (sub, name, size) in sub_files {
            idx += 1;
            let path = dir.join(sub).join(name);
            match self.write_patterned(&path, *size, idx) {
                Ok(()) => st.files += 1,
                Err(e) => {
                    self.skip(&format!("{sub}/{name}"), &e);
                    st.skipped += 1;
                }
            }
        }
        st.count = st.files + st.dirs;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }

    #[cfg(unix)]
    fn make_symlink(&self, target: &Path, link: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(windows)]
    fn make_symlink(&self, target: &Path, link: &Path) -> std::io::Result<()> {
        if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }

    fn create_symlinks(&mut self) -> SetStats {
        let start = Instant::now();
        let mut st = SetStats {
            name: "symlinks".to_string(),
            dir: "symlinks".to_string(),
            ..Default::default()
        };
        if self.symlink_mode == "off" {
            st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
            return st;
        }
        let dir = self.root.join("symlinks");
        if let Err(e) = fs::create_dir_all(dir.join("target-dir")) {
            self.skip("symlinks", &e);
            st.skipped += 1;
            return st;
        }
        if let Err(e) = File::create(dir.join("target-file.txt")) {
            self.skip("target-file.txt", &e);
            st.skipped += 1;
        } else {
            st.files += 1;
        }
        match File::create(dir.join("target-dir/inner.txt")) {
            Ok(_) => st.files += 1,
            Err(e) => {
                self.skip("target-dir/inner.txt", &e);
                st.skipped += 1;
            }
        }
        st.dirs += 2; // symlinks/ and target-dir/

        let abs_dir = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        let links: Vec<(PathBuf, &str)> = vec![
            (PathBuf::from("target-file.txt"), "link-to-file"),
            (PathBuf::from("target-dir"), "link-to-dir"),
            (PathBuf::from("."), "loop-self"),
            (PathBuf::from(".."), "loop-parent"),
            (PathBuf::from("loop-b"), "loop-a"),
            (PathBuf::from("loop-a"), "loop-b"),
            (PathBuf::from("target-dir/.."), "loop-via-dir"),
            (PathBuf::from("does-not-exist"), "dangling-link"),
            (abs_dir, "loop-abs-self"),
        ];
        let mut any_ok = false;
        let mut any_failed = false;
        for (target, link_name) in &links {
            match self.make_symlink(target, &dir.join(link_name)) {
                Ok(()) => {
                    st.symlinks += 1;
                    self.symlinks_created += 1;
                    any_ok = true;
                }
                Err(e) => {
                    any_failed = true;
                    self.skip(link_name, &e);
                    st.skipped += 1;
                }
            }
        }
        if any_ok && !any_failed {
            self.symlinks_supported = true;
        }
        // Directory cycle: target-dir/back -> symlinks (relative)
        match self.make_symlink(&PathBuf::from(".."), &dir.join("target-dir/back")) {
            Ok(()) => {
                st.symlinks += 1;
                self.symlinks_created += 1;
            }
            Err(e) => {
                self.skip("target-dir/back", &e);
                st.skipped += 1;
            }
        }
        st.count = st.files + st.dirs + st.symlinks;
        st.elapsed_ms = round3(start.elapsed().as_secs_f64() * 1000.0);
        st
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root: Option<String> = None;
    let mut sets_arg = "1k,10k,100k,deep,unicode,longnames,mixed,symlinks".to_string();
    let mut seed: u64 = 20_261_219;
    let mut deep_depth: usize = 24;
    let mut symlink_mode = "auto".to_string();
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let next = |i: &usize| -> String {
            args.get(i + 1)
                .unwrap_or_else(|| {
                    eprintln!("missing value for {}", args[*i]);
                    std::process::exit(2);
                })
                .clone()
        };
        match args[i].as_str() {
            "--root" => root = Some(next(&i)),
            "--sets" => sets_arg = next(&i),
            "--seed" => {
                seed = next(&i).parse().unwrap_or_else(|_| {
                    eprintln!("invalid --seed");
                    std::process::exit(2);
                })
            }
            "--deep-depth" => {
                deep_depth = next(&i).parse().unwrap_or_else(|_| {
                    eprintln!("invalid --deep-depth");
                    std::process::exit(2);
                })
            }
            "--symlinks" => symlink_mode = next(&i),
            "--out" => out = Some(next(&i)),
            "-h" | "--help" => {
                eprintln!(
                    "rfa-fixture-gen --root <dir> [--sets 1k,10k,100k,1m,deep,unicode,longnames,mixed,symlinks|all] [--seed N] [--deep-depth N] [--symlinks auto|on|off] [--out file]"
                );
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    let root = match root {
        Some(r) => PathBuf::from(r),
        None => {
            eprintln!(
                "--root <dir> is required (fixtures are generated on demand, never committed)"
            );
            std::process::exit(2);
        }
    };
    if let Err(e) = fs::create_dir_all(&root) {
        eprintln!("cannot create root {}: {e}", root.display());
        std::process::exit(1);
    }
    let requested: Vec<String> = if sets_arg.trim() == "all" {
        [
            "1k",
            "10k",
            "100k",
            "1m",
            "deep",
            "unicode",
            "longnames",
            "mixed",
            "symlinks",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    } else {
        sets_arg
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    };

    let start_all = Instant::now();
    let mut generator = Generator {
        root: root.clone(),
        deep_depth,
        symlink_mode: symlink_mode.clone(),
        symlinks_supported: false,
        symlinks_created: 0,
        total_skipped: 0,
        skipped_names: Vec::new(),
    };
    let mut stats: Vec<SetStats> = Vec::new();
    let mut rng = Rng::new(seed);
    for set in &requested {
        let st = match set.as_str() {
            "1k" => generator.create_flat(&mut rng, "1k", "list-1k", 1_000),
            "10k" => generator.create_flat(&mut rng, "10k", "list-10k", 10_000),
            "100k" => generator.create_flat(&mut rng, "100k", "list-100k", 100_000),
            "1m" => generator.create_flat(&mut rng, "1m", "list-1m", 1_000_000),
            "deep" => generator.create_deep(),
            "unicode" => generator.create_unicode(),
            "longnames" => generator.create_longnames(),
            "mixed" => generator.create_mixed(),
            "symlinks" => generator.create_symlinks(),
            other => {
                eprintln!("unknown set: {other}");
                std::process::exit(2);
            }
        };
        eprintln!(
            "fixtures {:<9} -> {:<10} files={} dirs={} symlinks={} skipped={} ({:.1} ms)",
            st.name, st.dir, st.files, st.dirs, st.symlinks, st.skipped, st.elapsed_ms
        );
        stats.push(st);
    }
    let elapsed_ms = round3(start_all.elapsed().as_secs_f64() * 1000.0);
    let files: usize = stats.iter().map(|s| s.files).sum();
    let dirs: usize = stats.iter().map(|s| s.dirs).sum();
    let symlinks: usize = stats.iter().map(|s| s.symlinks).sum();

    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema\": \"rfa-fixtures/1\",\n");
    json.push_str(&format!(
        "  \"root\": \"{}\",\n",
        json_escape(&root.display().to_string())
    ));
    json.push_str(&format!("  \"seed\": {seed},\n"));
    json.push_str(&format!("  \"deep_depth\": {deep_depth},\n"));
    json.push_str(&format!("  \"elapsed_ms\": {elapsed_ms},\n"));
    json.push_str("  \"totals\": {\n");
    json.push_str(&format!("    \"sets\": {},\n", stats.len()));
    json.push_str(&format!("    \"files\": {files},\n"));
    json.push_str(&format!("    \"dirs\": {dirs},\n"));
    json.push_str(&format!("    \"symlinks\": {symlinks},\n"));
    json.push_str(&format!("    \"skipped\": {},\n", generator.total_skipped));
    json.push_str(&format!("    \"entries\": {}\n", files + dirs + symlinks));
    json.push_str("  },\n");
    json.push_str("  \"symlinks\": {\n");
    json.push_str(&format!(
        "    \"mode\": \"{}\",\n",
        json_escape(&symlink_mode)
    ));
    json.push_str(&format!(
        "    \"supported\": {},\n",
        generator.symlinks_supported
    ));
    json.push_str(&format!(
        "    \"created\": {},\n",
        generator.symlinks_created
    ));
    json.push_str(&format!("    \"skipped\": {}\n", generator.total_skipped));
    json.push_str("  },\n");
    json.push_str("  \"sets\": [\n");
    for (idx, s) in stats.iter().enumerate() {
        let comma = if idx + 1 == stats.len() { "" } else { "," };
        json.push_str(&format!(
            "    {{\"name\": \"{}\", \"dir\": \"{}\", \"count\": {}, \"files\": {}, \"dirs\": {}, \"symlinks\": {}, \"skipped\": {}, \"elapsed_ms\": {}}}{comma}\n",
            json_escape(&s.name),
            json_escape(&s.dir),
            s.count,
            s.files,
            s.dirs,
            s.symlinks,
            s.skipped,
            s.elapsed_ms
        ));
    }
    json.push_str("  ],\n");
    json.push_str("  \"skipped_names\": [");
    for (idx, n) in generator.skipped_names.iter().enumerate() {
        if idx > 0 {
            json.push_str(", ");
        }
        json.push_str(&format!("\"{}\"", json_escape(n)));
    }
    json.push_str("]\n}\n");

    print!("{json}");
    if let Some(path) = out
        && let Err(e) = fs::write(&path, &json)
    {
        eprintln!("cannot write --out {path}: {e}");
        std::process::exit(1);
    }
}
