# EXECUTION_FLOWS.md

Only source-supported implementation areas are listed. Exact call chains must be confirmed during batch audit.

## Desktop startup

1. `crates/rfa-ui/src/main.rs` invokes `rfa_ui::app::run_app()`.
2. `rfa-ui/src/app.rs` initializes the Slint application and view-model/state setup.
3. UI modules construct models and operations for presentation.

## Android startup

1. Android manifest loads the NativeActivity or declares the Java activity according to actual manifest/build configuration.
2. Slint’s `android_main` initializes the Android backend and runs the UI, or the Java harness starts and attaches `Bridge.java` according to which entry point is active.
3. Native/JNI callbacks and SAF handlers are initialized by `rfa-android` and `rfa-fs` where source paths apply.

## Directory listing

Trace from UI/store/ops to `rfa-api` and `rfa-fs::direct` or `rfa-fs::saf`. Verify direct and SAF branches and cancellation/error propagation in batch 02 and 07.

## Copy/move/rename/delete

Trace from UI operation state through `rfa-api` to `rfa-ops::operations`, conflict handling and `rfa-fs`. Journal/trash/recovery behavior is in `rfa-ops` and must be reviewed with filesystem semantics.

## Searching

Trace `rfa-index` build/crawl/search/matcher/persist/watcher modules and UI consumers.

## SAF operations and permissions

Trace Java `MainActivity`/`Bridge` tree-selection callbacks through `rfa-android` JNI and `rfa-fs::saf`. Android manifest and resource configuration are required context.

## Preview and thumbnails

Trace preview modules and thumbnail worker/cache/decoder modules to UI consumers. Image decoding and cache bounds must be reviewed for UI-thread and memory discipline.

## Background operations

Review `rfa-android::JobService`, callbacks/events, `rfa-ops::progress`, `rfa-ops::journal`, thumbnail workers and network/nearby workers only as supported by actual calls.

## Error handling and recovery

Trace crate-local error types to public APIs and UI/Android boundaries. Verify crash/panic behavior, JNI ABI handling and journal recovery against source and tests.
