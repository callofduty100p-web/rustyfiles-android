# Batch 01-api-and-core — API and core

## Purpose

Shared contracts and core state primitives

## Exact file paths

- `crates/rfa-api/Cargo.toml`
- `crates/rfa-api/src/backend.rs`
- `crates/rfa-api/src/bridge.rs`
- `crates/rfa-api/src/cancel.rs`
- `crates/rfa-api/src/error.rs`
- `crates/rfa-api/src/io.rs`
- `crates/rfa-api/src/lib.rs`
- `crates/rfa-api/src/protocol.rs`
- `crates/rfa-api/src/types.rs`
- `crates/rfa-core/Cargo.toml`
- `crates/rfa-core/src/arena.rs`
- `crates/rfa-core/src/lib.rs`
- `crates/rfa-core/src/memory.rs`
- `crates/rfa-core/src/pipeline.rs`
- `crates/rfa-core/src/sink.rs`
- `crates/rfa-core/src/snapshot.rs`
- `crates/rfa-core/src/sort.rs`
- `crates/rfa-core/src/tabs.rs`
- `crates/rfa-core/tests/alloc_budget.rs`
- `crates/rfa-core/tests/bench.rs`
- `crates/rfa-core/tests/pipeline.rs`
- `crates/rfa-core/tests/property_sort.rs`
- `crates/rfa-core/tests/snapshot.rs`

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

- File count: 23
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
