# ARCHITECTURE.md

## Scope and evidence

This document describes the implementation present at commit `4008522925c47c7d2d81f936e49051c1f5635136` on `main`. It distinguishes implemented source evidence from proposals and historical work.

## Workspace

The root Cargo workspace uses `members = ["crates/*"]` and contains the following implemented crates:

- `rfa-api`: shared types, protocol, backend and cancellation abstractions.
- `rfa-core`: arena, snapshots, sorting, tabs and pipeline primitives.
- `rfa-fs`: direct filesystem and Android SAF storage access, volumes and watches.
- `rfa-ops`: copy/move/rename/delete/trash/journal operations and conflict handling.
- `rfa-index`: indexing, crawling, searching and watchers.
- `rfa-preview`: text/encoding/highlight/image preview support.
- `rfa-thumb`: thumbnail memory/disk caches, decoding and workers.
- `rfa-archive`: archive formats and archive editing/conversion support.
- `rfa-android`: JNI bridge, callbacks, exceptions, native backend and Android shell integration.
- `rfa-ui`: Slint application, state, view models, operations and seed data.
- `rfa-net`: FTP/SFTP/network storage support.
- `rfa-nearby`: discovery, trust, identity and nearby transfer support.
- `rfa-mock`: synthetic/mock backends and test fakes.

## High-level flow

```mermaid
flowchart LR
  UI[Slint rfa-ui] --> API[rfa-api contracts]
  UI --> CORE[rfa-core state/primitives]
  API --> FS[rfa-fs]
  API --> OPS[rfa-ops]
  API --> INDEX[rfa-index]
  API --> PREVIEW[rfa-preview]
  API --> THUMB[rfa-thumb]
  FS --> ANDROID[rfa-android/JNI]
  ANDROID --> JAVA[Java/Android shim]
  OPS --> FS
  INDEX --> FS
  PREVIEW --> FS
  THUMB --> FS
```

## Startup

Desktop entry: `crates/rfa-ui/src/main.rs` calls `rfa_ui::app::run_app()`. Android entry: `android_main` in `crates/rfa-ui/src/lib.rs` initializes Slint's Android backend and calls `run_app()`. The Android APK currently also contains a Java harness activity; `MainActivity` is the WP-8 harness and is described by source comments as awaiting replacement with the Rust UI shell.

## UI-to-core communication

The UI crate contains `app.rs`, `model.rs`, `vm.rs`, `store.rs`, `logic.rs`, `ops.rs`, and `seed.rs`. `.slint` files are presentation components. The source comments in `rfa-ui/src/lib.rs` state that Rust owns data and view-model construction. The UI and core/API dependencies must be verified crate-by-crate in the manifests and module imports.

## Android integration

The Java shim handles Android activity, bridge attachment, SAF tree result callbacks and low-memory callbacks. `rfa-android` exposes native/JNI code and callback/event primitives. `rfa-fs/saf.rs` implements Storage Access Framework access behind Rust abstractions.

## Filesystem and storage

`rfa-fs` separates direct storage access and SAF access in `direct.rs` and `saf.rs`. `volumes.rs` identifies storage volumes, `watch.rs` provides change watching, and `util.rs` contains shared filesystem helpers.

## Operations

`rfa-ops` contains conflict handling, journal/recovery state, progress, trash handling and operations. It depends on filesystem abstractions and must be audited with `rfa-fs` to trace copy/move/delete behavior.

## State and concurrency

The Rust workspace uses std-oriented state and concurrency primitives where applicable. `rfa-nearby` and `rfa-net` contain dedicated networking behavior. The UI thread policy is documented by repository guidance, but actual thread ownership must be verified in source rather than inferred from documentation.

## Errors and recovery

Error types are defined within `rfa-api`, `rfa-fs`, `rfa-net` and `rfa-ops`. Journal and kill/recovery tests exist in `rfa-ops`. The complete propagation chain must be traced in source and batch review.
