# Batch 13-experimental-code — Experimental code

## Purpose

Technology spikes and dormant refactoring documentation

## Exact file paths

- `spikes/.gitignore`
- `spikes/README.md`
- `spikes/s1-slint-hello/Cargo.lock`
- `spikes/s1-slint-hello/Cargo.toml`
- `spikes/s1-slint-hello/android/app/build.gradle.kts`
- `spikes/s1-slint-hello/android/app/src/main/AndroidManifest.xml`
- `spikes/s1-slint-hello/android/app/src/main/res/values/strings.xml`
- `spikes/s1-slint-hello/android/build.gradle.kts`
- `spikes/s1-slint-hello/android/gradle.properties`
- `spikes/s1-slint-hello/android/gradle/wrapper/gradle-wrapper.jar`
- `spikes/s1-slint-hello/android/gradle/wrapper/gradle-wrapper.properties`
- `spikes/s1-slint-hello/android/gradlew`
- `spikes/s1-slint-hello/android/gradlew.bat`
- `spikes/s1-slint-hello/android/settings.gradle.kts`
- `spikes/s1-slint-hello/src/lib.rs`
- `spikes/s2-virtual-list/Cargo.lock`
- `spikes/s2-virtual-list/Cargo.toml`
- `spikes/s2-virtual-list/src/arena.rs`
- `spikes/s2-virtual-list/src/bin/s2_bench.rs`
- `spikes/s2-virtual-list/src/lib.rs`
- `spikes/s2-virtual-list/src/model.rs`
- `spikes/s3-storage/Cargo.lock`
- `spikes/s3-storage/Cargo.toml`
- `spikes/s3-storage/src/main.rs`
- `spikes/s4-bridge/Cargo.lock`
- `spikes/s4-bridge/Cargo.toml`
- `spikes/s4-bridge/java/dev/rustyfiles/spike/s4/BridgeSpike.java`
- `spikes/s4-bridge/src/bin/s4_bench.rs`
- `spikes/s4-bridge/src/lib.rs`

## Related modules

See `../MODULE_GUIDE.md` and `../DEPENDENCY_MAP.md`.

## Dependencies on previous batches

See `../BATCH_PLAN.md` and cross-module paths in `../EXECUTION_FLOWS.md`.

## Important execution paths

Inspect relevant source-backed flows in `../EXECUTION_FLOWS.md`.

## Required context documents

- `../ARCHITECTURE.md`
- `../MODULE_GUIDE.md`
- `../EXECUTION_FLOWS.md`
- `../DEPENDENCY_MAP.md`

## Suggested inspection priorities

1. Public entry points and exports.
2. Error propagation and resource ownership.
3. Cross-batch callers.
4. Tests and regression evidence.
5. Platform or concurrency constraints.

## Estimated complexity

- File count: 29
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
