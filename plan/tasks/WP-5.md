# WP-5 — `rfa-archive`: archives as folders

- **Agent role:** rust-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for generating small fixture
  archives and repetitive archive-format test tables; port/security/memory code stays on primary.
- **Depends on:** WP-0 feasibility notes
- **Owns:** `crates/rfa-archive/`, `docs/wp/WP-5.md`; upstream records in `UPSTREAM.md` via CR to
  WP-0 (or report entries to orchestrator)
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` §3.4
- **Skills/MCP:** none

## Do

- Port/adapt upstream `rf-archive` (MIT notices preserved; record file, upstream commit
  `2fab328136c265ca2cedc6781af96cbe281e33af`, and changes in `UPSTREAM.md`).
- Case study correction: in 1.3.1-beta.1, `names.rs`, `timeconv.rs`, `volume.rs`,
  `lib.rs::rename_new` and `own.rs::free_bytes` already have non-Windows branches. Verify and
  reuse them. Drop `winrar.rs` registry/external WinRAR RAR creation. Replace remaining Windows
  assumptions with Android-safe behaviour:
  - non-UTF-8 ZIP names: `encoding_rs` + `chardetng` + OEM codepage fallback (or existing
    `oem_cp` on non-Windows);
  - time conversion via `chrono` / portable branch;
  - same-file detection via Unix device+inode;
  - rename via `fs::rename` with no-overwrite check;
  - path sanitisation suitable for Android shared storage; zip-slip prevention.
- Verify dependency build on `aarch64-linux-android` early: `rarchive = "0.1"`, `sevenz-rust2`,
  `hadris-*`, `lzma-rust2`, `zip`, `zstd`, `bzip2` etc. If a crate is Android-hostile, document
  exact failure and propose a fallback via CR (e.g., feature-gate or alternate crate).
- Streaming browse without extracting; open an entry as a stream; extract with progress; create
  ZIP, 7z and tar.zst (tar alone optional per upstream).
- Memory cap: RAR/7z dictionaries can be large. Enforce a configurable `ArchiveLimits` (memory/
  dictionary/write bytes) and return a clear error instead of OOM on small devices.
- Fixtures: zip, 7z, rar, tar.gz, tar.zst, iso including password-protected ones; malformed
  archives robustness (no panics).

## Accept

- Fixtures exist and tests pass; malformed archives return errors, never panic.
- Peak-memory test under the configured cap; exceeding cap returns clear error.
- Security tests: zip-slip and traversal write nothing outside destination; no overwrite unless
  policy says so.
- Benchmark listing/extract timings reported with device/host label.
- `docs/wp/WP-5.md` with gaps/decisions; commit on branch `wp/5-archive`, report per §13.4.
