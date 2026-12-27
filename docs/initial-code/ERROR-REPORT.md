# Initial code pass — error report / handoff (in progress)

**Branch to verify:** `feat/prompt-initial` (integration of all initial-code workstreams)
**Last written commit at handoff:** `8ab57fd`
**Open draft PR:** https://github.com/callofduty100p-web/rustyfiles-android/pull/4
**Status doc:** `docs/initial-code/README.md`

> This file is the running cloud-verification report. The code-first writing pass is done;
> the next agent should continue cloud verification (GitHub Actions, **not** local builds on
> the phone), add every remaining failure below with file/line/root cause/fix, and keep this
> file updated and pushed.

## How to run verification through the cloud (no local cargo/gradle)

Workflows only run on PRs/pushes to `main`/`rust-rewrite`, so use the open draft PR #4
(pushing to `feat/prompt-initial` triggers Host Tests automatically) and dispatch the Android
workflows manually against the branch:

```bash
cd /data/data/com.termux/files/home/rustyfiles-wt/prompt-initial
git push origin feat/prompt-initial
gh workflow run android-build.yml --ref feat/prompt-initial
gh workflow run android-apk.yml --ref feat/prompt-initial
gh run list --limit 10
gh run view <run-id> --log-failed
```

Alternatively clone `https://github.com/callofduty100p-web/rustyfiles-android.git` on a cloud
runner / codespace and run the same workflow commands. Do not run cargo/gradle tests on the
phone (heating policy).

Host Tests steps (`.github/workflows/host-tests.yml`): clippy `-D warnings`, `cargo test
--workspace`, `cargo test -p rfa-net --features net`, bench, `cargo deny check`, `cargo fmt
--all -- --check`. `Cargo.lock` was intentionally not regenerated during the code-first pass:
new crates `crates/rfa-docs`, `crates/rfa-vault` and new dependency edges in `rfa-index`,
`rfa-preview`, `rfa-net`, `rfa-nearby` must be resolved/committed by the verification agent
(CI updates the lock in-run only).

## Known verification results so far

### Run `52157073967` — Host Tests on PR #4 @ `4353987` (clippy failed)
- `rfa-vault/src/backup.rs`: E0277 many sites — `?` converts `VaultError` to `BackupError`
  but `BackupError` had no `From<VaultError>` variant. **Fixed** in `e947104` by adding
  `Vault(#[from] VaultError)` to `BackupError` and importing `VaultError`.
- `rfa-vault/src/crypto.rs:257` E0716 — temporary `&[info]` array passed to
  `Prk::expand` was dropped while borrowed by `Okm`. **Fixed** in `e947104` with a local
  `info_parts` array.
- `rfa-vault/src/vault.rs:1222` unused `mut` on `let mut file = writer.finish()?`.
  **Fixed** in `e947104`.
- Note: `cargo clippy` aborted at `rfa-vault`, so crates after it were not checked in this run.

### Run `52158242693` — Host Tests on PR #4 @ `8cb600a` (clippy failed)
- `rfa-fs/src/volume_caps.rs`: E0425 `cannot find type Volumes` at lines 83, 90, 174,
  180, 181. **Fixed** in `885c1fc` / merged in `3b167e4` by `use crate::Volumes;`.
- `rfa-vault` compiled past its previous errors in this run.

### Run `52158472598` — Host Tests on PR #4 @ `3b167e4` (clippy failed)
- `rfa-fs/src/volume_caps.rs:9` unused import `VolumeProvider` (`-D warnings`).
  **Fixed** in `fb20bd2` / merged in `8ab57fd` by removing it.

### Runs on `8cb600a` (old commit, superseded)
- `52158246451` Android Build Check and `52158250825` Android APK were dispatched against
  `8cb600a` (before the `rfa-fs` import fixes); inspect/re-dispatch after Host Tests passes.

### Run `52161565506` — Host Tests on PR #4 @ `b147cf8` (also `85c3fcc` run `52161802997`, `55691ec` run `52162242803`; clippy failed)
- `rfa-ops/src/lib.rs` Rust 2024/clippy errors from `1f2c629` are fixed by `b147cf8`; clippy now proceeds past `lib.rs` and fails in:
  - `rfa-ops/src/conflict.rs:205` — `struct ConflictComparison` is never constructed (dead_code under `-D warnings`), methods `newer`/`larger` at line 217 also unused. **Fix in progress** on `fix/audit-ops` (wire into conflict plumbing or otherwise make genuinely used; no `#[allow]`).
  - `rfa-ops/src/trash.rs:573` — `clippy::collapsible_if` in `purge_expired_at`. **Fix in progress** on `fix/audit-ops`.
- Clippy stops at `rfa-ops`, so later crates (`rfa-nearby`, `rfa-net`, `rfa-vault`, `rfa-docs`, `rfa-index`, `rfa-archive`, `rfa-ui`, ...) are still unverified under `-D warnings` on this commit.

### Earlier run (pre-merge history, for context)
- `52157073967` was on `4353987` after merging docs/index/preview/net/vault; `rfa-vault`
  errors listed above. All other workstreams had not yet been merged at that point.

## Not yet verified (next agent: run and append failures here)

1. Re-run Host Tests on `8ab57fd` or later after the unused-import fix; clippy may surface
   more `-D warnings` in `rfa-docs`, `rfa-index`, `rfa-preview`, `rfa-thumb`, `rfa-net`,
   `rfa-nearby`, `rfa-ops`, `rfa-archive`, `rfa-fs`, `rfa-vault`, `rfa-ui`.
2. `cargo test --workspace` and `cargo test -p rfa-net --features net` (new unit tests in
   `rfa-docs`, `rfa-index`, `rfa-preview`, `rfa-thumb`, `rfa-net`, `rfa-nearby`, `rfa-ops`,
   `rfa-fs`, `rfa-vault`, `rfa-archive`).
3. `cargo deny check` (new crate dependencies/licences/advisories; new workspace crates
   `rfa-docs`, `rfa-vault`) and `cargo fmt --all -- --check` (new code is not rustfmt-checked).
4. Android Build Check (`android-build.yml`) — compiles `rfa-ui` including the Slint
   `ListView` changes in `browser.slint`/`collections.slint`; Slint syntax has not been
   compiled yet; Java/Gradle changes in `AndroidManifest.xml`, `Bridge.java`, `RfaActivity`,
   `PlayerActivity`, `PlayerService`, `PdfActivity` are not compiled by Rust host tests.
5. Android APK (`android-apk.yml`) — single `librfa_ui.so` packaging, JNI symbol check,
   new release profile (`[profile.release]` opt-level=3/lto/codegen-units=1/strip/panic=unwind).
6. PR #3 (`feat/rfa-ui-real-search` @ `9c61cd9`, merged with `repair/android-audit` to bring
   `deny.toml`) — Host Tests run `52158212644` was in progress at handoff; check result.
7. Emulator smoke workflow `android-ui-smoke.yml` on the new APK if available.

## Known design/known-risk notes from the code-writing pass (already documented in area docs)

- `rfa-archive::extract_entry_to_writer` uses `open_entry_with_limits`, which buffers the
  selected entry in memory up to `max_write_bytes`; true zero-buffer streaming is a follow-up.
- `rfa-net` HTTP receiver binds `127.0.0.1` in `transfer_http.rs`; LAN browser transfer will
  likely need `0.0.0.0` binding and address advertisement.
- Smooth scrolling: Slint `ListView` virtualization is wired for browser phone/desktop lists
  and collections/search/trash/archives/recent/big-files; no fake smooth-scrolling settings
  toggle was added (Slint 1.19 has no per-list smoothing property). Needs Slint compile check.
- Android `RfaActivity` replaces NativeActivity as launcher but new Java activities/services
  are thin skeletons; Rust-side pending VIEW/SEND intent consumption and PlayerService/PDF
  launch wiring remain TODO.
- Vault KDF is PBKDF2-HMAC-SHA256 via `ring` (Argon2id pending approved dependency).
- Fill this report with every new error from cloud runs: workflow, run id, commit, crate/file,
  error text, root cause, status (open/fixed), and recommended fix.
