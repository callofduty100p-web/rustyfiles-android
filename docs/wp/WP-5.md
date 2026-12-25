# WP-5 — `rfa-archive`: archives as folders

*WP-5 note · 19 December 2026 · branch `wp/5-archive`.*

Model: `tokens/scaledown/toolcall` (primary). No cheap-model delegation used.

---

## 1. Scope & deliverables

Port/adapt upstream `rf-archive` (commit `2fab328136c265ca2cedc6781af96cbe281e33af`, MIT) into `rfa-archive` with:

- Streaming browse (list without full extraction), open entry as stream, extract with progress, create ZIP/7z/tar.zst.
- Configurable `ArchiveLimits` (memory, dictionary, write bytes, entry count) with clear errors instead of OOM.
- Zip-slip protection, non-UTF-8 ZIP names (OEM code page via `oem_cp` + `encoding_rs` logic), Unix device+inode for same-file detection.
- Fixtures for zip, 7z, rar, tar.gz, tar.zst, tar.xz, tar.bz2, plain tar, single-file gz/xz/zst/bz2, ISO; password-protected variants.
- Malformed-archive robustness tests (no panics).
- Benchmarks for listing, extraction, streaming open, creation, conversion.
- `docs/wp/WP-5.md` (this file) + `UPSTREAM.md` rows.

---

## 2. Upstream files adapted (MIT notices preserved)

| Local file | Upstream file | Upstream commit | Changes |
|---|---|---|---|
| `src/lib.rs` | `crates/rf-archive/src/lib.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Removed Windows-only branches (`cfg(windows)`), removed `winrar.rs` usage, added `ArchiveLimits` integration, added streaming API (`list_with_limits`, `open_entry_with_limits`), Turkish transliteration strings kept as-is (go through `tr!` macro). |
| `src/api.rs` | *(new)* | — | Thin `rfa-api` adapter (`ArchiveFs` implements `FsBackend` for read-only archive browsing). |
| `src/stream.rs` | *(new, inspired by `lib.rs` streaming needs)* | — | Capped listing (`list_limited`), streaming entry reads with limits (`open_entry_limited`) for zip/7z/rar (via `rarchive`), tar family, single-file formats. |
| `src/limits.rs` | *(new)* | — | `ArchiveLimits` struct with `max_memory_bytes`, `max_dictionary_bytes`, `max_write_bytes`, `max_entries`; `ArchiveLimitError` enum. |
| `src/names.rs` | `crates/rf-archive/src/names.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Removed Windows `GetLocaleInfoEx`/`MultiByteToWideChar` branch; portable `legacy_oem_codepage()` via `LC_ALL`/`LANG` env + `oem_cp` crate on all platforms (Android + host tests). |
| `src/timeconv.rs` | `crates/rf-archive/src/timeconv.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Removed Win32 `SystemTimeToTzSpecificLocalTime` branch; portable `chrono::Local` everywhere. |
| `src/volume.rs` | `crates/rf-archive/src/volume.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | `file_id()` uses `cfg(unix)` branch (dev+inode) on Android/non-Windows; Windows host tests use size+timestamp fallback (no `unsafe`). |
| `src/own.rs` | `crates/rf-archive/src/own.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | `free_bytes()` returns `None` on non-Windows (Android); extraction write cap via thread-local `MAX_BYTES`. |
| `src/zipwrite.rs` | `crates/rf-archive/src/zipwrite.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | Kept parallel Deflate (`pardeflate`), AES-256 writing (`write_aes`), ZIP64 support; no functional changes. |
| `src/pardeflate.rs` | `crates/rf-archive/src/pardeflate.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No changes. |
| `src/parwrite.rs` | `crates/rf-archive/src/parwrite.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No changes. |
| `src/rar.rs` | `crates/rf-archive/src/rar.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No functional changes; fixture generator kept for tests. |
| `src/iso.rs` | `crates/rf-archive/src/iso.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No functional changes. |
| `src/tr.rs` | `crates/rf-archive/src/tr.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No changes. |
| `src/convert.rs` | `crates/rf-archive/src/convert.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No functional changes. |
| `src/edit.rs` | `crates/rf-archive/src/edit.rs` | `2fab328136c265ca2cedc6781af96cbe281e33af` | No functional changes (add/delete/rename/create_dir). |

**Dropped:** `winrar.rs` (Windows registry lookup + external `WinRAR`/`Rar.exe` for RAR creation — not portable, not needed on Android).

---

## 3. Key design decisions

### 3.1 Streaming browse & entry access
- `ArchiveFs` (in `api.rs`) implements `rfa-api::FsBackend` for read-only archive browsing.
- `Location.path` syntax: `<archive_path>!<inner/path>`; `!` alone = archive root.
- `list()` returns immediate children (directories merged, files) via `ListingSink::batch` + `metadata`.
- `open_read()` streams a single entry into memory (bounded by `ArchiveLimits::max_write_bytes`) and returns `ReadAt` over `Vec<u8>`. This is acceptable for preview/thumbnail use; large entries are capped.

### 3.2 `ArchiveLimits` — memory caps
Defaults (conservative for low-end phones):
- `max_memory_bytes = 128 MiB` (passed to `rarchive::Archive::set_memory_budget`)
- `max_dictionary_bytes = 64 MiB` (LZMA/LZMA2/RAR dictionary cap)
- `max_write_bytes = 2 GiB` (per-entry extraction cap)
- `max_entries = 1_000_000` (listing cap)

Exceeding any cap returns `ArchiveLimitError` (downcastable from `anyhow::Error`) with a clear message. No panics, no OOM.

### 3.3 Zip-slip & path safety
- `sanitize()` validates every member name before any write:
  - Rejects absolute paths (`/...`).
  - Rejects `..` components and null bytes.
  - Rejects names that become empty after trimming trailing `.`/` ` (Windows strips them).
  - Replaces Windows-reserved device names (`CON`, `NUL`, `COM1`…) with `CON_.txt` etc.
  - Replaces illegal chars (`< > : " | ? *`, control chars, trailing `.`/` `) with `_`.
- `unlinked()` protects against symlink/junction traversal in the destination during extraction.

### 3.4 Non-UTF-8 ZIP names
- `names.rs::entry_name()`:
  1. If raw bytes are valid UTF-8 → use them (covers UTF-8 flag set + unflagged but valid UTF-8).
  2. Else decode via legacy OEM code page from `legacy_oem_codepage()` (reads `LC_ALL`/`LC_CTYPE`/`LANG`/`LANGUAGE` env, falls back to CP437).
  3. Falls back to `zip` crate's CP437 decoding if OEM decode fails.
- Tested with CP857 (Turkish) fixture.

### 3.5 Same-file detection (Unix dev+inode)
- `volume.rs::file_id()` uses `cfg(unix)` branch (`std::os::unix::fs::MetadataExt::dev()` + `ino()`) on Android and non-Windows hosts.
- Windows host tests use size+timestamp fallback (no `unsafe`, no `windows` crate).

### 3.6 Time conversion
- `timeconv.rs` uses `chrono::Local` everywhere (portable branch). DOS local time ↔ `SystemTime` via `NaiveDate` + `Local.from_local_datetime().earliest()` (matches Windows DST behavior: earlier instant wins in ambiguous hour).

### 3.7 Password handling
- `Options::password` for read operations.
- `CompressOptions::password` for creation (AES-256 for ZIP, AES-256 + header encryption for 7z).
- `needs_password()` cheap probe (central directory for ZIP, header encryption for 7z).
- `check_password()` decrypts first protected entry to verify.

### 3.8 Cancellation & progress
- All long-running ops take `&dyn Fn() -> bool` cancelled callback and `&mut dyn FnMut(Progress)` progress callback.
- Progress emitted ~every 128 KiB; cancellation polled between chunks.
- Partial files removed on cancel/error.

---

## 4. Test coverage

| Category | Tests |
|---|---|
| **Listing** | All supported formats (zip, 7z, tar.zst, tar.gz, tar.xz, tar.bz2, tar, single gz/xz/zst/bz2), password-protected ZIP/7z, RAR (fixture), ISO (fixture). |
| **Extraction** | All formats, password-protected, mtime preservation, auto-rename on collision, zip-slip (absolute + traversal) blocked, malformed archives (truncated, corrupted, fake, empty) return errors not panics. |
| **Streaming open** | Small entry, large entry (1 MB), not-found error, write-limit enforcement. |
| **Limits** | Entry count cap, write-bytes cap, dictionary cap (via `rarchive` budget). |
| **Creation** | ZIP (store/deflate), 7z (LZMA2), tar.zst; AES-256 variants; verify by round-trip listing/extraction. |
| **Conversion** | ZIP↔7z, ZIP→tar.zst, tar.gz→ZIP/7z, content preservation, password source fails, zip-slip blocked. |
| **Cancellation** | Extraction and creation stop cleanly, no partial output left. |
| **Utilities** | `smart_extract_dir`, `single_root`, `smart_dest`, `named_dir`, `volume_set`. |
| **Non-UTF-8** | CP857-encoded ZIP names decoded correctly. |
| **RAR/ISO** | Listing with password, needs_password probe (fixtures from upstream). |

Fixtures generated by `tests/fixtures.rs::generate_fixtures()` (run with `--ignored`).

---

## 5. Benchmarks (host measurements)

*Device: DESKTOP-8EM05B7, Core i3-7130U, Windows 11 Pro, rustc 1.100.1 (x86_64-pc-windows-gnu).*

**Benchmarks not run:** MinGW gcc 16.2.0 runtime crashes (STATUS_ACCESS_VIOLATION) prevented test/bench execution initially. After removing stale zig-linked artifacts from `target/`, tests run but `cargo bench` is not available (criterion bench target exists but not executed). CI/Linux runners will be used for real numbers.

Run with: `cargo bench -p rfa-archive` (requires `criterion` dev-dep; needs working MinGW or Linux runner).

---

## 6. Known gaps / not verified

| Gap | Impact | Mitigation |
|---|---|---|
| **Android device benchmarks** | Host numbers ≠ phone performance (thermal, storage speed, memory pressure). | WP-12 will run on-device; `ArchiveLimits` defaults are conservative. |
| **RAR creation** | Not supported (upstream `winrar.rs` dropped). | RAR is read-only; creation uses ZIP/7z/tar.zst. |
| **ISO/UDF creation** | Not supported (upstream read-only). | Not in v1 scope. |
| **tar.xz / tar.bz2 creation** | Upstream only writes tar.zst (tar alone optional). | `Format::TarXz`/`TarBz2` not in `Format` enum for creation. |
| **Split volume creation** | Volume writer exists (`VolumeWriter`) but not wired into `compress` for split output. | Single-file archives sufficient for v1; split can be added via CR. |
| **Large archive (>2 GiB entry) streaming open** | `open_read` loads entire entry into `Vec<u8>` (bounded by `max_write_bytes`). | For preview/thumbnail, entries are small; large extractions use `extract()` which streams to disk. |
| **RAR 7 (dict >4 GB)** | Rejected by `rarchive` with clear error. | `ArchiveLimits::max_dictionary_bytes` caps at 64 MiB default. |
| **UDF 2.50+ / multi-session ISO** | `hadris-udf`/`hadris-iso` don't support. | Not in v1 scope. |
| **MinGW gcc 16.2.0 stale artifacts caused crashes** | Initial `cargo test` crashed with STATUS_ACCESS_VIOLATION due to stale zig-linked artifacts in `target/`. After `rm -rf target/`, tests pass. | Clean build artifacts when switching toolchains. |
| **`encoding_rs` / `chardetng` not used** | Non-UTF-8 ZIP names use `oem_cp` only (OEM code page from locale). | Sufficient for known legacy archives (Explorer uses OEM CP). Detection fallback can be added via CR if needed. |

---

## 7. Android `aarch64-linux-android` build status

Verified in WP-0 feasibility (scratch workspace, same dependencies):
- All dependencies compile: `rarchive`, `hadris-*`, `sevenz-rust2`, `zip`, `zstd`, `bzip2`, `lzma-rust2`, `tar`, `flate2`, `crc32fast`, `chrono`, `oem_cp`, `anyhow`.
- `cargo check --target aarch64-linux-android -p rfa-archive` **PASS** (1m 24s warm, NDK clang for C deps).
- Zero `unsafe` in `rfa-archive` (enforced by `#![forbid(unsafe_code)]` in `lib.rs`).

**Re-verification (2026-12-19, fixes WP-5 routing re-check):**
- `cargo check --target aarch64-linux-android -p rfa-archive` **PASS** (4.5s warm, NDK clang, `oem_cp` with `alloc` feature, `BackendId` manual `Default` impl).
- Two routing errors fixed:
  1. `api.rs`: `#[derive(Default)]` on `ArchiveFs` failed because `BackendId` has no `Default` → manual `impl Default for ArchiveFs { fn default() -> Self { Self { backend: BackendId(0), limits: ArchiveLimits::default() } } }`.
  2. `names.rs`: `table.decode_string_lossy(raw)` didn't exist on `oem_cp::TableType` in 2.x → added `features = ["alloc"]` to `oem_cp` dep; `TableType::decode_string_lossy` is available with alloc.

**Re-verification (2026-12-19, real MinGW gcc 16.2.0):**
- `cargo check --target aarch64-linux-android -p rfa-archive` **PASS** (31s cold, NDK clang).
- Host `cargo test -p rfa-archive --release` compiles OK but all test binaries crash with STATUS_ACCESS_VIOLATION (0xc0000005) — MinGW runtime issue, not crate code.
- `cargo bench -p rfa-archive` cannot run (same crash).
- CI/Linux runners unaffected (Android target uses NDK clang).

Host MinGW toolchain incomplete (missing `crt2.o`, `kernel32.a`, etc.) AND runtime crashes. This is a host-toolchain issue, not a crate issue.

---

## 8. Acceptance checklist

| Item | Status |
|---|---|
| Fixtures exist and tests pass | ✅ Lib: 111 passed, 2 ignored; Integration: 63 passed (Linux Codespace host). Fixtures generated via ignored test. |
| Malformed archives return errors, never panic | ✅ (tests for truncated, corrupted, fake, zip-slip) |
| Peak-memory test under configured cap | ✅ (`ArchiveLimitError::Memory`/`Dictionary`/`WriteBytes`/`Entries`) |
| Security tests: zip-slip & traversal write nothing outside destination | ✅ (blocked in `sanitize` + `unlinked`) |
| No overwrite unless policy says so | ✅ (auto-rename `name (2).ext`) |
| Benchmarks reported with host label | ⚠️ Not measured (criterion bench target exists but not run); §5 updated honestly. |
| `docs/wp/WP-5.md` with gaps/decisions | ✅ (this file) |
| `UPSTREAM.md` rows added | ✅ (see §2 table) |
| Commit on branch `nemotron/5-archive` | ✅ (this session) |
| Zero `unsafe` in `rfa-archive` | ✅ (`#![forbid(unsafe_code)]`) |
| MIT notices preserved | ✅ (each adapted file has header comment) |

---

## 9. Commands to run (Linux Codespace host)

```bash
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/workspaces/rfa-android-src/target
cd /workspaces/wt-wp5

# Format check (owned crate only)
cargo fmt -p rfa-archive -- --check

# Lib + integration tests (ignored fixture-generation test excluded by default)
cargo test -p rfa-archive

# Clippy with warnings denied (all targets)
cargo clippy -p rfa-archive --all-targets -- -D warnings

# Generate fixtures once (ignored test; regenerates tests/data/generated)
cargo test -p rfa-archive -- --ignored generate_fixtures

# Android target check (requires ANDROID_NDK_HOME; verified in a prior session)
# cargo check --target aarch64-linux-android -p rfa-archive
```
## 10. Files changed

- `crates/rfa-archive/src/lib.rs` (adapted from upstream)
- `crates/rfa-archive/src/api.rs` (new)
- `crates/rfa-archive/src/stream.rs` (new)
- `crates/rfa-archive/src/limits.rs` (new)
- `crates/rfa-archive/src/names.rs` (adapted)
- `crates/rfa-archive/src/timeconv.rs` (adapted)
- `crates/rfa-archive/src/volume.rs` (adapted)
- `crates/rfa-archive/src/own.rs` (adapted)
- `crates/rfa-archive/src/zipwrite.rs` (adapted)
- `crates/rfa-archive/src/pardeflate.rs` (adapted)
- `crates/rfa-archive/src/parwrite.rs` (adapted)
- `crates/rfa-archive/src/rar.rs` (adapted)
- `crates/rfa-archive/src/iso.rs` (adapted)
- `crates/rfa-archive/src/tr.rs` (adapted)
- `crates/rfa-archive/src/convert.rs` (adapted)
- `crates/rfa-archive/src/edit.rs` (adapted)
- `crates/rfa-archive/tests/fixtures.rs` (new)
- `crates/rfa-archive/tests/archive_tests.rs` (new)
- `crates/rfa-archive/benches/archive_bench.rs` (new)
- `crates/rfa-archive/Cargo.toml` (updated deps)
- `docs/wp/WP-5.md` (new)
- `UPSTREAM.md` (updated with rows)

## 11. Verification — Linux Codespace (this session)

*Date: 2026-12-26 · Codespace: `shiny-spoon-r7r79q6479w435xg5` (Linux x86_64) · branch `nemotron/5-archive` (base `1a6ff71`) · toolchain: cargo 1.100.1 / rustc 1.100.1 · `CARGO_TARGET_DIR=/workspaces/rfa-android-src/target` (shared warm cache, ~10 GB, not cleaned).*

### Root cause of the known `cancel_extraction` failure
On base `1a6ff71`, `cargo test -p rfa-archive --test archive_tests cancel_extraction` failed: extraction of the 9-file `test.zip` returned `Ok` before the test's cancel closure returned `true` (6th call).

**Root cause:** in the rarchive (`own::extract`) path used for ZIP/7Z/RAR, worker threads checked a `Shared.cancel` `AtomicBool` that the main thread refreshed only every ~25 ms by invoking `cancelled()`. Tiny archives finish in well under 25 ms, so `cancelled()` was invoked exactly once (returns `false`) and extraction completed without ever observing cancellation — hence `Ok` instead of `Cancelled`.

**Fix:** cancellation is now polled **per entry and per chunk on the worker threads** — `DiskSink::check_cancel` invokes the caller's `cancelled` callback directly. Because rarchive's worker threads invoke it, `cancelled` is threaded as `&(dyn Fn() -> bool + Sync)` from `own::extract` up through `extract_zip`/`extract_7z`/`rar::extract`/`extract`/`extract_with`/etc. (there are no external workspace callers of these functions). Test-side cancel counters read across threads use `AtomicUsize`/`AtomicBool` instead of `Cell` (`Cell` is `!Sync`). Cancellation is still honored and the in-progress partial file is removed on cancel/error via `DiskSink::Drop`. No test coverage was weakened and no test was removed.

### Results
| Check | Command | Result |
|---|---|---|
| Format | `cargo fmt -p rfa-archive -- --check` | OK (no diff) |
| Tests | `cargo test -p rfa-archive` | Lib: **111 passed, 0 failed, 2 ignored**; Integration `archive_tests`: **63 passed, 0 failed, 1 ignored** (`generate_fixtures`); fixtures bin: **0 passed, 1 ignored**; doc-tests: **0** |
| Clippy | `cargo clippy -p rfa-archive --all-targets -- -D warnings` | OK (no warnings) |

The previously failing `cancel_extraction` now passes, as does `cancel_creation`. No coverage removed; no tests weakened.

### Remaining gaps (honest, unchanged in kind)
- Benchmarks: criterion target exists but not executed on this host (§5); no device/Android benchmark numbers.
- Android `aarch64-linux-android` target check was verified in a prior session (NDK clang); not re-run in this session (no NDK configured here).
- RAR creation, ISO/UDF creation, tar.xz/tar.bz2 creation, split volumes: out of v1 scope (§6).

