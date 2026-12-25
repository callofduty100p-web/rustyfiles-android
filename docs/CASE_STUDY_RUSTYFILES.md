# Case study: RustyFiles — REA evidence + source architecture

*Prepared 18 December 2026 for the RustyFiles Android project.*

## 0. What was studied, and how

| Input | Detail |
| --- | --- |
| Upstream source | `https://github.com/gelenmedya/rustyfiles`, shallow clone in a scratch dir, version `1.3.1-beta.1`, commit `2fab328136c265ca2cedc6781af96cbe281e33af` (2026-12-18) |
| Installed Windows app | `C:\Users\Sharif\AppData\Local\rustyfiles\current\rustyfiles.exe` — package version **1.2.2** (per `sq.version`), 82,237,952 bytes |
| Installed helper | `C:\Program Files\rustyfiles-helper\rustyfiles-elevated.exe` — 444,416 bytes |
| Method | Upstream source read with repository tools; installed binaries inspected with **REA** (`inspect_rust_binary`, `inspect_pe_imports`, `inspect_binary_hardening`). No execution, no dynamic tracing. |

> **Version mismatch warning:** the installed binary is 1.2.2, while the source read is
> 1.3.1-beta.1. Binary evidence below describes the shipped 1.2.2 Windows build; source findings
> describe 1.3.1-beta.1. Neither is an Android artifact. No Android build of rustylines was found
> or exists upstream.

## 1. REA evidence ledger (installed Windows artifacts)

### 1.1 Main app `rustyfiles.exe` (v1.2.2)

- **SHA-256:** `f945eabe16e2d3443cc31a87cd46a3a50ea3e982c8358561c6247baa0c07a3d4`
- **Format:** PE32+ (PE), x86-64, little endian, 64-bit, 82,237,952 bytes.
- **Rust binary inspection:** evidence `ev_3693f744336980f78a2e7445f255f8a691f481e4f06cb93753f08309df577466`
  (parent `inspect_rust_binary` record `ev_47acd07992e1a2a4aea7a8660a7d73cc8f457d1a6cd9e3d1090c01e3295493f4`).
  - `auditable_metadata: null` — no cargo-auditable metadata observed; no `.dep-v0` section found.
    **Dependency list cannot be recovered from this binary** (absence does not mean no deps).
  - `rustc_commit`: inferred from one `/rustc/<hash>/` string; does not prove the build compiler.
  - Limitations from REA: only dependency metadata and compiler path strings are inspected;
    functions, types and runtime behavior are not recovered by this tool.
- **PE imports:** parent evidence `ev_ca3740c20aea4db33a2668fc556d08e6ff5de9bae01947d6cf1c3742b87b9f8c`
  (summary view `ev_81f57d4110e7812871415d9ccfa99867a87cd990f3673eba4ea1b137322e6d6f`).
  - 52 DLLs, 774 imports, 0 delay imports, imphash (pefile md5) `4d86612d90d482ea4b4cd2f4034bb952`.
  - Windows desktop/GUI-heavy: `kernel32.dll` 238, `user32.dll` 181, `shell32.dll` 45,
    `advapi32.dll` 32, `ws2_32.dll` 21, `gdi32.dll` 16, `ntdll.dll` 12, `ole32.dll` 11,
    `shlwapi.dll` 11, `uiautomationcore.dll` 8, `dwmapi.dll` 8, `imm32.dll` 8, `gdiplus.dll` 6,
    `dxgi.dll` 2, `d3d11.dll` 2, plus `comctl32`, `dwrite`, `winmm`, `netapi32`, etc.
  - Interpretation: the shipped app is a Win32/GPUI desktop build (Direct3D 11 + DirectWrite +
    DWM), not a portable cross-platform binary; it confirms `rf-app`/`rf-win` are desktop/Windows
    code, consistent with source.
- **Static hardening:** evidence `ev_8f41de20a744c54863acb3a09f5cbf54b5a050f94cecbb2fda04a8f159e0d5e9`
  - `dynamic_base` (ASLR) enabled; `high_entropy_va` enabled; `nx_compat` enabled.
  - `force_integrity` disabled; `guard_cf` disabled (linker flag clear, though
    `cfg_instrumented` is set — not proof CFG checks run); `authenticode_present` disabled
    (unsigned); debug directory present (presence only, not validity).

### 1.2 Elevated helper `rustyfiles-elevated.exe`

- **SHA-256:** `c1cecbfa24202867bbd30cec2e951e9783478c67913d93d352e37ba67b7d7c30`
- **Format:** PE, x86-64, 444,416 bytes.
- **Rust binary inspection:** evidence `ev_99e0bbdb861ec2f8f760312f9bb8c1ec62ad223137b9fe0bc7ef0d032315c58f`
  — no cargo-auditable metadata; no `.dep-v0`.
- **PE imports:** evidence `ev_06572adfa7d0731735fd501d6711f03babe00639bd8db970627d226cd6f4773f`
  — kernel32/advapi32 etc. imports include `MoveFileExW`, `CopyFileExW`,
  `CreateNamedPipeW`, `ConnectNamedPipe`, `GetVolumeInformationW`, `OpenFileById`,
  `GetDriveTypeW` — privileged Windows file/volume helper, not Android-relevant.

### 1.3 What REA established vs did not

- **Observed:** Windows PE x86-64 binaries; desktop Direct3D/Win32 import surface; unsigned;
  ASLR/NX; no embedded cargo-auditable metadata; helper is a small Win32 privileged helper.
- **Not established:** runtime behavior, Android feasibility, Rust dependency tree of the binary,
  source-to-binary equivalence, version 1.3.1-beta.1 behavior. Those come from source/measurement.

## 2. Upstream source map (1.3.1-beta.1)

Line counts from Rust files in the clone:

| Crate | Files | Lines | Role |
| --- | ---: | ---: | --- |
| `rf-app` | 309 | ~192,000 | GPUI desktop UI, windows, settings, views, benches |
| `rf-win` | 421 | ~145,000 | Windows platform layer: listing, name index, shell, watchers |
| `rustdecoder` | 88 | ~29,600 | video/audio decode (out of scope) |
| `rf-core` | 62 | ~24,250 | platform-independent model: entry, sort, rename, history, transfer, etc. |
| `rf-glass` | 21 | ~12,300 | HyperGlass Windows backdrop (out of scope) |
| `rf-shellguard` | 42 | ~11,300 | Windows shell guard |
| `rf-convert` | 13 | ~9,800 | file conversion (out of scope) |
| `rf-archive` | 16 | ~8,900 | archives as folders (zip/7z/tar/rar/iso/udf) |
| `rf-linux` | 9 | ~8,700 | Linux platform scaffolding, collation, inotify ideas |
| `rf-startup` | 8 | ~3,100 | startup |
| `rf-jxl` | 8 | ~2,800 | JPEG XL |
| `rf-nearby` | 8 | ~2,570 | Ferry: mDNS + QUIC/TLS + resumable transfer |
| `rf-mac` | 10 | ~2,500 | macOS bridge (excluded workspace) |
| `rf-elevate` | 6 | ~2,300 | elevation helper |
| `rf-dialog` | 6 | ~2,200 | dialogs |
| `rf-player` | 17 | ~2,030 | media player |

**UI toolkit upstream:** `gpui-kit` with a patched fork of GPUI (`gelenmedya/rf-gpui`, pinned
rev) and Windows Direct3D 11/DirectWrite/DWM. **There is no Android code, no Slint, no egui, and
no mobile UI in upstream.** WP-9 Slint UI is entirely new work; G1 decides the toolkit.

Tests: ~748 `#[test]` attributes across `rf-core`, `rf-archive`, `rf-nearby` source files.

## 3. Mechanisms worth learning from

### 3.1 Entry model and sorting (`rf-core`)

- `crates/rf-core/src/entry.rs`: `Entry { name: Arc<str>, ext: Arc<str>, kind, size, modified_ms,
  created_ms, attrs, label, link, cloud }`; parent path stored once on the listing.
- Extension interning: `shared_ext()` thread-local `HashMap<Box<str>, Arc<str>>` shared per
  extension, capped at 4096 entries; most extensions lower-case already so no allocation on lookup.
  Comment: “One Arc per extension and listing thread instead of one per entry”.
- `crates/rf-core/src/sort.rs`: `SortSpec { key, dir, dirs_first, files_first }`, keys Name,
  Modified, Created, Size, Type (+ Tag/Path/Sync); natural comparison with digit runs as numbers,
  ASCII fast path; `set_char_collator` hook for locale ordering; `sort_indices` on `u32`.
- `crates/rf-linux/src/collate.rs`: user-locale character ordering via `strxfrm_l`, per-char sort
  key cache, designed for zh pinyin/kana ordering.
- **Android takeaway:** `rfa-core` adopts the sorting semantics but replaces per-entry `Arc` rows
  with a struct-of-arrays arena: one name arena (UTF-8), `u32` offsets, interned extensions, `u32`
  sort permutation. 100k entries target ≤ ~6 MB heap, no per-row allocation on read path.

### 3.2 Folder listing (`rf-win/listing.rs`)

- Windows-only `FindFirstFileExW(FindExInfoBasic, FIND_FIRST_EX_LARGE_FETCH)` +
  `FindNextFileW`; streams entries in batches so first items show immediately; cancellation polled
  between batches; returns typed errors (NotFound, AccessDenied, NotReady, NetworkPath, ServerSilent,
  Os, Cancelled); junction fallback.
- Batches are `Vec<Entry>`; UI lists with batch sizes 512–4096.
- **Android takeaway:** do not port this file. `rfa-fs::DirectFs` uses `read_dir`/rustix,
  file type from directory read (no per-entry stat), metadata filled lazily on a background thread;
  `SafFs` goes through `SafBridge` returning batches with the same progressive contract.

### 3.3 Name index (`rf-win/nameindex.rs`, `indexer.rs`)

- Design note from source:
  - One node per file/folder, **struct-of-arrays: parent id, name id, attributes: 9 bytes per
    entry**; names stored once each in UTF-8 name table (example: 4.8M entries with 490k distinct
    names → 94 MB of names becomes 13 MB once each); node 0 = root; ids follow walk so folder
    entries are adjacent.
  - Build: parallel walk (below-normal priority), no reparse-point entry; workers reserve id
    ranges; layout by id at end.
  - Search: match each distinct name once, then pick entries carrying matched names, all cores;
    ASCII case-insensitive without allocating; Unicode folding incl. Turkish I; removed/hidden
    parents suppress hits without touching children.
  - Keeping up: `refresh_dirs` re-lists changed folder, compares by name, marks removed, appends
    new; `compact`; saved/loaded `.rfidx`; on Windows catches up using NTFS USN change journal;
    `notify` watcher collects changed dirs once a second; rescan for network/cloud roots;
    saves after build and at most every 10 minutes.
- **Android takeaway (`rfa-index`):** reuse the data-layout/search ideas (dedup names, SoA, mmap
  saved index, incremental refresh, byte-bounded/streamed results). Replace USN with dir-mtime
  invalidation + inotify/SAF change events where available; exclude caches, app data,
  `node_modules`, `.git`; fall back to direct walk in excluded folders.

### 3.4 Archives (`rf-archive`)

- Formats: ZIP (read/create/edit; ZipCrypto + AES read, AES-256 write), 7z (read/create/edit,
  AES-256 + header encryption), tar / tar.gz / tar.zst / tar.xz / tar.bz2 (list/extract),
  single-file gz/xz/zst/bz2, RAR 1.5–5 via `rarchive` crate (read, incl. split sets),
  ISO 9660 + Rock Ridge + Joliet and UDF 1.02–2.01 via `hadris-*`. Split volumes chains;
  password errors typed; zip-slip validation before write; never overwrite existing files
  (auto-rename `name (2).ext`); links skipped; mtimes restored; cancellation callback; extraction
  write cap (`Options::max_bytes` / thread-local `MAX_BYTES` + RAII reset); 7z dictionary option.
- **Portability state in 1.3.1-beta.1 (important correction to the draft):**
  - `names.rs` has a `#[cfg(not(windows))]` implementation using language→OEM codepage + `oem_cp`
    crate; Windows uses `GetLocaleInfoEx`/`MultiByteToWideChar`. Not Windows-only anymore.
  - `timeconv.rs` has `portable` module using `chrono::Local`; Windows uses Win32 time APIs.
  - `volume.rs` `file_id` has Unix `(dev, ino)` and Windows volume/index branches.
  - `lib.rs` `rename_new` has a non-Windows `fs::rename` branch (with exists check) and Windows
    `MoveFileExW` branch.
  - `own.rs` `free_bytes` returns `None` off Windows (no free-space precheck).
  - Windows-only remain: `winrar.rs` (registry lookup + external `WinRAR`/`Rar.exe` for RAR
    creation; should be dropped/not ported) and Windows API pieces under `cfg(windows)`.
  - Cargo has `[target.'cfg(windows)'.dependencies] windows ...` and non-Windows `oem_cp = "2"`.
  - Dependency risk for Android: `rarchive = "0.1"` (external MIT crate by same author),
    `sevenz-rust2`, `hadris-io/fs/iso/storage/udf`, `lzma-rust2`, `zip`, `zstd`, `bzip2`, etc.
    Android/arm64 buildability must be tested in WP-0/WP-5 (**verify**); `rarchive` may pull
    platform code.
- **Android takeaway (`rfa-archive`):** fork/adapt the portable parts with MIT notices; drop
  WinRAR registry creation; replace Windows path sanitization with Android-safe naming; enforce a
  configurable dictionary/memory cap (`ArchiveLimits`) and return a clear error on devices with
  small heap; streaming browse, open entry stream, extract with progress; creation ZIP/7z/tar.zst.

### 3.5 Nearby / Ferry (`rf-nearby` + `docs/nearby-protocol.md`)

- Protocol v1, platform-free Rust; `tokio` multi-thread runtime with 2 worker threads (`rf-nearby`),
  `quinn` 0.11 QUIC, `rustls` 0.23 with ring, `rcgen`, `mdns-sd`, `blake3`, `ring`, `unicode-normalization`.
- Discovery: DNS-SD over mDNS, service `_rustyfiles._udp.local.`, instance = device id, TXT
  `id/name/os/proto=1/vis=trusted|everyone/link`.
- Identity: self-signed X.509 cert + key pair persisted; fingerprint = SHA-256(DER); device id =
  first 20 hex chars; always recomputed from TLS cert, never trusted from TXT.
- Transport: QUIC + TLS 1.3, ALPN `rustyfiles-nearby/1`, mutual TLS; control stream frames =
  4-byte big-endian length + UTF-8 JSON (≤ 64 MiB); `Hello` with purpose `send|pair|speed`;
  per-file unidirectional streams with resume offsets; four files in flight; BLAKE3 hash per file;
  staging `.ferrying`; rename on success; name collision numbering; path validation rejects
  absolute/empty/`..`/control chars; links made last and only inside top-level item; pairing code =
  6 digits from RFC 5705 exporter label `rustyfiles nearby pairing` mod 1,000,000, both confirm;
  visibility off/trusted/everyone rules; speed test with 750 ms warmup + 2 s count.
- **Android takeaway (`rfa-nearby`):** port protocol semantics and tests; use current-thread or
  2-worker tokio and compare memory to upstream multi-thread; needs `Platform::multicast_lock`
  and foreground notification via WP-8; off by default, discovery only while screen on + Ferry
  page open; received files to scoped location; test against upstream desktop or protocol vectors.

### 3.6 Operations / transfer pacing (`rf-core/transfer.rs`, `rf-linux/ops.rs`)

- `transfer.rs`: transfer speed meter with burst smoothing/pace estimates; design reference for
  progress UI (events throttled ~10/s).
- `rf-linux/ops.rs`, `rf-core/freedesktop_trash.rs`, `rf-core/recycle_bin.rs`: trash/operations
  references, but target-specific; `rfa-ops` implements its own journaled copy/move/trash/undo.

## 4. Draft claims checked against 1.3.1-beta.1 source

| Draft claim | Finding in current upstream source |
| --- | --- |
| `cfg(windows)` in `rf-core/history.rs`, `textload.rs` | `history.rs` Windows cfg hits are almost entirely tests (`#[cfg(windows)]` test / ignored tests); `textload.rs` has a real `seek_read` cfg(windows) with a unix alternative. `rf-core` Cargo has no Windows dependency; 11 files contain windows cfg mostly for tests/path quirks. Porting `rf-core` is not blocked by these. |
| Windows API use in `rf-archive` `volume.rs`, `timeconv.rs`, `names.rs`, `winrar.rs`, `lib.rs` | True that Windows branches exist, but `names.rs`, `timeconv.rs`, `volume.rs`, `lib.rs::rename_new`, `own.rs::free_bytes` already have non-Windows branches in 1.3.1-beta.1. Real Windows-only code: `winrar.rs` registry/external RAR creation. Main port risk is crate dependencies (`rarchive`, `hadris-*`, etc.) on Android, to be tested. |
| Check upstream `rf-linux collate.rs` and `rf-core` before writing sort | Confirmed; both exist and are useful references. |
| Memory/perf claims in budgets | Upstream README states 101 ms running / 237 ms cold 100k files, 52 MB running / 63 MB cold start, 2.1 ms median / 4.6 ms p95 at 200 Hz — desktop measurements by author, not Android. |
| Upstream approach for name index stores each distinct name once | Confirmed in `nameindex.rs`; also SoA 9 bytes/entry, `.rfidx` persistence, USN catch-up. |
| Ferry protocol details | Confirmed in `docs/nearby-protocol.md`: QUIC TLS 1.3, mDNS `_rustyfiles._udp.local`, six-digit pairing from TLS exporter, BLAKE3, resume offsets, `.ferrying` staging. |

## 5. Implications for the Android project

1. **Do not port `rf-app` or `rf-win`.** Both are desktop/Windows; the app binary's imports
   confirm D3D11/DWM/User32/Shell32. Android UI (`rfa-ui`) and platform backends (`rfa-fs`,
   `rfa-android`) are new.
2. **Borrow data structures and semantics, not row layout.** Upstream `Entry` allocates per row
   (`Arc<str>` name/ext); our memory budget requires SoA arena + interned extensions.
3. **Portable crates to fork/adapt with notices:** `rf-core` selected pure modules (sort, rename,
   transfer pacing, text loading/encoding detection), `rf-archive` (with dependency verification),
   `rf-nearby` (platform-free), `rf-linux` collate/inotify ideas. Record every copied file and
   commit in `UPSTREAM.md`.
4. **Android-specific gaps upstream never solved:** SAF/scoped storage and permissions, file
   descriptor hand-off over JNI, foreground service for long jobs, low-memory callbacks, adaptive
   list/grid/dual-pane touch UI, Slint renderer on Android (verify via WP-1 spices S1/S2),
   battery/background limits, Play all-files permission policy.
5. **Performance methodology:** upstream has in-app bench and speed tests; our WP-12 harness should
   measure startup (`am start -W`), PSS (`dumpsys meminfo`), frame stats (`dumpsys gfxinfo`),
   fixture generation (1k/10k/100k/1M, deep trees, long/Unicode names, symlink loops), CI
   regression gate (+10% vs baseline), binary size, licence check.
6. **Test early on device/emulator for G1:** Slint Android backend (NativeActivity vs
   GameActivity), keyboard text entry, renderer choices, JNI round-trip, SAF 1,000-child listing
   cost, shared-storage read timing, `copy_file_range`/inotify behavior (all **verify** in WP-1).

## 6. Evidence limits

- REA static inspection does not execute binaries and cannot show runtime behavior or prove
  source-binary equivalence.
- Binary inspected is v1.2.2, source is v1.3.1-beta.1; conclusions about 1.3.1-beta.1 behavior come
  from source, not REA.
- No Android device was used for this study; all Android targets are proposals until measured in
  WP-1/WP-12.
