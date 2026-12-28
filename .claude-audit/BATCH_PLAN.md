# BATCH_PLAN.md

The audit should proceed in the following order:

1. `00-repository-foundation`
2. `01-api-and-core`
3. `02-storage-and-filesystem`
4. `03-file-operations`
5. `04-index-search-navigation`
6. `05-preview-and-media`
7. `06-network-and-nearby`
8. `07-android-integration`
9. `08-slint-ui`
10. `09-mock-and-support`
11. `10-tests-and-validation`
12. `11-build-and-ci`
13. `12-prototype-and-design`
14. `13-experimental-code`

## Coverage principle

Every tracked file is assigned to at least one batch using `batch-map.tsv`. Tightly coupled implementation areas are kept together; tests and benchmarks remain in dedicated supporting batches and may cross-reference implementation batches.
