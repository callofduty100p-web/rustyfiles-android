# Batch 06-network-and-nearby — Network and nearby

## Purpose

Network storage and nearby transfer implementations

## Exact file paths

- `crates/rfa-nearby/Cargo.toml`
- `crates/rfa-nearby/src/discovery.rs`
- `crates/rfa-nearby/src/identity.rs`
- `crates/rfa-nearby/src/lib.rs`
- `crates/rfa-nearby/src/proto.rs`
- `crates/rfa-nearby/src/tls.rs`
- `crates/rfa-nearby/src/transfer.rs`
- `crates/rfa-nearby/src/trust.rs`
- `crates/rfa-nearby/tests/loopback.rs`
- `crates/rfa-net/Cargo.toml`
- `crates/rfa-net/src/backend.rs`
- `crates/rfa-net/src/credentials.rs`
- `crates/rfa-net/src/error.rs`
- `crates/rfa-net/src/ftp.rs`
- `crates/rfa-net/src/keystore.rs`
- `crates/rfa-net/src/lib.rs`
- `crates/rfa-net/src/sftp.rs`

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

- File count: 17
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
