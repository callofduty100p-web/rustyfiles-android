# Repair Agent Instructions

## Authorization gate

Do not start repairs until the user explicitly authorizes the repair phase after the Claude audit is complete.

## Before each repair stage

1. Check the current branch.
2. Check uncommitted changes.
3. Record the starting commit and audit commit.
4. Preserve unrelated user modifications.
5. Establish a recoverable Git checkpoint using a dedicated repair branch when appropriate.
6. Never use reset, clean, rebase, branch deletion or forced operations without explicit approval.

## Per repair group

1. Fix one logically connected group at a time.
2. Read all affected files before changing them.
3. Identify the intended behavior and affected contracts.
4. Verify the finding against actual source code and relevant tests.
5. Make minimal targeted changes only.
6. Record every modified file and why it changed.
7. Add or update targeted regression tests.
8. Review the complete diff and affected consumers.
9. Run the available verification commands.
10. Update `REPAIR_TRACKER.md`, `CHANGELOG.md`, and `REGRESSION_CHECKLIST.md`.

## Stop conditions

Stop and report instead of guessing if:

- The audit finding lacks sufficient evidence.
- The intended behavior is unclear or conflicts with contracts.
- A fix requires an API/architecture change not identified by the audit.
- A fix would require unrelated dependency changes.
- The environment cannot validate a platform or security behavior.
- A new regression appears and cannot be safely resolved.
