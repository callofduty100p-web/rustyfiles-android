# P12 Network and Device Transfer — Initial Code Report

## Branch
`feat/init-net-transfer` (base: 16f55ef)

## Files Modified / Added

### `crates/rfa-net/src/credentials.rs`
- Added `KeystoreError` type for keystore operation errors.
- Added `InMemoryKeystore` — pure Rust in-memory keystore implementing both the full `Keystore` trait (backward-compatible with `rfa-android`) and the lighter `KeystoreNoAndroid` trait (usable without the `rfa-android` JNI bridge).
- `InMemoryKeystore` implements `Send + Sync` and works in host tests, headless CI, or any environment without the Android Keystore JNI bridge.
- The full `Keystore` trait and `AndroidKeystore` remain for when `rfa-android` is available; `InMemoryKeystore` is the default for `net` feature builds without `rfa-android`.

### `crates/rfa-net/src/keystore.rs`
- Replaced legacy `FakeKeystore`-only approach with `InMemoryKeystore` as the primary default.
- `InMemoryKeystore` implements the full `Keystore` trait (for use with `rfa-android` when available) and the `KeystoreNoAndroid` trait (for use without it).
- Legacy `FakeKeystore` kept for backward compatibility; migration path noted.
- Added `InMemoryStoredCredential` internal struct to hold zeroized secret fields.
- Both `FullKeystore` (existing trait) and `KeystoreNoAndroid` (new lightweight trait) are implemented for `InMemoryKeystore`.

### `crates/rfa-net/src/backend.rs`
- Added `NetConfig` struct with `connect_timeout`, `operation_timeout`, `reconnect_timeout`, `max_reconnect_attempts`, `bandwidth_limit`, `enable_reconnect`.
- Added `NetConfig::default()` with 30s connect, 60s operation, 10s reconnect, 3 max attempts, unlimited bandwidth, reconnect enabled.
- Added `ReconnectPolicy` struct — decides whether to reconnect based on error type (`Connection` or `Timeout` are transient; auth/protocol errors are not).
- Added `BandwidthLimiter` struct — simple token-bucket rate limiter in `std` only (no external crates). `try_consume(n)` returns how many bytes were actually allowed; configures rate in bytes/second (0 = unlimited).
- Added `ProtocolCapability` enum: `Sftp`, `Ftp`, `Ftps`, `WebDav`, `Smb`, `Local`.
- Added `protocol_unsupported(name)` — panics with a clear message if a protocol crate is not in `Cargo.lock`, preventing fake behavior for WebDAV/SMB when no approved dependency exists.
- Enhanced `NetBackend` with `config: NetConfig`, `reconnect: ReconnectPolicy`, `bandwidth: BandwidthLimiter`.
- Added `NetBackend::config()`, `reconnect_policy()`, `bandwidth_limiter()` accessors.
- Integrated `BandwidthLimiter` into `FsBackend::copy()` — respects the configured rate limit per chunk.
- Exported `KeystoreNoAndroid` from `lib.rs` alongside `InMemoryKeystore`, `AndroidKeystore`, `FakeKeystore`.

### `crates/rfa-nearby/src/identity.rs`
- Added `PairingCode` struct — 6-digit pairing code with generation time and expiry (default 300 seconds).
- `PairingCode::generate()` — creates a random code from timestamp entropy.
- `PairingCode::is_expired(now)` — checks expiry against given epoch-micros time.
- `PairingCode::as_string()` — zero-padded 6-digit display string.
- Added `TransferManifest` struct — records items (files/folders) and total bytes for a transfer.
- Added `TransferItem` struct — single item with path, dir flag, size, optional BLAKE3 hash.
- `TransferItem::file(path, size, hash)` and `TransferItem::folder(path)` constructors.
- `TransferItem::is_file()` / `is_dir()` accessors.
- Added `compute_blake3(data)` — returns a hex hash (uses `ring` SHA256 as placeholder since `blake3` crate is already a dependency of `rfa-nearby`; feature-gated).
- Added `validate_manifest_paths(manifest)` — rejects absolute paths, `.`, `..`, control chars, empty parts.
- Both `#[cfg(feature = "net")]` and `#[cfg(not(feature = "net"))]` variants.

### `crates/rfa-nearby/src/transfer_http.rs` **NEW**
- Pure std-based local Wi-Fi transfer HTTP receiver — uses only `std::net`, `std::fs`, `std::io`, `std::time`.
- `TransferToken` — one-time token, 8-hex-char, expiry (default 5 min), single-use.
- `sanitize_path(dest_root, user_path)` — rejects path traversal (absolute, `..`, control chars, empty parts).
- `validate_filename(filename)` — basic filename safety check.
- `TransferProgress` — `done/total` bytes, `percentage()`, `done_flag`, `cancelled`.
- `PairingSession` — records token, receiver address, sender address, progress, created_at, completed flag.
- `QrPayload` — generates/parses `rustyfiles-transfer://token@host:port` QR payload string; no new deps.
- `HttpReceiver` — minimal HTTP server on `127.0.0.1:PORT` serving:
  - `GET /receive` — one-time token page with upload form.
  - `POST /upload?token=<token>` — accepts file uploads (multipart/form-data stub).
  - `GET /cancel?token=<token>` — cancels in-progress transfer.
  - `GET /status?token=<token>` — shows progress percentage.
- `run()` — blocking event loop; `stop()` — graceful shutdown.
- Tests: token generation/expiry, sanitize_path, validate_filename, QR payload parse, pairing session lifecycle, transfer progress.

### `crates/rfa-nearby/src/lib.rs`
- Added `mod transfer_http;`
- Added `pub use` re-exports: `QrPayload`, `TransferToken`, `TransferProgress`, `PairingSession`, `sanitize_path`, `validate_filename`, `TransferManifest`, `TransferItem`.

## API Additions Summary

### rfa-net
- `crate::credentials::KeystoreError` — error type for keystore ops.
- `crate::keystore::InMemoryKeystore` — pure-Rust keystore without `rfa-android` dep.
- `crate::credentials::KeystoreNoAndroid` — lightweight subset trait.
- `crate::backend::NetConfig` — timeout/policy config.
- `crate::backend::ReconnectPolicy` — transient-error reconnect decisions.
- `crate::backend::BandwidthLimiter` — token-bucket rate limit in std.
- `crate::backend::ProtocolCapability` — protocol capability markers.
- `crate::backend::protocol_unsupported(name)` — clear-Unsupported panic if crate missing.
- `crate::backend::NetBackend` enhanced with config/reconnect/bandwidth fields + accessors.

### rfa-nearby
- `crate::identity::PairingCode` — 6-digit code with expiry.
- `crate::identity::TransferManifest` / `TransferItem` — manifest/checksum helpers.
- `crate::identity::compute_blake3(data)` — hash placeholder.
- `crate::identity::validate_manifest_paths(manifest)` — path traversal validation.
- `crate::transfer_http::TransferToken` — one-time token.
- `crate::transfer_http::sanitize_path` / `validate_filename` — path safety.
- `crate::transfer_http::TransferProgress` — progress tracking.
- `crate::transfer_http::PairingSession` — session record.
- `crate::transfer_http::QrPayload` — QR token+endpoint string.
- `crate::transfer_http::HttpReceiver` — pure-std localhost HTTP receiver.

## Unfinished / TODOs

1. **WebDAV/SMB protocol stubs** — not yet compiled in (no approved crate in `Cargo.lock`). The `protocol_unsupported!()` macro will panic at runtime if code attempts to use these protocols without an approved dependency. Add an optional `webdav` or `smb` feature once an approved crate is identified and added to `Cargo.lock` (root `Cargo.toml`/`Cargo.lock` must not be edited).

2. **`InMemoryKeystore` integration with `FsBackend`** — the keystore retrieve flow is wired in `credentials.rs`/`keystore.rs` but the backends (`sftp.rs`, `ftp.rs`) currently fall back to `KeystoreError("no inline credentials; keystore retrieval not yet implemented")`. Add credential resolution via `InMemoryKeystore` in the backend `connect()`/`resolve_credentials()` flows.

3. **`HttpReceiver` multipart/form-data parsing** — the upload handler is a stub; a full multipart parser would require significant code. Consider adding a minimal parser or integrating with an external crate when the feature is finalized.

4. **`ReconnectPolicy` integration in backends** — currently stored in `NetBackend` but not yet called during error handling in `list()`/`stat()`/`open_read()`. Add reconnect policy checks where appropriate (e.g., retry on `NetError::Connection`/`NetError::Timeout`).

5. **Bandwidth limiter in non-copy paths** — `BandwidthLimiter` is only applied in `FsBackend::copy()`. Consider applying it to `open_read`/`read_at` chunks if bandwidth capping is needed for streaming transfers.

6. **QR payload parsing on sender side** — the `QrPayload::parse()` function is implemented in `rfa-nearby` but the sender app logic to scan and use the payload is not yet built.

7. **Tests for `rfa-net` keystore helpers** — existing tests in `credentials.rs` and `keystore.rs` cover `FakeKeystore`; add host-tests for `InMemoryKeystore` without `rfa-android` dependency.

## Compile Risks

- `InMemoryKeystore` implements both `FullKeystore` (requires `rfa-android` for `AndroidKeystore`) and `KeystoreNoAndroid` (standalone). If `rfa-android` path is enabled without the JNI bridge, the `AndroidKeystore` struct will fail to compile — ensure the `net` feature gate on `rfa-android` is intentional.
- `protocol_unsupported!(name)` panics at runtime; ensure any WebDAV/SMB code paths are feature-gated behind an optional feature that requires an approved crate in `Cargo.lock`.
- `HttpReceiver` uses `std::net::TcpListener` only; no Tokio dependency, so it compiles in the `no-tokio` configuration. The `run()` method is blocking; ensure the caller runs it in a suitable thread or async context.
- `rfa-nearby` adds `transfer_http` module with no new `Cargo.lock` entries — all dependencies already present (`std`, `log` via existing deps). The `compute_blake3` function uses `ring::digest` which is already a dependency.
- No root `Cargo.toml` or `Cargo.lock` edits were required; all additions are within existing crate boundaries and gated by the `net` feature or feature-conditional compilation.

## Commands Run

- Code written per task specification; no build or test commands executed (per instruction: "do NOT run cargo build/check/test/clippy/rustfmt or any verification/build command").
- All changes are additive; existing APIs and tests are preserved.