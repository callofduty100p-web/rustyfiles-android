# Batch 12-prototype-and-design — Prototype and design

## Purpose

TypeScript prototype and design specifications

## Exact file paths

- `design/components.md`
- `design/contrast-report.md`
- `design/previews/assets/base.css`
- `design/previews/assets/components.css`
- `design/previews/assets/tokens.css`
- `design/previews/browse-grid.html`
- `design/previews/browse-list.html`
- `design/previews/ferry.html`
- `design/previews/home.html`
- `design/previews/operations.html`
- `design/previews/settings.html`
- `design/screens/01-onboarding-permissions.md`
- `design/screens/02-home-places.md`
- `design/screens/03-browser-list.md`
- `design/screens/04-browser-grid.md`
- `design/screens/05-selection-and-menus.md`
- `design/screens/06-tabs-and-dual-pane.md`
- `design/screens/07-operations.md`
- `design/screens/08-bulk-rename.md`
- `design/screens/09-archives.md`
- `design/screens/10-search.md`
- `design/screens/11-quick-preview.md`
- `design/screens/12-settings.md`
- `design/screens/13-ferry.md`
- `design/screens/14-global-states.md`
- `design/tokens.json`
- `design/tools/build_preview_css.mjs`
- `design/tools/verify_tokens.mjs`
- `prototype/index.html`
- `prototype/metadata.json`
- `prototype/package.json`
- `prototype/public/assets/aistudio/image_77d3ba20.png`
- `prototype/public/assets/aistudio/rustyfiles-pro-1-home_7922a6f2.png`
- `prototype/public/assets/aistudio/rustyfiles-pro-2-browser-selection_3360bec3.png`
- `prototype/public/assets/aistudio/rustyfiles-pro-3-tablet-workspace_16b523c6.png`
- `prototype/public/assets/aistudio/rustyfiles-pro-design-prompt_62c6e1b9.md`
- `prototype/src/App.tsx`
- `prototype/src/assets/images/camera_botanical_glasshouse_1797713510668.jpg`
- `prototype/src/assets/images/camera_coastal_bridge_1797713510521.jpg`
- `prototype/src/assets/images/camera_espresso_desk_1797713506659.jpg`
- `prototype/src/assets/images/camera_mountain_dusk_1797713510163.jpg`
- `prototype/src/assets/images/photo_city_rain_1797712698236.jpg`
- `prototype/src/assets/images/photo_coastal_cliff_1797712698308.jpg`
- `prototype/src/assets/images/photo_espresso_desk_1797712695124.jpg`
- `prototype/src/assets/images/photo_mountain_trail_1797712697545.jpg`
- `prototype/src/components/BrowserPane.tsx`
- `prototype/src/components/FileIcon.tsx`
- `prototype/src/components/InspectorPanel.tsx`
- `prototype/src/components/Modals.tsx`
- `prototype/src/components/ProNavigation.tsx`
- `prototype/src/components/QuickPreviewModal.tsx`
- `prototype/src/components/SecondaryViews.tsx`
- `prototype/src/components/StorageBreakdownChart.tsx`
- `prototype/src/data/seedFs.ts`
- `prototype/src/index.css`
- `prototype/src/lib/bigFiles.test.ts`
- `prototype/src/lib/bigFiles.ts`
- `prototype/src/lib/bulkRename.ts`
- `prototype/src/lib/favorites.test.ts`
- `prototype/src/lib/favorites.ts`
- `prototype/src/lib/fileChips.test.ts`
- `prototype/src/lib/fileChips.ts`
- `prototype/src/lib/fsLogic.test.ts`
- `prototype/src/lib/fsOps.ts`
- `prototype/src/lib/fsTypes.ts`
- `prototype/src/lib/preview.ts`
- `prototype/src/lib/search.ts`
- `prototype/src/lib/seedData.ts`
- `prototype/src/lib/storageBreakdown.test.ts`
- `prototype/src/lib/storageBreakdown.ts`
- `prototype/src/main.tsx`
- `prototype/src/types/fs.ts`
- `prototype/src/utils/fsLogic.test.ts`
- `prototype/src/utils/fsLogic.ts`
- `prototype/tsconfig.json`
- `prototype/vite.config.ts`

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

- File count: 76
- Review proportionally; large binary assets and fixtures are supporting context.

## Completion criteria

- Every listed path was inspected.
- Cross-module dependencies were followed.
- Findings use exact paths and line numbers.
- Progress was updated.
