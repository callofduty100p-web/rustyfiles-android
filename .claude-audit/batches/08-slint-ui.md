# Batch 08-slint-ui — Slint UI

## Purpose

UI state, view models, operations and Slint components

## Exact file paths

- `crates/rfa-ui/Cargo.toml`
- `crates/rfa-ui/UI_CONTRACT.md`
- `crates/rfa-ui/assets/images/camera_botanical_glasshouse_1797713510668.jpg`
- `crates/rfa-ui/assets/images/camera_coastal_bridge_1797713510521.jpg`
- `crates/rfa-ui/assets/images/camera_espresso_desk_1797713506659.jpg`
- `crates/rfa-ui/assets/images/camera_mountain_dusk_1797713510163.jpg`
- `crates/rfa-ui/assets/images/photo_city_rain_1797712698236.jpg`
- `crates/rfa-ui/assets/images/photo_coastal_cliff_1797712698308.jpg`
- `crates/rfa-ui/assets/images/photo_espresso_desk_1797712695124.jpg`
- `crates/rfa-ui/assets/images/photo_mountain_trail_1797712697545.jpg`
- `crates/rfa-ui/build.rs`
- `crates/rfa-ui/src/app.rs`
- `crates/rfa-ui/src/lib.rs`
- `crates/rfa-ui/src/logic.rs`
- `crates/rfa-ui/src/main.rs`
- `crates/rfa-ui/src/model.rs`
- `crates/rfa-ui/src/ops.rs`
- `crates/rfa-ui/src/seed.rs`
- `crates/rfa-ui/src/store.rs`
- `crates/rfa-ui/src/vm.rs`
- `crates/rfa-ui/ui/app.slint`
- `crates/rfa-ui/ui/browser.slint`
- `crates/rfa-ui/ui/collections.slint`
- `crates/rfa-ui/ui/ferry.slint`
- `crates/rfa-ui/ui/home.slint`
- `crates/rfa-ui/ui/icons.slint`
- `crates/rfa-ui/ui/inspector.slint`
- `crates/rfa-ui/ui/modals.slint`
- `crates/rfa-ui/ui/operations.slint`
- `crates/rfa-ui/ui/preview.slint`
- `crates/rfa-ui/ui/remote.slint`
- `crates/rfa-ui/ui/settings.slint`
- `crates/rfa-ui/ui/sidebar.slint`
- `crates/rfa-ui/ui/theme.slint`
- `crates/rfa-ui/ui/topbar.slint`
- `crates/rfa-ui/ui/types.slint`
- `crates/rfa-ui/ui/widgets.slint`

## Related modules

See `../MODULE_GUIDE.md` and `../DEPENDENCY_MAP.md`.

## Dependencies on previous batches

See `../BATCH_PLAN.md` and cross-module paths in `../EXECUTION_FLOWS.md`.

## Important execution paths

Inspect relevant source-backed flows in `../EXECUTION_FLOWS.md`.

## Required context documents

- `../ARCHITECTURE.md`
- `../MODULE_GUIDE.md`
- `../EXECUTION_FLOWS.md`
- `../DEPENDENCY_MAP.md`

## Suggested inspection priorities

1. Public entry points and exports.
2. Error propagation and resource ownership.
3. Cross-batch callers.
4. Tests and regression evidence.
5. Platform or concurrency constraints.

## Estimated complexity

- File count: 37
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
