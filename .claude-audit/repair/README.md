# Repair Workflow

This directory prepares a controlled post-audit repair process. It is not a repair authorization and contains no source-code changes.

The repair workflow starts only after the external Claude audit is complete and the user explicitly authorizes repairs.

## Documents

- `REPAIR_STRATEGY.md` — repair principles and verification model
- `REPAIR_PHASES.md` — dependency-ordered repair stages
- `REPAIR_TRACKER.md` — finding and repair status tracking
- `REGRESSION_CHECKLIST.md` — checks required after each repair group
- `DEPENDENCY_ORDER.md` — cross-module repair ordering rules
- `CHANGELOG.md` — repair-only change record
- `AGENT_INSTRUCTIONS.md` — instructions for the repair coding agent
- `FINAL_REPAIR_REPORT.md` — final report created only after repairs
