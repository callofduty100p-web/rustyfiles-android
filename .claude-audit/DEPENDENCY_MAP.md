# DEPENDENCY_MAP.md

## Workspace dependencies

The dependency graph must be validated from every crate manifest. At high level:

```mermaid
flowchart TD
  UI[rfa-ui] --> API[rfa-api]
  UI --> CORE[rfa-core]
  UI --> MOCK[rfa-mock]
  ANDROID[rfa-android] --> API
  ANDROID --> FS[rfa-fs]
  OPS[rfa-ops] --> API
  OPS --> FS
  INDEX[rfa-index] --> API
  INDEX --> FS
  PREVIEW[rfa-preview] --> FS
  THUMB[rfa-thumb] --> FS
  NET[rfa-net] --> API
  NEARBY[rfa-nearby] --> API
  ARCHIVE[rfa-archive] --> OPS
```

Some edges are inferred and require manifest verification. The batch review must confirm exact dependencies and update this map if incorrect.

## Boundary layers

- `.slint`/Rust UI to Rust view-model/state: `rfa-ui` source and build.rs.
- Rust UI/core to native Android: `rfa-ui` Android entry plus `rfa-android`/JNI/Java.
- Java shim to native code: `android/app/.../Bridge.java` and `rfa-android/src/native.rs`/`jni_backend.rs`.
- SAF access: Java and JNI callbacks into `rfa-fs/saf.rs`.
- Shared contracts: `rfa-api` types and protocol.

## Shared state candidates

Inspect `rfa-core`, `rfa-ui/store.rs`, `rfa-ui/vm.rs`, callback registries in `rfa-android`, SAF sessions, thumbnail caches and operation journals for ownership, lifetime and thread-safety assumptions.
