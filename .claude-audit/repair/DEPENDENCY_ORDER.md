# Dependency Order

Before selecting repair order, build a dependency graph of:

- Finding-to-finding dependencies.
- Finding-to-module dependencies.
- Public API and trait dependencies.
- JNI/Java boundary dependencies.
- State ownership and concurrency dependencies.
- Test fixture dependencies.
- Build/CI dependencies.

Default repair order follows `REPAIR_PHASES.md`, but a later-stage finding may be repaired earlier if it blocks a critical fix. A dependent finding must not be repaired in isolation when another module contract change is required.

Document each reorder in `CHANGELOG.md` with the affected findings and technical reason.
