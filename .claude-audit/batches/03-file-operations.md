# Batch 03-file-operations — File operations

## Purpose

Operations, archives, conflict, journal and trash behavior

## Exact file paths

- `crates/rfa-archive/Cargo.toml`
- `crates/rfa-archive/LICENSE.upstream`
- `crates/rfa-archive/benches/archive_bench.rs`
- `crates/rfa-archive/src/api.rs`
- `crates/rfa-archive/src/convert.rs`
- `crates/rfa-archive/src/edit.rs`
- `crates/rfa-archive/src/iso.rs`
- `crates/rfa-archive/src/lib.rs`
- `crates/rfa-archive/src/limits.rs`
- `crates/rfa-archive/src/names.rs`
- `crates/rfa-archive/src/own.rs`
- `crates/rfa-archive/src/pardeflate.rs`
- `crates/rfa-archive/src/parwrite.rs`
- `crates/rfa-archive/src/rar.rs`
- `crates/rfa-archive/src/stream.rs`
- `crates/rfa-archive/src/timeconv.rs`
- `crates/rfa-archive/src/tr.rs`
- `crates/rfa-archive/src/volume.rs`
- `crates/rfa-archive/src/zipwrite.rs`
- `crates/rfa-archive/tests/archive_tests.rs`
- `crates/rfa-archive/tests/data/generated/README.md`
- `crates/rfa-archive/tests/data/generated/enc-files.rar`
- `crates/rfa-archive/tests/data/generated/enc-solid-headers.rar`
- `crates/rfa-archive/tests/data/generated/src/a.txt`
- `crates/rfa-archive/tests/data/generated/src/klasör/b.bin`
- `crates/rfa-archive/tests/data/generated/src/klasör/boş.txt`
- `crates/rfa-archive/tests/data/rar4-enc.rar`
- `crates/rfa-archive/tests/data/volumes/README.md`
- `crates/rfa-archive/tests/data/volumes/src/gürültü.bin`
- `crates/rfa-archive/tests/data/volumes/src/küçük.txt`
- `crates/rfa-archive/tests/data/volumes/src/metin.txt`
- `crates/rfa-archive/tests/data/volumes/vol-enc.part1.rar`
- `crates/rfa-archive/tests/data/volumes/vol-enc.part2.rar`
- `crates/rfa-archive/tests/data/volumes/vol-enc.part3.rar`
- `crates/rfa-archive/tests/data/volumes/vol-solid.r00`
- `crates/rfa-archive/tests/data/volumes/vol-solid.r01`
- `crates/rfa-archive/tests/data/volumes/vol-solid.rar`
- `crates/rfa-archive/tests/data/volumes/vol.part1.rar`
- `crates/rfa-archive/tests/data/volumes/vol.part2.rar`
- `crates/rfa-archive/tests/data/volumes/vol.part3.rar`
- `crates/rfa-archive/tests/fixtures.rs`
- `crates/rfa-ops/Cargo.toml`
- `crates/rfa-ops/src/conflict.rs`
- `crates/rfa-ops/src/error.rs`
- `crates/rfa-ops/src/journal.rs`
- `crates/rfa-ops/src/lib.rs`
- `crates/rfa-ops/src/operations.rs`
- `crates/rfa-ops/src/progress.rs`
- `crates/rfa-ops/src/trash.rs`
- `crates/rfa-ops/tests/bench.rs`
- `crates/rfa-ops/tests/fault_injection.rs`
- `crates/rfa-ops/tests/kill_recover.rs`
- `crates/rfa-ops/tests/odd_names.rs`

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

- File count: 53
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
