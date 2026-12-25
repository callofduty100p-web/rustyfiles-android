# Screen 05 — Selection mode, action bar, long-press menu, sort & view

**Purpose:** covers selection state, the contextual action bar, long-press context menu (bottom sheet / wide popover), the More actions sheet, and the Sort & view sheet shared by list and grid.
**Entry:** long-press any row/tile; tap checkbox in selection mode; app bar `more` → Sort & view; overflow `…` in breadcrumb → path menu. **Tokens:** `surfaceRaised`, `surface`, `surfaceInverse`, `onSurface`, `onSurfaceMuted`, `onSurfaceInverse`, `accent`, `onAccent`, `accentPressed`, `accentText`, `accentSubtle`, `accentSubtlePressed`, `onAccentSubtle`, `signature`, `selectionFill`, `selectionBar`, `outline`, `outlineStrong`, `focusRing`, `danger`, `dangerText`, `onDanger`, `scrim`, `radius.md (12)`, `radius.sm (8)`, `elevation 3`, `motion press 120`, `selection 140`, `sheetEnter 220`, `exit 120`, type `titleMedium/titleLarge/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`.

## Layout wireframe — selection mode (phone 360 × 640, list view)

```
┌──────────────────────────────────────────┐
│ status bar inset                         │
│ [×] 3 selected     [copy][move][trash][⋮]│ selection bar 56, surfaceRaised
│──────────────────────────────────────────│ divider; selectionBar 3 dp at row start
│▌[✓] march                                │ selected row: fill selectionFill
│▌    24 items · 12 Mar 2026               │
│ [ ] paid                                 │ unselected
│     Folder · 14 Mar 2026                 │
│▌[✓] invoice_2026-01.pdf                  │ selected
│▌    14 Mar 2026 · 1.2 MB                 │
│ [ ] invoice_2026-02.pdf                  │
│     14 Mar 2026 · 1.4 MB                 │
│▌[✓] invoice_2026-03.pdf                  │ selected
│▌    12 Mar 2026 · 1.2 MB                 │
│ ...                                      │
└──────────────────────────────────────────┘
```

Selection bar replaces the top app bar (56 dp, `surfaceRaised`, 1 dp bottom `outline`, elevation 1). `×` = `Clear selection` (48 dp). Count `titleMedium` updates live. Actions on compact width: `Copy`, `Move`, `Move to Trash` (icon `dangerText` on the bar because destructive), `More actions` (48 dp each). Pane width >= 600 dp may show labels beside icons (text+icon buttons, still 48 dp tall). Long-press on a row enters selection mode with that row selected; further long-presses do nothing special (tap toggles); tapping a row toggles it. Tapping back exits selection mode (clears selection).

### More actions sheet (from selection bar)

Modal bottom sheet (Screen-wide) with drag handle, title `Actions`:
- `Rename` (only when exactly 1 item selected; opens single rename dialog; for 2+ items opens Bulk rename screen — Screen 08) — glyph `rename`, 56 dp row.
- `Select all` (glyph `select-all`) / `Clear selection` (glyph `close`).
- `Details` (when exactly 1 selected; shows a details sheet with name, location, type, size, modified, created from `Meta`, read-only; glyph `info`).
- Destructive items are not duplicated here; `Move to Trash` stays on the bar.

### Long-press context menu (mouse, stylus, keyboard)

On Android, long-press enters selection mode immediately (with that item checked) and does **not** open a menu on the same gesture; the user can then tap `More actions` for the full action sheet. For mouse/stylus/keyboard (`Context menu` key, right-click, or long-press with mouse), open the context menu sheet directly without entering selection mode:

```
┌──────────────────────────────────────────┐
│                 ────                     │ handle 32×4
│ [glyph] invoice_2026-01.pdf              │ 64 dp file header
│         1.2 MB · 14 Mar 2026, 14:22      │ bodySmall muted tabular
│──────────────────────────────────────────│
│ [eye]     Preview                    56dp│
│ [copy]    Copy                       56dp│
│ [move]    Move                       56dp│
│ [rename]  Rename                     56dp│
│ [trash]   Move to Trash              56dp│ dangerText
└──────────────────────────────────────────┘
```

Read-only locations omit or disable mutating rows (`Copy` may still copy out; `Move`, `Rename`, `Move to Trash` disabled with `disabledContent` and summary? menu rows don't take summaries; omit them when unavailable and show read-only banner behind, or disable with TalkBack `disabled`). Archive entries (read-only) show `Preview` and `Extract…` instead. Multi-selection doesn't show this sheet; selection bar handles it. On pane width >= 480 dp the same items may appear as an anchored popover menu 280 dp wide, elevation 3, radius 12, rows 48 dp, anchored below the pressed item's inline-end corner.

## Sort & view sheet (phone bottom sheet; wide pane popover 280 dp)

```
┌──────────────────────────────────────────┐
│                 ────                     │
│ Sort & view                              │ titleMedium 16/24 500
│                                          │
│ Sort by                                  │ labelMedium muted
│ (•) Name                                 │ radio row 48, checked dot accentText
│ ( ) Modified                             │
│ ( ) Size                                 │
│ ( ) Type                                 │
│ [x] Folders first                        │ checkbox row 48 (checked default)
│     [ Ascending | Descending ]           │ segmented 48, radio semantics
│──────────────────────────────────────────│
│ View                                     │ labelMedium muted
│     [ List | Grid ]                      │ segmented 48, selected accentSubtle
│ [ ] Show hidden files                    │ switch row 48; reflects Settings
│                                          │
│ [ Done ]                                 │ tonal button 48, full width?
└──────────────────────────────────────────┘
```

- Each option applies immediately to the active tab (or to Settings default when opened from Settings); the sheet stays open so users can compare; `Done` closes (48 dp tonal button). Because options are radio/segmented/checkbox, state is never colour-only: radio dot + 500 label, check glyph in segmented option, switch thumb position.
- Changing sort keeps selection; changing view keeps selection and resets scroll anchor to top (announce `Sorted by Name, ascending` / `Grid view, 24 items`).
- `Show hidden files` writes the global setting (same as Settings) and refreshes the listing through the engine; confirmation not required.
- Hidden files are shown as normal rows (no extra glyph clutter) when the toggle is on; they are simply included in listing and sorting.

### Path menu (breadcrumb `…` overflow)

Bottom sheet (or 280 dp popover on wide) titled `Folder path`, listing each ancestor as a 48 dp row with folder glyph + name; current folder row has check glyph and `500` weight (`Selected`). Tap jumps. Long paths scroll inside sheet.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Selection bar hidden; sheet closed; sort summary only visible inside Sort & view. |
| Pressed | Selection bar icons 120 ms `statePressed`; sheet rows `statePressed`; destructive row pressed uses `dangerSubtle`. |
| Focused | 2 dp `focusRing` on selection bar actions, sheet rows (inset), radio rows, segmented options, switches, `Done`; focus trapped in modal sheet, returns to invoking control on close. |
| Selected | Rows/tiles selected per Screen 03/04; radio/segmented/checkbox states as above with non-colour cues. |
| Disabled | Actions unavailable in current location (e.g., Rename/Move/Trash in read-only archive/SAF) are omitted from the selection bar or shown disabled in sheets with `disabledContent`; `Trash` icon on selection bar is still enabled only when at least one selected item is trashable (backend-capable); if none, `trash` icon hidden/disabled. `Copy`/`Move` remain available where supported. |
| Loading | Applying a sort/view change: list keeps existing rows until re-sort; 4 dp indeterminate line under bar if > 150 ms; `Done` never blocks. Selection actions that start jobs show in-button progress on the initiating button/row then switch to progress sheet/job bar. |
| Empty | Selection cannot be active with zero items; if items disappear (listing refresh/delete), selection is pruned and mode exits to the top app bar when count reaches 0 (140 ms crossfade). |
| Error | If a selection action fails immediately (e.g., move target read-only), show snackbar error `Couldn't move 3 items` / `Details` and keep selection; sheets show inline `dangerText` row? Sheets have no forms except rename trigger; errors surface via snackbar/dialog. |
| Permission revoked | Selection exits, mutating actions disappear, Revoked card shown; sort/view stays usable. |
| Scanning | Sort & view sheet remains usable while listing is in flight; changes apply to batches as they arrive; no motion on rows. |

## Copy strings

- Selection bar: `3 selected`, `1 selected`; TalkBack `Clear selection`, `Copy 3 items`, `Move 3 items`, `Move 3 items to Trash`, `More actions`.
- More sheet: `Actions` / `Rename` / `Select all` / `Clear selection` / `Details`; Details sheet: `Details` / `Name` / `Location` / `Type` / `Size` / `Modified` / `Created` / `Close`.
- Context sheet header: `invoice_2026-01.pdf` / `1.2 MB · 14 Mar 2026, 14:22`; actions `Preview`, `Copy`, `Move`, `Rename`, `Move to Trash`.
- Sort & view: `Sort & view` / `Sort by` / `Name` / `Modified` / `Size` / `Type` / `Folders first` / `Ascending` / `Descending` / `View` / `List` / `Grid` / `Show hidden files` / `Done`.
- Path menu: `Folder path`; rows `Internal storage`, `Download`, `invoices` (current).
- Announcements: `Sorted by Size, descending`; `Grid view, 24 items`; `3 items selected`; `Selection cleared`.
- Disabled TalkBack example: `Move to Trash, unavailable in a read-only location`.

## Accessibility

- Selection bar announced on entry: `3 items selected. Copy, Move, Move to Trash, More actions.` Use `aria-live="polite"` for the count; do not re-announce on every tap if count unchanged.
- Sheets are modal: focus moves to sheet title on open, trapped, and returns to invoker on close; scrim tap/back dismiss; drag handle is visual only.
- Radio rows expose `checked`; segmented controls expose `checked` per option (single-select); switch exposes `checked`; destructive rows include "destructive" hint via label context (`Move to Trash`).
- Sort change announcements prevent silent reorder; at 200% font scale radio/checkbox rows grow via min-height 48 dp, segmented controls wrap? Segmented options keep min 48 dp height and grow horizontally/scroll if needed; sheet scrolls.
- Nothing animates on scroll; sheet/selection motion respects reduced motion (instant).

## RTL behaviour

- Selection bar mirrors: `×` at inline start (right), actions flow toward inline end (left); icon glyphs that imply direction (none in bar; copy/move/trash are symmetric) stay; overflow stays at inline end.
- 3 dp selected-row bar sits at inline start (right edge); checkbox slot at inline start; sheet rows have glyphs at inline start (right) and text right-aligned; destructive rows use `dangerText` text without an underline.
- Context header glyph at inline start; file name/meta right-aligned; time string `14 Mar 2026, 14:22` LTR-isolated.
- Sort & view sheet labels right-aligned; radio circles at inline start; segmented control mirrors order `List | Grid`? Keep semantic order but reading direction RTL; selected segment keeps its label. Switch thumb moves to inline end when on in RTL.
- Path menu rows mirror hierarchy indentation? Flat rows; check glyph at inline end (left in RTL) with `500` label.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Selection bar close / copy / move / trash / more | 48 × 48 dp each | PASS |
| List row / grid tile in selection mode | 56 dp row / whole tile >= 112 dp | PASS |
| Checkbox slot | 48 × 48 dp | PASS |
| More actions sheet rows | 56 dp | PASS |
| Context sheet rows | 56 dp | PASS |
| Popover menu rows (wide) | 48 dp | PASS |
| Sort & view radio / checkbox rows | 48 dp min height | PASS |
| Segmented options (Ascending/Descending, List/Grid) | 48 dp height, >= 72 dp wide | PASS |
| Sort & view switch row | 48 dp row, 52 × 32 visual track | PASS |
| `Done` button | 48 dp tall | PASS |
| Path menu rows | 48 dp min height | PASS |
| Details sheet `Close` / actions | 48 dp tall | PASS |
