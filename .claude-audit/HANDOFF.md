# CLAUDE AUDIT HANDOFF

1. Open Claude Free and start a fresh conversation.
2. Upload `.claude-audit/README.md`, `AUDIT_RULES.md`, `REPOSITORY_STATE.md`, `BRANCH_ANALYSIS.md`, `ARCHITECTURE.md`, `MODULE_GUIDE.md`, `EXECUTION_FLOWS.md`, `DEPENDENCY_MAP.md`, `BATCH_PLAN.md`, `AUDIT_PROGRESS.md`, `AUDIT_MASTER.md`, `UNRESOLVED_DEPENDENCIES.md` and `REVIEW_CHECKLIST.md`.
3. Use the audit initialization prompt below and specify commit `4008522925c47c7d2d81f936e49051c1f5635136`.
4. Upload each batch ZIP in the recommended order.
5. Ask for deep inspection of every file and every call chain contained in the batch.
6. Save updated `AUDIT_MASTER.md`, `AUDIT_PROGRESS.md`, and `UNRESOLVED_DEPENDENCIES.md` after each conversation.
7. Continue in a new conversation using `AUDIT_PROGRESS.md` and the continuation prompt.
8. After implementation batches, perform cross-module and security reviews.
9. Verify 100% coverage using the validation report and inventory JSON.
10. Hand only the generated final repair report and tracked findings to OpenCode.
