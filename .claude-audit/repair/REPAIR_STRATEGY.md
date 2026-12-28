# Repair Strategy

## Inputs

A repair agent must begin with:

1. The complete audit report and findings register.
2. `.claude-audit/ARCHITECTURE.md` and `MODULE_GUIDE.md`.
3. `.claude-audit/EXECUTION_FLOWS.md` and `DEPENDENCY_MAP.md`.
4. `.claude-audit/UNRESOLVED_DEPENDENCIES.md`.
5. The actual source files and exact line references identified by findings.

## Verification before modification

- Reproduce or verify every finding against the current source and the audit snapshot.
- Confirm whether a finding is a defect, a design risk, or an unresolved assumption.
- Identify all callers, consumers, contracts, tests, and public APIs affected.
- Identify dependencies between findings before selecting a repair batch.
- Investigate before fixing when evidence is insufficient or behavior is ambiguous.

## Implementation principles

- Preserve existing functionality and module contracts.
- Make the smallest targeted correction that resolves the verified defect.
- Fix one logically connected group at a time.
- Avoid independent changes to interconnected modules.
- Do not introduce dependencies unless justified and approved.
- Do not perform broad rewrites or speculative cleanup.
- Record every modified file and every test added or updated.
- Revert or redesign any repair that introduces an observed regression.

## Severity and progress

Critical findings affecting security or data loss begin the repair queue. Architecture/API defects may block later fixes and must be resolved or explicitly documented before dependent stages proceed.
