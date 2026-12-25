# BASELINE — Stage 1 behavior to preserve, measurements, test plan

> **TEMPLATE — NOT STARTED.** Record results before changing anything on a named device
> or emulator with a release build. Never claim a command passed unless run; include the
> command and result. Later phases must add no new failures or warnings.

## Environment
- Host / device / emulator, OS, Rust, Android SDK/NDK, branches and commit

## Commands and results

| Check | Command | Result | Notes / existing failures |
|-------|---------|--------|---------------------------|
| rustfmt | `cargo fmt --all -- --check` | — | — |
| clippy | `cargo clippy --all-targets -- -D warnings` | — | — |
| tests | `cargo test --workspace` | — | — |
| net tests | `cargo test -p rfa-net --features net` | — | — |
| Android build/lint | — | — | — |
| dependency audit | `cargo deny check` | — | — |

## Performance/memory/size baseline
- Cold start, idle and peak memory, APK/AAB size, native `.so` per ABI
- 10k-file folder listing, large-tree scan, large-file copy
- Long-list scroll jank
- Anything not runnable: reason + manual check instructions

## Behavior to preserve / test plan
- — (map each preserved behavior to tests; note characterization tests to add first)
