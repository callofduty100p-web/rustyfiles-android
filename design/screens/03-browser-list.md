# Screen 03 — Browser: list view (with breadcrumb, tabs strip, new folder, rename)

**Purpose:** dense, content-first folder listing; primary v1 browsing surface.
**Entry:** Home volume/place, tab, folder tap, search reveal, back/forward. **Tokens:** `background`, `surface`, `surfaceRaised`, `surfaceSunken`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accent`, `onAccent`, `accentPressed`, `accentText`, `accentSubtle`, `onAccentSubtle`, `signature`, `selectionFill`, `selectionBar`, `outline`, `outlineStrong`, `focusRing`, `skeletonBase`, `skeletonHighlight`, `surfaceInverse`, `onSurfaceInverse`, `actionInverse`, `dangerText`, `radius.sm (8)`, `radius.md (12)`, `elevation 0/2/3`, type `titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`, motion `press 120`, `selection 140`, `sharedAxis 200`, `snackbar 180`, `sheetEnter 220`.

## Layout wireframe — compact phone (360 × 640 dp, pane width < 480)

```
┌──────────────────────────────────────────┐
│ status bar inset                         │
│ [places] Internal › Download › invoices  │ top app bar 56, breadcrumb inline
│                      [search] [more]     │  ↓ segments 48 dp, current 500
│──────────────────────────────────────────│ 1 dp outline
│ [invoices ×] [DCIM ×]             [+]    │ tab strip 48 (2+ tabs only)
│──────────────────────────────────────────│ 1 dp outline
│ [glyph] march                            │ row 56 compact (two-line)
│         24 items · 12 Mar 2026           │ bodySmall muted, tabular
│ [glyph] paid                             │
│         Folder · 14 Mar 2026             │
│ [glyph] invoice_2026-01.pdf              │
│         14 Mar 2026 · 1.2 MB             │
│ [glyph] invoice_2026-02.pdf              │
│         14 Mar 2026 · 1.4 MB             │
│ [glyph] invoice_2026-03.pdf              │
│         12 Mar 2026 · 1.2 MB             │
│ [glyph] invoice_summary.xlsx             │
│         10 Mar 2026 · 82 KB              │
│ [glyph] notes_march.txt                  │
│         09 Mar 2026 · 4 KB               │
│ [glyph] Quarterly_Rep…Q1_2026.pdf        │   long name: middle ellipsis
│         14 Mar 2026 · 2.1 MB             │
│                                          │
│                              [ + FAB ]   │ 56, margin 16
│ ┌──────────────────────────────────────┐ │ snackbar 48, inverse
│ │ Moved 2 items to Trash       UNDO    │ │ 8 s, above inset + FAB
│ └──────────────────────────────────────┘ │
└──────────────────────────────────────────┘
```

## Layout wireframe — wide single pane (pane width 720+; e.g. tablet 840 × 700)

```
┌────────────────────────────────────────────────────────────────────┐
│ [places] Internal storage › SD card › backups › 2026-03  [search][more]│ 56
│────────────────────────────────────────────────────────────────────│
│ [2026-03 ×] [Downloads ×] [Ferry ×]                        [+]     │ 48
│────────────────────────────────────────────────────────────────────│
│ Name                                        Type     Size   Modified │ col header 32 (labelMedium muted)
│ [glyph] project-assets.zip                 ZIP      48 MB  14 Mar 2026│ row 56 standard/wide
│ [glyph] rustydesk_backup                    Folder   —     14 Mar 2026│
│ [glyph] photos.tar.zst                     ZST      1.28 GB 12 Mar 2026│
│ [glyph] notes_2026-03.md                   MD       6 KB   12 Mar 2026│
│ ...                                                                │
│                                                                 FAB│
└────────────────────────────────────────────────────────────────────┘
```

Columns are chosen by **pane width**: `< 480 dp` compact two-line (no column header); `480–719 dp` single-line Name + Size 72 + Modified 112; `>= 720 dp` adds Type 88 before Size. Right-aligned numeric columns use tabular figures. Folder size is shown as `—` (em dash) when the backend has no size, never `0 B`.

## Interaction and components

- **Top app bar (56 dp):** `places` icon button opens Home; breadcrumb inline (Screen 03 uses `design/components.md §6`): ancestors `bodyMedium onSurfaceMuted`, current `labelLarge 500 onSurface`; overflow ancestors collapse to `…` 48 dp button opening a path menu; `search` opens Search screen; `more-vertical` opens Sort & view sheet (Screen 05). The overflow `…` button lists all ancestor segments in a path menu; the current folder name appears in full in the dialog/sheet context lines.
- **Tabs strip (48 dp):** visible only when >= 2 tabs; active tab has 3 dp `signature` bar at bottom edge and `surfaceRaised` background; close 48 dp target; `+` new tab 48 dp. Single tab: strip hidden to give list room.
- **List rows:** per `components.md §4`; 56 dp compact two-line; folder glyphs rust `accentText`; files use family glyphs (`onSurfaceMuted`); divider inset 52 dp inline start. Tap folder → navigate; tap file → Quick preview (Screen 11); long-press → selection mode + check that item (Screen 05); tap a row in selection mode toggles.
- **FAB:** 56 dp compact `accent`/`onAccent` `plus` icon, label `New folder` (contentDescription), bottom inline-end 16 dp margin, sits above bottom inset and above snackbar when present (snackbar lifts above FAB or FAB hides? Spec: snackbar shown above FAB: snackbar bottom margin = FAB margin + 56 + 8 = 80 dp; FAB remains). Hidden in selection mode, search, archives, Trash.
- **New folder:** tap FAB opens `New folder` dialog: text field prefilled `New folder` with stem selected, helper `Created in Download / invoices`; buttons `Cancel` / `Create`; `Create` disabled when empty or when a same-name folder/file exists (inline error `A file or folder named “New folder” already exists.` with `error-circle`). On submit, dialog shows in-button `Creating…`, then closes; new row appears highlighted at sorted position and snackbar `Created “New folder”` (plain, 4 s; undo applies to trash, move and rename). If creation fails: inline dialog error `Couldn't create folder.` + reason from `FsError` (`Storage is full`, `This location is read-only`, `Access was revoked`) and the actions unlock for another attempt.
- **Single rename (from long-press menu or selection More with 1 item):** dialog `Rename` with field prefilled stem `invoice_2026-03` and extension `.pdf` shown as locked suffix outside editable field (keeps extension; optional `Include extension` switch off by default), helper `in Download / invoices`; validation as user types: empty (`Enter a name`), invalid characters `/ \ : * ? " < > |` (`Names can't include / \ : * ? " < > |`), duplicate (`“march.pdf” already exists in this folder` with `Keep both` suggestion? For rename duplicate error: `A file or folder named “march.pdf” already exists.`), trailing/leading spaces trimmed; `Rename` disabled until changed and valid. Apply: in-button progress; success snackbar `Renamed to “invoice_2026-03_final.pdf”` [UNDO]; failure inline error keeping dialog open. Full rename rules are detailed in Screen 08 (bulk rename) and shared validation helper.

## Sort & view defaults (see Screen 05 for the sheet/menu)

Default sort: Name ascending, folders first on. Default view: List on phones; Grid on tablets? Keep List everywhere unless user selects Grid in Settings (predictable); Home has no view toggle. Sort and view choices apply per tab session; defaults come from Settings.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Listing as wireframed; hairline dividers; FAB present; snackbar absent unless an undoable action just completed. |
| Pressed | Row `statePressed` full-row layer 120 ms; FAB `accentPressed`; breadcrumb segment/Tab/Breadcrumb pressed layer; icon buttons 40 dp rounded `statePressed`. |
| Focused | 2 dp inset `focusRing` on rows; 2 dp `focusRing` on app bar icons, tabs, breadcrumb segments, FAB; focus enters list at first row after toolbar controls; arrow keys/DPad move rows; Enter opens/toggles. |
| Selected | Selection mode (Screen 05): selection bar replaces top app bar, selected rows use `selectionFill` + 3 dp `selectionBar` + checked checkbox; FAB hidden. |
| Disabled | Read-only location (e.g., SAF grant without write permission): row taps still open/preview, but mutating actions (New folder FAB, Rename, Delete, Move here) are disabled or hidden; inline read-only banner `This location is read-only` (info glyph, `accentSubtle`) with `Dismiss` 48 dp. Disabled control text `disabledContent`. |
| Loading (initial/open) | 8 row skeletons (glyph square, name bar, meta bar) below top bar; no blocking overlay; breadcrumb updates optimistically; FAB disabled until listing starts? Keep FAB enabled (new folder at target works even while listing) unless location read-only; TalkBack announces `Loading invoices`. |
| Loading (metadata) | Names appear from first `ListingBatch`; size/date show 10 dp skeleton bars until `ListingMetadata` arrives; rows already tappable. |
| Loading (thumbnail) | List rows use type glyphs, no thumbnail decoding in list; grid covers thumbnails. |
| Empty | After `ListingDone` with zero entries: Empty state (Screen 14): geometric open-folder illustration, `This folder is empty` / `Copy files here or create a new folder.` / `New folder` filled button. FAB remains or is replaced by the empty-state button? Keep empty-state primary button and hide duplicate FAB to avoid two identical actions. |
| Error | `ListingError` replaces list: inline error state with `error-circle` glyph, title `Couldn't open this folder`, body mapped from `FsError` (`PermissionDenied` → Screen 01 revoked card; `NotFound` → `Folder not found. It may have been moved or deleted.` + `Go to Internal storage`; `Io` → `The storage may be busy or disconnected.` + `Retry`; `OutOfSpace` n/a for listing), buttons `Retry` (filled) and `Go to Internal storage` (text). Top bar still allows back/places. Partial listing error: rows already shown stay, error banner at top of list with `Retry` (does not wipe visible entries). |
| Permission revoked | `FsError::PermissionDenied` or platform revocation event → rows freeze read-only and an inline `permission-card` Revoked variant appears at the top of the list (`Access revoked` / `Grant access` / `Choose another folder`); mutating actions are disabled; attempting to open an item goes through the engine and keeps the card visible on error. |
| Scanning / progressive | Batches fill list progressively; a 4 dp indeterminate line appears under the tab strip only if initial names take > 150 ms; disappears on first batch. No animated items in scroll. |
| Low storage | Creating folder fails with `OutOfSpace`: dialog error `Not enough storage` / `Free up space, then try again.` with `error-circle`. |
| Offline | Not applicable to local folders; archive/SAF remote providers show their own error. Wave-3 network locations will use an offline banner + disabled actions. |

## Copy strings

- Folder titles: `invoices`, `Download`, `Internal storage`, `2026-03`, `backups`; count meta `24 items · 12 Mar 2026`; folder meta `Folder · 14 Mar 2026`.
- File rows: `invoice_2026-01.pdf` · `1.2 MB` · `14 Mar 2026`; `invoice_summary.xlsx` · `82 KB`; `notes_march.txt` · `4 KB`; `Quarterly_Report_Q1_2026.pdf` → truncated `Quarterly_Rep…Q1_2026.pdf`.
- Empty: `This folder is empty` / `Copy files here or create a new folder.` / `New folder`.
- Error: `Couldn't open this folder` / `The storage may be busy or disconnected.` / `Retry`; `Folder not found` / `It may have been moved or deleted.` / `Go to Internal storage`.
- Snackbars: `Moved 2 items to Trash` [UNDO]; `Created “New folder”`; `Renamed to “invoice_2026-03_final.pdf”` [UNDO]; error snackbar (e.g., delete failed) `Couldn't move 1 item to Trash` + `Details`.
- New folder dialog: `New folder` / `Created in Download / invoices` / `Cancel` / `Create`; errors `A file or folder named “New folder” already exists.`, `Couldn't create folder` / `Not enough storage` / `Free up space, then try again.`
- Rename dialog: `Rename` / `Name` / `in Download / invoices` / `Cancel` / `Rename`; helpers `Enter a name`, `Names can't include / \ : * ? " < > |`, `A file or folder named “march.pdf” already exists.`
- Read-only banner: `This location is read-only` / `You can browse and preview files here, but changes aren't allowed.` / `Dismiss`.
- TalkBack row: `invoice_2026-01.pdf, PDF document, 1.2 megabytes, modified 14 March 2026. Double tap to preview.` Folder: `march, folder, 24 items, modified 12 March 2026. Double tap to open.` Truncated names always read in full.
- FAB: `New folder`; breadcrumb current: `invoices, current folder`; tabs: `invoices, tab 1 of 2, selected`.

## Accessibility

- One focusable row node; trailing columns are part of the row label (no separate tab stops). Checkbox in selection mode is part of the row toggle target; TalkBack treats the row as checkable.
- Live announcements: on listing start `Loading invoices`; on first batch `invoices, 24 items` when complete or `Loading, 24 items so far`; snackbar action announced as live region; error state title focused when it replaces list.
- Reading order: app bar actions → tab strip (if shown) → breadcrumb? Breadcrumb is inside app bar before search; order: places, breadcrumb segments, search, more, tab strip, list, FAB, snackbar. Snackbar is reachable after FAB and dismisses with swipe; its `UNDO` is 48 dp.
- Keyboard: Tab/Shift-Tab across bars; Enter opens; Space toggles selection in selection mode; Ctrl+A selects all in selection mode (verify toolkit WP-9).
- Font scaling 200%: compact rows grow to fit; name wraps to 2 lines when font scale > 1.3x; meta remains one or two lines; FAB icon unchanged; top app bar title/breadcrumb ellipsize; dialogs stack actions vertically and scroll.
- Contrast: all text pairs verified in `design/tokens.json` (`onSurfaceMuted` on `surface` 7.60:1 light, 8.38:1 dark); selection uses check + bar + fill, not colour alone; focus ring 5.66+ light / 8.64+ dark.

## RTL behaviour

- Entire layout mirrors: places icon at inline start (right), breadcrumb flows right-to-left with separators mirrored, search/more swap sides (search nearer center), breadcrumb strip auto-scrolls to inline end (left) to show current folder; overflow `…` and collapsed path menu mirror.
- Tabs scroll RTL; active tab 3 dp bar remains at bottom; close button moves to inline end (left) of each tab; new-tab button sticks at inline end (left).
- Rows mirror: glyph/checkbox slot at inline start (right), text right-aligned; selected 3 dp bar moves to inline start (right edge). Size/Modified columns stay numeric LTR, aligned inline end (left in RTL) with `direction: ltr` isolated cells.
- Middle-ellipsis of stem works with RTL names; file extensions stay at logical end of the name and remain LTR-isolated. Truncated breadcrumb segments end-ellipsis; numeric dates `14 Mar 2026` stay LTR-isolated.
- FAB sits bottom inline-end (bottom-left in RTL); snackbar action sits inline end.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| places / search / more icon buttons | 48 × 48 dp (40 dp visual) | PASS |
| Breadcrumb segments / `…` overflow | 48 dp height / 48 × 48 dp | PASS |
| Tab item / close / new tab | 48 dp height / 48 × 48 / 48 × 48 | PASS |
| List row | 56 dp min height, full width | PASS |
| Checkbox (selection mode) | 48 × 48 dp slot | PASS |
| FAB | 56 × 56 dp | PASS |
| Snackbar action `UNDO` | 48 dp tall | PASS |
| Dialog inputs/buttons (`Cancel`, `Create`, `Rename`) | 48 dp tall | PASS |
| Empty/error state actions | 48 dp tall buttons | PASS |
| Read-only banner `Dismiss` | 48 dp tall text button | PASS |
