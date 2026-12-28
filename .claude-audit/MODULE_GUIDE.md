# MODULE_GUIDE.md

This guide maps major implementation areas. It identifies source locations for file-by-file review; detailed APIs and call relationships must be extracted from source during each batch.

| Crate | Purpose | Important source | Tests/benchmarks | Primary consumers |
|---|---|---|---|---|
| `rfa-api` | Protocol, backend abstractions, cancel/error/types | `src/backend.rs`, `bridge.rs`, `protocol.rs`, `types.rs` | Crate manifest; workspace callers | UI, Android, filesystem and operations |
| `rfa-core` | Snapshot/state, arena, pipeline, sorting, tabs | `src/*.rs` | `tests/` | UI/core consumers |
| `rfa-fs` | Direct and SAF storage access | `src/direct.rs`, `src/saf.rs`, `src/volumes.rs`, `src/watch.rs` | `tests/` | Operations, index, preview, UI |
| `rfa-ops` | File operations, conflicts, journal, progress, trash | `src/operations.rs`, `journal.rs`, `trash.rs` | `tests/` | UI/API/Android consumers |
| `rfa-index` | Crawl/index/search/watch | `src/build.rs`, `crawl.rs`, `index.rs`, `search.rs`, `watcher.rs` | Crate tests absent in dedicated directory; inspect unit tests | UI and services |
| `rfa-preview` | Encoding/highlight/text/image preview | `src/*.rs` | Unit tests where present | UI/thumbnail consumers |
| `rfa-thumb` | Thumbnail decode, caches, worker and metrics | `src/*.rs` | `tests/bench.rs` | UI |
| `rfa-archive` | Archive conversion/edit/read/write support | `src/*.rs` | `tests/`, `benches/`, fixture data | UI/file operations |
| `rfa-android` | JNI/native integration | `src/jni_backend.rs`, `native.rs`, `bridge.rs` | `tests/host_bridge.rs` | Java shim and filesystem operations |
| `rfa-ui` | Slint UI and Rust state/view models | `src/app.rs`, `vm.rs`, `store.rs`, `logic.rs`, `.slint` | UI build assets | Desktop/Android application shell |
| `rfa-net` | FTP/SFTP/network backend | `src/ftp.rs`, `src/sftp.rs`, `src/credentials.rs` | No dedicated tests; inspect cfg(feature = net) | API/UI |
| `rfa-nearby` | Nearby discovery/trust/transfer | `src/*.rs` | `tests/loopback.rs` | API/UI |
| `rfa-mock` | Mock backends and synthetic data | `src/*.rs` | Workspace test consumers | Tests/experiments |

## Major Android Java classes

- `MainActivity.java`: activity lifecycle, bridge attachment, JNI self-test display, memory callbacks.
- `Bridge.java`: bridge and native method facade.
- `RfaProvider.java`: Android provider integration.
- `JobService.java`: background job integration.

## Major prototype areas

The `prototype/` tree is a separate TypeScript/React visual implementation and source of design behavior. It is not the Rust application source of truth unless explicitly wired to the implementation. `.claude-audit` should treat it as experimental context and not as proof of Rust behavior.
