# Batch 10-tests-and-validation — Tests and validation

## Purpose

Crate tests, fixture data and benchmarks

## Exact file paths

- `.github/workflows/android-apk.yml`
- `.github/workflows/android-build.yml`
- `.github/workflows/android-ui-smoke.yml`
- `.github/workflows/host-tests.yml`
- `bench/baselines/host-windows-x86_64.json`
- `bench/device-bench.sh`
- `bench/gate.py`
- `bench/host-bench.ps1`
- `bench/release-profile.toml`
- `bench/rfa-bench/.cargo/config.toml`
- `bench/rfa-bench/Cargo.lock`
- `bench/rfa-bench/Cargo.toml`
- `bench/rfa-bench/src/bin/rfa-bench.rs`
- `bench/rfa-bench/src/bin/rfa-fixture-gen.rs`
- `bench/test_gate.py`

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
