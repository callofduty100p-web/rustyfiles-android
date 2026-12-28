# Batch 04-index-search-navigation — Index, search and navigation

## Purpose

Crawling, indexing, matching and search behavior

## Exact file paths

- `crates/rfa-index/Cargo.toml`
- `crates/rfa-index/src/build.rs`
- `crates/rfa-index/src/crawl.rs`
- `crates/rfa-index/src/index.rs`
- `crates/rfa-index/src/lib.rs`
- `crates/rfa-index/src/matchers.rs`
- `crates/rfa-index/src/persist.rs`
- `crates/rfa-index/src/search.rs`
- `crates/rfa-index/src/types.rs`
- `crates/rfa-index/src/watcher.rs`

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

- File count: 10
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
