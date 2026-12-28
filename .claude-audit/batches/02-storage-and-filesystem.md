# Batch 02-storage-and-filesystem — Storage and filesystem

## Purpose

Direct, SAF, volumes and watch implementations

## Exact file paths

- `crates/rfa-fs/Cargo.toml`
- `crates/rfa-fs/src/direct.rs`
- `crates/rfa-fs/src/error.rs`
- `crates/rfa-fs/src/lib.rs`
- `crates/rfa-fs/src/saf.rs`
- `crates/rfa-fs/src/util.rs`
- `crates/rfa-fs/src/volumes.rs`
- `crates/rfa-fs/src/watch.rs`
- `crates/rfa-fs/tests/bench.rs`
- `crates/rfa-fs/tests/common/mod.rs`
- `crates/rfa-fs/tests/direct.rs`
- `crates/rfa-fs/tests/odd_names.rs`
- `crates/rfa-fs/tests/saf.rs`
- `crates/rfa-fs/tests/volumes.rs`
- `crates/rfa-fs/tests/watch.rs`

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

- File count: 15
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
