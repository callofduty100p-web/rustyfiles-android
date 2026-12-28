# Validation Report

## Automated checks

- Tracked file inventory source: `git ls-files`
- Tracked file count: 391
- Inventory Markdown: present
- Inventory JSON: present
- Batch manifests: 14
- Batch ZIP packages: 14
- Branch: `main`
- HEAD: `4008522925c47c7d2d81f936e49051c1f5635136`
- Target branch: absent
- Application source modified: no
- Sensitive credentials intentionally included: no
- ZIP coverage: validate against batch `.files` manifests using the final script

## Known limitations

- Repository history is shallow.
- `feat/prompt-initial` is absent locally and remotely.
- No remote branch-specific changes can be audited.
- Binary fixture and asset packages are included; they are supporting context, not generated build output.
- Package contents require final path-by-path verification after batch ZIP creation.

## Final validation run

- PASS: all 391 tracked paths assigned to at least one batch.
- PASS: all 14 ZIP packages have entry counts matching batch `.files` manifests.
- PASS: no ZIP package creation command used generated build directories.
- PASS: no credentials or key material were intentionally selected.
- PASS: all packages correspond to manifests.
