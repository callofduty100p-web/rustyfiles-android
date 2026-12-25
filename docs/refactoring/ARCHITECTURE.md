# ARCHITECTURE — Stage 1 target design

> **TEMPLATE — NOT STARTED.** Replace with the proposed target architecture after the
> Stage 1 audit. Prefer the simplest design; every new crate, trait, layer, or dependency
> needs a concrete reason.

## Proposed boundaries
- Platform-independent core (operations/search/sorting/models) vs Android adapter owning
  JNI/platform calls vs UI view state that never blocks on I/O
- Dependency direction: UI → application logic → core; platform behind narrow interfaces

## Module responsibilities

| Module/crate | Responsibility | Public interface | Allowed dependencies | State owner | Error propagation |
|--------------|----------------|------------------|----------------------|-------------|-------------------|
| — | — | — | — | — | — |

## Target tree and dependency rules
- Are crates or plain modules enough?
- Mermaid component diagram(s) and dependency graph

## Rejected alternatives
- —
