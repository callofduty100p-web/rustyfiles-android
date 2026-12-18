# Screen 04 — Browser: grid view

**Purpose:** thumbnail-first browsing for pictures, videos and mixed folders; same navigation, tabs, selection and menus as list view.
**Entry:** View mode `Grid` chosen from Sort & view (Screen 05) or Settings → Default view; per-tab state. **Tokens:** same shell as Screen 03; grid adds `surfaceSunken` thumbnails/placeholders, `skeletonBase`, `selectionFill`, `accent`, `onAccent`, `accentSubtle`, `radius.sm (8)`, `bodyMedium/bodySmall`, `elevation 0`, motion `press 120`, `selection 140`, `thumb fade-in 120 ms (no layout shift)`.

## Layout wireframe — phone 412 × 800 dp (3 columns; 360 dp uses 2, tablet 600+ uses 4–5)

```
┌────────────────────────────────────────────┐
│ status bar inset                           │
│ [places] Internal › Pictures › Camera [search][more]│ 56
│────────────────────────────────────────────│
│ [Camera ×] [Ferry ×]                 [+]   │ tab strip 48
│────────────────────────────────────────────│
│ ┌────────────┐  ┌────────────┐  ┌────────┐ │ outer 12, gap 8
│ │  [photo]   │  │  [photo]   │  │ [photo]│ │ tile 124 wide:
│ │  IMG_…233  │  │  IMG_…412  │  │ [edit] │ │  1:1 thumb radius 8
│ │  4.2 MB    │  │  3.8 MB    │  │ IMG_…  │ │ name 14/20 up to 2 lines
│ └────────────┘  └────────────┘  └────────┘ │ meta 12/16 muted tabular
│ ┌────────────┐  ┌────────────┐  ┌────────┐ │
│ │  [photo]   │  │  [glyph]   │  │  [zip] │ │
│ │  Ferry_…   │  │  Screenshot│  │delivery│ │
│ │  2.6 MB    │  │  640 KB    │  │ _photos│ │
│ └────────────┘  └────────────┘  └────────┘ │
│ ┌────────────┐  ┌────────────┐             │
│ │  [folder]  │  │  [video]   │             │
│ │  Edited    │  │  Clip_0314 │             │
│ │  Folder    │  │  18.4 MB   │             │
│ └────────────┘  └────────────┘             │
│                                   [ + FAB ]│
└────────────────────────────────────────────┘
```

Tile width is computed by the grid: `columns = max(2, floor((paneWidth - 2*12 + 8) / (112 + 8)))`, tile width = `(paneWidth - 24 - 8*(columns-1)) / columns`. At 412 dp → 3 columns × 124 dp; at 360 dp → 2 columns × 160 dp; at 600 dp pane → 5 columns × 112 dp.

## Components

- **Tile anatomy:** 1:1 thumbnail/illustration area `surfaceSunken` radius 8 dp; type glyph centred 32 dp for non-media files (folder/archive = `accentText`, other `onSurfaceMuted`); below: name `bodyMedium 14/20` max 2 lines end-ellipsis (extension preserved by stem middle-ellipsis on line 1/2 when possible), 2 dp gap, meta `bodySmall 12/16` `onSurfaceMuted` tabular (`4.2 MB`, `Folder`; child counts are not in `Meta`).
- **Thumbnails:** supplied by `rfa-thumb` off the UI thread; placeholder shows a centered 24 dp image/video glyph on `surfaceSunken`; when decoded, thumbnail fades in 120 ms (no movement). Low-memory/cache eviction simply returns to placeholder glyph; scroll position and selection are unchanged.
- **Selection badge:** 28 dp circle `accent` + `onAccent` check at thumbnail top-end (visual; whole tile toggles). Selected tile: 2 dp `accent` outline around thumbnail + badge + `selectionFill` behind text name (text and check keep contrast).
- **Top app bar, breadcrumb, tab strip, FAB, snackbar, dialogs:** identical to Screen 03.
- **List/grid switch:** via Sort & view sheet (Screen 05); switching keeps folder, scroll anchor is reset to the first row/first tile (honest and predictable) — no cross-fade on scroll; 140 ms state change on the active segment only.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Tiles as wireframed; 12 dp outer margin; 8 dp gaps; thumbnails or type glyphs; FAB present. |
| Pressed | `statePressed` layer over the thumbnail rectangle (radius 8) and text region, 120 ms; no scale bounce. |
| Focused | 2 dp `focusRing` around the whole tile with 2 dp offset; D-pad moves by grid columns/rows; Enter opens/toggles. |
| Selected | Selection mode (Screen 05): selection bar replaces top app bar; tiles selected with outline + check badge + name tint; count in bar updates. |
| Disabled | Read-only location: tiles remain tappable for preview/open; FAB hidden; mutating menu items disabled; read-only banner at top of grid. |
| Loading (initial) | 6 grid skeleton tiles (using the current column count): 1:1 `skeletonBase` block radius 8 + name bar 80% + meta bar 45%; no blocking spinner. |
| Loading (thumbnails) | Names and meta show first; each thumbnail shows `surfaceSunken` block with centered type glyph until `ThumbReady`; fade 120 ms; no skeleton pulse on placeholder (calm scroll). |
| Empty | Empty state (`This folder is empty` / `Copy files here or create a new folder.` / `New folder`) with geometric folder illustration; FAB hidden while empty-state action is shown. |
| Error | Same error states as Screen 03 (`Couldn't open this folder` / Retry; partial-listing banner). Broken thumbnail: tile shows the type-glyph fallback + a small 16 dp `error-circle` badge in a `surfaceRaised` chip at thumbnail bottom-end (top-end is reserved for the selection badge); TalkBack `Thumbnail unavailable`. Tile still opens preview. |
| Permission revoked | Grid freezes; Revoked permission card appears above tiles; tiles not interactive except opening the card actions; stale tiles remain visible with a small `lock` chip? Lock indicator on the section header area is enough; avoid per-tile clutter. |
| Scanning | Batches append tiles progressively; 4 dp indeterminate line under tab strip if first batch > 150 ms. |
| Low storage | Thumbnail cache writes are bounded and released on low-memory; the low-storage banner appears above the grid as in Screen 14 with `Dismiss`. |

## Copy strings

- Folder: `Pictures` / `Camera`; tabs `Camera`, `Ferry`; tile names `IMG_20260314_142233.jpg`, `IMG_20260309_180412.jpg`, `Screenshot_20260312-091504.png`, `Ferry_2026-03-10_001.jpg`, `Clip_20260314_142233.mp4`, `delivery_photos.zip`, folders `Edited`, `Panoramas`.
- Meta: `4.2 MB`, `3.8 MB`, `640 KB`, `18.4 MB`, `Folder`.
- Selected count (selection bar): `1 selected` / `3 selected`; selection bar icon labels: `Copy`, `Move`, `Move to Trash`, `More actions`, `Clear selection`.
- Read-only banner: `This location is read-only` / `You can browse and preview files here, but changes aren't allowed.` / `Dismiss`.
- Broken thumbnail TalkBack: `IMG_20260314_142233.jpg, JPEG image, 4.2 megabytes. Thumbnail unavailable. Double tap to preview.`
- Empty/error copy shared with Screen 03; snackbar examples: `Moved 3 items to Trash` [UNDO], `Copied 2 items to Pictures` [UNDO]? Undo for copy removes copies? Only if journal supports; show `Copied 2 items to Pictures` without undo unless rfa-ops confirms undo (WP-4). Use trash/rename/move undo copy strings only.

## Accessibility

- Each tile is one focusable node; label combines name, type, size and selection state; the check badge and thumbnail are decorative (`aria-hidden`).
- TalkBack traversal follows grid order (row-major, inline-start to inline-end, top to bottom); after switching list/grid, announce `Grid view, 24 items`.
- Thumbnail alt text is the file name via the tile label; images never rely on visual content alone.
- Font scaling 200%: name wraps to 2 lines and tiles grow vertically; grid column count may drop to preserve min 112 dp tile width (computed from pane width; text height adds below thumbnail). Nothing clips; meta stays tabular.
- Selection not colour-only: check badge + outline + tint + selection bar count. Focus ring visible on thumbnails and text.

## RTL behaviour

- Grid flows from inline start (right in RTL) to inline end; columns fill right-to-left in row-major order; outer margins mirror.
- Check badge sits at thumbnail top-end (top-left in RTL); selected outline is symmetric; name/meta align inline start (right).
- FAB bottom inline-end (bottom-left in RTL); selection bar order mirrors (close at inline start, count, actions). Numeric meta stays LTR-isolated (`4.2 MB`).
- File names in RTL locales render bidi correctly; extension remains LTR-isolated at the logical end.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Grid tile (tap/long-press) | whole tile; min width 112 dp; height >= 112 dp thumb + text (>= 144 dp) | PASS |
| Selection check badge | visual 28 dp inside whole-tile target; no separate small target | PASS |
| Top app bar icon buttons (places/search/more) | 48 × 48 dp | PASS |
| Breadcrumb segments / overflow | 48 dp height / 48 × 48 dp | PASS |
| Tab / close / new tab | 48 dp height / 48 × 48 / 48 × 48 | PASS |
| FAB | 56 × 56 dp | PASS |
| Selection bar actions | 48 × 48 dp each | PASS |
| Empty/error state actions | 48 dp tall buttons | PASS |
