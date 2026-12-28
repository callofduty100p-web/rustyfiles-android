# Regression Checklist

Complete this checklist for every repair group.

- [ ] Current branch and starting commit recorded.
- [ ] Uncommitted changes checked and preserved.
- [ ] Complete diff reviewed.
- [ ] Affected callers and consumers checked.
- [ ] Public API and module contracts checked.
- [ ] Error propagation checked.
- [ ] Ownership and resource lifetime checked.
- [ ] Cancellation and concurrency behavior checked.
- [ ] Android permission and lifecycle compatibility checked.
- [ ] Existing tests run and results recorded.
- [ ] Targeted regression tests added or updated when feasible.
- [ ] Security or data-loss regression tests added when applicable.
- [ ] Rust compilation performed when available.
- [ ] Cargo tests/clippy/fmt performed when available.
- [ ] Android build performed when the toolchain is available.
- [ ] Device-only behavior marked as unverified when no device is available.
- [ ] New problem or failed test resolved before continuing.
- [ ] `REPAIR_TRACKER.md` and `CHANGELOG.md` updated.
