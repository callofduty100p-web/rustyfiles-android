# AUDIT_RULES.md

1. Inspect actual source code, not documentation alone.
2. Review every file assigned to the current batch.
3. Do not invent defects or architecture.
4. Label confirmed defects separately from potential risks.
5. Follow cross-module dependencies in the dependency map.
6. Record exact file paths and line numbers.
7. Do not modify source code.
8. Mark only fully inspected files as reviewed.
9. Preserve finding IDs across conversations.
10. Update progress after every batch.
11. Request missing files rather than guessing.
12. Separate file-local findings from cross-module findings.
13. Verify branch and commit identity before auditing.
14. Never treat documentation claims as proof of implementation.
15. For Android behavior, distinguish compile evidence from device behavior.
