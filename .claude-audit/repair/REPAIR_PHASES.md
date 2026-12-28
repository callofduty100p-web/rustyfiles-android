# Repair Phases

These stages are a default dependency order, not an authorization to repair. Reorder stages only with a documented dependency reason.

| Stage | Scope | Entry conditions | Exit criteria |
|---|---|---|---|
| 1 | Critical security vulnerabilities and data-loss risks | Audit findings verified | Defects mitigated; security/data regression tests pass or limitations documented |
| 2 | Fundamental architecture and API contract defects | Stage 1 stabilized | Contract decisions implemented or explicitly deferred; affected consumers updated consistently |
| 3 | Core filesystem and storage correctness | Contract boundaries verified | Listings, volumes, SAF/direct storage tests pass or unavailable tests documented |
| 4 | Android integration and permission handling | Storage behavior stable | JNI/Java boundaries reviewed; Android build/device tests reported accurately |
| 5 | File operations and recovery mechanisms | Storage semantics stable | Copy/move/delete/rename/trash/journal tests pass or limitations documented |
| 6 | Application services and state management | Core operations verified | State, cancellation, concurrency and recovery paths checked |
| 7 | Slint UI and user interaction problems | State/API contracts stable | UI behavior and existing UI checks verified |
| 8 | Performance and memory optimization | Correctness regressions excluded | Benchmarks or static budgets updated only with measured results |
| 9 | Remaining functionality and edge cases | Core stages complete | Remaining findings dispositioned and tested |
| 10 | Regression testing and final verification | All approved repairs complete | Full diff reviewed; available test matrix completed; report generated |
