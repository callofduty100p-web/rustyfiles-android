# Work-package notes

Every completed WP writes `docs/wp/WP-N.md` (WP-D writes `docs/wp/WP-D.md`) containing:

1. **Decisions** — design/implementation choices and why.
2. **Known gaps** — what is not done, `(verify)` items still open, risks.
3. **Measured numbers** — every benchmark result with device model, Android version, build mode
   (debug/release), and whether it was an emulator or physical device. Never report unmeasured
   numbers.
4. **Tests & commands** — commands run with pass/fail output summary.
5. **Upstream usage** — files copied/adapted, upstream commit, changes (also add to `UPSTREAM.md`).
6. **CRs** — links to any change requests filed.
