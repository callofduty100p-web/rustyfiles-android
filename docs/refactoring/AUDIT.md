# AUDIT — Stage 1 (repository, Rust, boundary, Android, structure)

> **TEMPLATE — NOT STARTED.** Stage 1 is dormant. Do not edit production code or commit
> during Stage 1. Replace this placeholder with evidence-backed findings and file/symbol
> citations when the owner approves starting Stage 1. Mark every claim verified or assumed.

## Repository
- Branches, open issues/PRs, CI workflows, `.gitignore`
- Committed binaries/secrets, license obligations of referenced/copied code

## Rust
- Workspace/crate graph, feature flags, entry points
- Global state, async runtime/threads, channels, locks, cancellation, error types
- Reachable `unwrap`/`expect`/panic sites, every `unsafe` block, duplicate dependencies

## Boundary (JNI / NDK / native)
- Object lifetimes, thread attachment, local/global references
- Data copied across boundary, behavior on panic (including `panic=abort` limitations)

## Android platform
- Manifest, permissions, activity lifecycle, configuration changes, process death
- Services, notifications, storage access, Gradle/Cargo packaging
- R8 keep rules, ABIs, signing setup

## Structure
- God files, mixed responsibilities, cycles, duplication, hidden coupling
- Dead-code candidates (check JNI names, reflection, generated code before calling dead)

## Feature status (evidence required)

| Feature | Status (implemented / partial / stubbed / spec only) | Evidence (file:symbol) | Notes |
|---------|------------------------------------------------------|-------------------------|-------|
| — | — | — | — |

## Existing failures and warnings baseline
- Command, environment/device, result
- Items that could not be run: why + manual check

## Decisions needed from owner
- —
