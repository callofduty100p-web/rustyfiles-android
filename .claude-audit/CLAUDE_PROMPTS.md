# Reusable Claude Prompts

## 1. Audit initialization

"Audit commit 4008522925c47c7d2d81f936e49051c1f5635136 on branch main. Follow `.claude-audit/AUDIT_RULES.md`. Inspect actual source files only, use repository documentation as context, and do not modify code or invent findings. Initialize `AUDIT_PROGRESS.md` and report the next batch."

## 2. Individual batch inspection

"Inspect the uploaded batch package and its manifest. Review every listed file completely. Follow cross-batch imports and calls, record exact file and line references, separate confirmed defects from risks, and update the audit documents without marking partial work complete."

## 3. Conversation continuation

"Continue from the uploaded progress and finding documents. Preserve finding IDs, review remaining files only, and do not duplicate already-completed findings unless cross-module verification requires it."

## 4. Cross-module investigation

"Trace the finding across every caller, API, implementation and test. Determine whether it is file-local or cross-module, identify missing evidence, and record unresolved call chains rather than guessing."

## 5. Security audit

"Perform a security-focused review for memory safety, unsafe code, JNI boundaries, authentication, secrets, file permissions, archive extraction, path traversal, races, command injection and supply-chain risks. Distinguish confirmed evidence from threat-model concerns."

## 6. Final completeness verification

"Compare fully reviewed files against `FILE_INVENTORY.json` and all batch manifests. Report omitted files, duplicate coverage, unresolved dependencies and any findings that lack sufficient evidence. Do not claim 100% coverage unless each relevant tracked file is accounted for."

## 7. Repair report generation

"Generate a final repair report only after approved findings are known. List original findings, resolved findings, remaining findings, modified files, tests run, tests not run, known limitations and final verification status. Do not invent repair outcomes."
