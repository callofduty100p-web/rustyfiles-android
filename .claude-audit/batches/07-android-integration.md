# Batch 07-android-integration — Android integration

## Purpose

JNI, native bridge and Java/Gradle integration

## Exact file paths

- `android/.gitignore`
- `android/app/build.gradle.kts`
- `android/app/src/main/AndroidManifest.xml`
- `android/app/src/main/java/dev/rustyfiles/android/Bridge.java`
- `android/app/src/main/java/dev/rustyfiles/android/JobService.java`
- `android/app/src/main/java/dev/rustyfiles/android/MainActivity.java`
- `android/app/src/main/java/dev/rustyfiles/android/RfaProvider.java`
- `android/app/src/main/res/values/strings.xml`
- `android/app/src/main/res/xml/file_paths.xml`
- `android/build-native.ps1`
- `android/build.gradle.kts`
- `android/gradle.properties`
- `android/gradle/wrapper/gradle-wrapper.jar`
- `android/gradle/wrapper/gradle-wrapper.properties`
- `android/gradlew`
- `android/gradlew.bat`
- `android/settings.gradle.kts`
- `crates/rfa-android/Cargo.toml`
- `crates/rfa-android/src/bridge.rs`
- `crates/rfa-android/src/callbacks.rs`
- `crates/rfa-android/src/codec.rs`
- `crates/rfa-android/src/events.rs`
- `crates/rfa-android/src/exception.rs`
- `crates/rfa-android/src/global_ref.rs`
- `crates/rfa-android/src/jni_backend.rs`
- `crates/rfa-android/src/lib.rs`
- `crates/rfa-android/src/native.rs`
- `crates/rfa-android/src/shell.rs`
- `crates/rfa-android/tests/host_bridge.rs`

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
