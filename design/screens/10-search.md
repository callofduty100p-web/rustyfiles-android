# Screen 10 — Search

**Purpose:** find files and folders by name across storage using the name index when ready, or a direct folder walk when the index is off/building/excluded (with an honest notice). Not a content search (v1 searches names only).
**Entry:** search icon in browser/home/archive top bar; scope defaults to the active tab's volume (all storage when opened from Home). **Tokens:** `background`, `surface`, `surfaceRaised`, `surfaceSunken`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accent`, `accentText`, `accentSubtle`, `onAccentSubtle`, `signature`, `selectionFill`, `selectionBar`, `outline`, `outlineStrong`, `focusRing`, `warningSubtle`, `warningText`, `dangerText`, `successSubtle`, `onSuccessSubtle`, `skeletonBase`, `radius.sm/md/lg`, `elevation 0/3`, motion `press 120`, `stateChange 140`, `sharedAxis 200`, `snackbar 180`, type `bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium/titleMedium/titleLarge`.

## Layout wireframe — search screen (phone 360 × 640)

```
┌──────────────────────────────────────────┐
│ [back] ┌─────────────────────────────┐   │ 56 search bar row
│        │ [search] invoice      [×]   │   │ field 48 (surfaceSunken, r8)
│        └─────────────────────────────┘   │
│──────────────────────────────────────────│
│ [All][Files][Folders][Images][Docs][ZIP…]│ chips row 48, scroll
│──────────────────────────────────────────│
│ [info] Name index ready · 61,304 names   │ status strip 32 non-touch
│──────────────────────────────────────────│
│ Download / invoices · 3 results          │ group header 32 sticky? no
│ [glyph] invoice_2026-01.pdf              │ row 56
│         1.2 MB · 14 Mar 2026             │
│ [glyph] invoice_2026-02.pdf              │
│         1.4 MB · 14 Mar 2026             │
│ [glyph] invoice_summary.xlsx             │
│         82 KB · 10 Mar 2026              │
│──────────────────────────────────────────│
│ Documents / Finance / 2025 · 1 result    │ group header 32
│ [glyph] invoice_template.odt             │
│         18 KB · 02 Feb 2026              │
│──────────────────────────────────────────│
│ Pictures / Camera · 2 results            │
│ [glyph] invoice_scan_2026-02.jpg         │
│         2.1 MB · 14 Feb 2026             │
│ ...                                      │
└──────────────────────────────────────────┘
```

- **Search field row (56 dp):** back icon 48 dp inline start; field 48 dp (`components.md §16`) flex; optional filter icon 48 dp at inline end? Filters are chips below, so keep field trailing only `clear` 48 dp when query non-empty. Field autofocuses when Search opens; keyboard shows; IME action is Search. Back (system or icon): first press clears query if non-empty, second exits to previous screen; keyboard closes on scroll with content retained.
- **Scope:** under the field or as first chip: `in Internal storage` or `in Download / invoices` or `in backup_2026-03-01.tar.zst` (archive). Tapping opens scope sheet with `This folder`, volume root, `All storage` options 48 dp rows; changing scope clears results and reruns query. Search from archive is a direct scan of archive entries (`Searching inside backup_2026-03-01.tar.zst`); no index.
- **Filter chips:** single-select `All`, `Files`, `Folders`, `Images`, `Documents`, `Archives`, `Audio`, `Video`, `Code` (scrollable, 48 dp touch height; selected chip has check glyph + accentSubtle + border). Chips combine with query; if query empty show recent searches? Spec: empty query shows a compact helper `Search file and folder names` + recent searches list (up to 5, 48 dp rows with clock glyph and 48 dp remove `×`? avoid extra: tap fills query, long-press removes; simpler: no recent searches in v1? Not required by brief; skip recent searches to reduce scope. Empty query shows centered empty state "Search file and folder names" with no illustration? Use subtle search glyph; or suggestion chips `invoice`, `photo`, `backup`? Suggestions could feel fake; use neutral guidance: `Type a name to search. Results are grouped by folder.`). Good.
- **Status strip (non-interactive, min 32 dp):** index states:
  - **Ready:** `Name index ready · 61,304 names` (`onSurfaceMuted` with small `check` in `successText`; count from engine).
  - **Building:** `[4 dp determinate bar]` + `Building name index… 48,210 of 61,304 · Partial results` with `Turn off`? no, `Pause` not needed; strip is not interactive; partial results shown below as they match; note `Partial results while the index builds.` Use `warningSubtle`? Accent subtle info strip with progress bar.
  - **Stale/scanning:** `Updating changed folders… Showing results from the last index.` with indeterminate 4 dp bar (or determinate if count known).
  - **Off / direct walk:** `Name index is off. Searching Download as you type.` with text action `Turn on index` (48 dp target, can sit at strip end; strip grows to 48 dp when action present). Results come from direct folder walk (progressive batches, cancellable when query changes). If current folder is excluded from index, similar notice with `Turn on index` omitted and copy `This folder isn't in the name index. Searching as you type.`
  - **Index unavailable (permission):** permission card below field: `Name index needs access` / `Allow all files access to search all storage without waiting.` / `Allow access` / `Search this folder instead` (48 dp buttons). Direct walk of granted folders still works.
  - **Index error:** status strip `Index couldn't be read. Searching as you type.` with `Rebuild`? Put `Fix in Settings` text action 48 dp → Settings > Search; direct walk continues.
- **Results:** grouped by parent folder, groups ordered by path relevance? Define deterministic: groups sorted by folder path (locale-aware name order), results inside group sorted by Name ascending (natural, matching engine sort) or relevance? Keep Name ascending; matched substring highlighted with `accentSubtle` background + `onSurface` 500 weight (not colour-only: weight change + highlight), on light `accentSubtle` with onSurface high contrast; long names middle-ellipsis with highlight preserved. Group header: folder path (middle-ellipsis when long, bidi-isolated segments) + `· N results` (`labelMedium` 12/16 `onSurfaceMuted`), height 32 dp, non-interactive (not a touch target). Rows reuse file list row compact/standard by pane width; 56 dp compact two-line name + meta (`1.2 MB · 14 Mar 2026`) or standard columns. Tapping folder result navigates to it (and closes search? Keep search in back stack: opens folder browser, back returns to search with query/results preserved); tapping file opens Quick preview, back returns to results. Long-press result enters result selection? Multi-select in search results can copy/move/rename? Rename across folders is complex; spec: long-press opens context menu sheet (Preview/Open, Open containing folder, Copy, Move to Trash? Move/Delete across folders are valid engine ops; rename single item valid via dialog). Keep selection mode? To control scope, long-press in search shows context menu sheet with `Open`, `Open containing folder`, `Copy`, `Move`, `Rename`, `Move to Trash` (Copy/Move/Rename/Move to Trash operate on that item; location is the result's folder). No multi-select selection bar in search v1 (list as explicit simplification in WP-D gaps). Long-press menu uses screen 05 sheet.
- **Result count announcement:** after results settle (or per batch for direct walk throttled), announce `12 results for invoice` (`aria-live="polite"`).
- **Loading:** while query debounces/executes: keep previous results if query unchanged? On new query show 4 skeleton rows (or 3 group headers? simpler 4 row skeletons) if no results yet; for direct walk, show progressive rows as batches arrive with status strip `Searching… 24 results so far`; never block the field. Index query should return fast; skeletons avoid blank flash.

## States

| State | Behaviour / visual |
| --- | --- |
| Default (ready, results) | Field focused with query, chips, ready strip, grouped results. |
| Empty query | Field focused, placeholder `Search file and folder names`; helper centered: geometric search glyph 64 dp + `Search file and folder names` / `Type a name to search. Results are grouped by folder.` No chips results; filter chips remain visible but disabled? Keep chips visible but inactive until query non-empty? They can set filter before typing; keep enabled. |
| No results | Empty state below strip: geometric magnifier-with-document illustration; `No matches for “invoices_2026”` / `Check the spelling or try a shorter name.` / `Clear search` (tonal button 48). If direct walk still running, show `No matches yet` with progress instead of final empty state until walk completes. |
| Pressed | Row `statePressed`; chip `statePressed`; icon buttons `statePressed`; field press focuses. |
| Focused | 2 dp `focusRing` on field, chips, icon buttons, row focus ring inset; keyboard focus order: back → field → clear → scope chip → filter chips → results (row by row) → menu (opened). |
| Selected | Filter chip selected with check glyph; result long-press menu; no multi-select bar in v1 search (documented). Result selection state in list not used. |
| Disabled | Filter chips disabled while index permission card blocks global search? Direct-walk scope still allows chips; keep chips enabled for direct walk. `clear` hidden when empty. |
| Loading | Skeletons for index query before first results; direct-walk progressive rows + `Searching…` strip; index building partial results with determinate progress; no blocking overlay. |
| Error | Index scan error strip with `Fix in Settings` + direct walk fallback; direct walk error (PermissionDenied) → Revoked permission card `Grant access` / `Choose another folder`; `Io` error → inline error state `Search couldn't finish` / `The storage may be busy or disconnected.` / `Retry` (keeps query). Archive search error → inline error `Couldn't search this archive` / `The entry may be damaged.` / `Retry`. |
| Permission / index off | Index needs all-files permission → permission card under field (`Allow access` / `Search this folder instead`); if permission denied/revoked mid-search, partial results stay visible and card appears with Revoked copy; direct walk confined to granted folders. Index off (user setting) → direct-walk strip with `Turn on index` 48 dp action. |
| Scanning | Index building/updating strips as above; searching remains usable with partial results; archive scan strip. |
| Low storage | Index build may fail with `OutOfSpace`: strip `Name index couldn't be saved — storage is full.` + `Searching as you type.`; direct walk still works; no blocking. |
| Offline | Local search works offline (index is on-device). Future network locations excluded from index; not in v1. |

## Copy strings

- Field placeholder: `Search file and folder names`; clear: `Clear search`; back: `Back`.
- Scope chip: `in Internal storage`, `in Download / invoices`, `in backup_2026-03-01.tar.zst`; scope sheet: `Search in` / `This folder` / `Internal storage` / `All storage` / current path.
- Filters: `All`, `Files`, `Folders`, `Images`, `Documents`, `Archives`, `Audio`, `Video`, `Code`.
- Status strips: `Name index ready · 61,304 names`; `Building name index… 48,210 of 61,304 · Partial results`; `Updating changed folders… Showing results from the last index.`; `Name index is off. Searching Download as you type.` / `Turn on index`; `This folder isn't in the name index. Searching as you type.`; `Index couldn't be read. Searching as you type.` / `Fix in Settings`; `Name index couldn't be saved — storage is full.` / `Searching as you type.`; `Searching inside backup_2026-03-01.tar.zst`; `Searching… 24 results so far`.
- Results: query `invoice`; groups `Download / invoices · 3 results` with `invoice_2026-01.pdf` (`1.2 MB · 14 Mar 2026`), `invoice_2026-02.pdf` (`1.4 MB · 14 Mar 2026`), `invoice_summary.xlsx` (`82 KB · 10 Mar 2026`); `Documents / Finance / 2025 · 1 result` with `invoice_template.odt` (`18 KB · 02 Feb 2026`); `Pictures / Camera · 2 results` with `invoice_scan_2026-02.jpg` (`2.1 MB · 14 Feb 2026`).
- Empty/no results: `Search file and folder names` / `Type a name to search. Results are grouped by folder.`; `No matches for “invoices_2026”` / `Check the spelling or try a shorter name.` / `Clear search`; `No matches yet` / `Still searching this folder…`.
- Permission card: `Name index needs access` / `Allow all files access to search all storage without waiting.` / `Allow access` / `Search this folder instead`; Revoked variant: `Access revoked` / `RustyFiles no longer has access to this folder. Re-grant access to continue.` / `Grant access` / `Choose another folder`.
- Errors: `Search couldn't finish` / `The storage may be busy or disconnected.` / `Retry`; `Couldn't search this archive` / `The entry may be damaged.` / `Retry`.
- TalkBack: field label `Search file and folder names`; chips `All, selected`; result row `invoice_2026-01.pdf, PDF document, 1.2 megabytes, in Download, invoices. Double tap to preview.`; group headers read when entering group `Download, invoices, 3 results`; result count live announcement `12 results for invoice`; loading `Searching…`.

## Accessibility

- Field is a search role (`searchbox`) with clear label; filter chips are checkable; group headers are headings for TalkBack navigation; each result row is one focusable node including folder context in label (group header may be skipped as separate focus stop? Keep headings reachable by heading navigation, rows announce folder context too).
- Match highlights are bolder + tinted; text retains >= 4.5:1 contrast (onSurface on accentSubtle 14.44+ light / 13.25+ dark; accentSubtle dark text onSurface high).
- Live region announcements throttled: query result count after idle 300 ms, direct walk every batch-complete or 2 s; avoid chatter per batch.
- At 200% font scale: field grows, chips scroll horizontally, group headers wrap? Group headers truncate with path menu? Allow 2 lines via min-height 32 growing; rows grow per Screen 03; keyboard does not cover field (IME insets applied).
- Result context menu sheet 56 dp rows with TalkBack labels; destructive row `Move to Trash` labelled destructive in context.

## RTL behaviour

- Search field row mirrors: back at inline start (right), field flex, clear at inline end of field (left); text alignment follows locale; placeholder right-aligned in RTL. Filter chips scroll RTL; scope chip mirrors.
- Status strip text right-aligned; progress bar fills inline end direction (right-to-left); action `Turn on index` at inline end (left).
- Group headers are folder paths; segments bidi-isolated; truncation at end of displayed path (which is inline end); result rows mirror glyph slot/name/columns; file names/extensions isolated; match highlight follows substring in name.
- Toast/live announcements localized; numeric counts LTR-isolated (`3 results` reads localized string with number kept LTR).
- Sheets and permission card mirror as per components.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Back button / field / clear button | 48 × 48 dp / 48 dp height / 48 × 48 dp | PASS |
| Scope chip | 48 dp touch height | PASS |
| Filter chips | 48 dp touch height | PASS |
| Status strip action (`Turn on index`, `Fix in Settings`) | 48 dp tall text button; strip grows to 48 dp when action present | PASS |
| Permission card actions | 48 dp tall | PASS |
| Result rows | 56 dp min height | PASS |
| Context sheet rows | 56 dp | PASS |
| Empty/error actions (`Clear search`, `Retry`, `Grant access`) | 48 dp tall | PASS |
| Group headers (non-interactive) | n/a | n/a |
