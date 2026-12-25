# Screen 07 — Operations: copy, move, delete, conflict, progress, undo, Trash

**Surfaces:** destination picker, copy/move destination selection, delete confirmation, conflict dialog, progress sheet / minimised job bar, undo snackbar, Trash screen (restore / delete permanently / empty trash), restore conflict.
**Entry:** selection bar actions, long-press menu, Trash shortcut on Home, Ferry saves (same progress UI). **Tokens:** `surfaceRaised`, `surface`, `surfaceInverse`, `onSurface`, `onSurfaceMuted`, `onSurfaceInverse`, `actionInverse`, `accent`, `onAccent`, `accentPressed`, `accentSubtle`, `accentText`, `onAccentSubtle`, `signature`, `selectionFill`, `selectionBar`, `danger`, `onDanger`, `dangerPressed`, `dangerText`, `dangerSubtle`, `onDangerSubtle`, `warningSubtle`, `warningText`, `success`, `onSuccess`, `successText`, `successSubtle`, `onSuccessSubtle`, `outline`, `outlineStrong`, `focusRing`, `scrim`, `skeletonBase`, `radius.sm/md/lg (8/12/16)`, `elevation 1/3`, `motion press 120`, `sheetEnter 220`, `dialogEnter 160`, `snackbar 180`, `progress updates <= 10/s`.

## A. Destination picker (after tapping `Copy` or `Move`)

Full-screen sheet / screen with its own top app bar: `×` close 48 dp, title `Copy 3 items` or `Move 3 items` (titleMedium), trailing `New folder` icon button 48 dp (creates folder at current destination; disabled/hidden in read-only).
Body: source summary banner (glyph + `3 items · 1.4 GB` when sizes known; `3 items` otherwise) and breadcrumb path bar (48 dp) + folder list (rows 56 dp; folders only; files hidden) at the current destination. Root shortcuts section (when at root): `Other pane` (dual pane only), `Internal storage`, `SD card`, recent destinations (up to 3). Bottom action bar (56 dp, `surfaceRaised`, top divider): `Copy here` / `Move here` filled button 48 dp full-width with 16 dp margins (disabled when destination is the source folder or a descendant for move/copy-into-self? For copy, copying a folder into itself must be blocked; for move also into itself). Inline warning when destination equals source: `Items are already in this folder.` (move disabled; copy allowed with conflict/rename? Copy into same folder allowed → conflicts with same names → Keep both default? Spec: allow copy into same folder; conflict dialog appears with default `Keep both`; Move is disabled with `Items are already in this folder.`). Loading destination listing uses skeletons; error inline; permission revoked → Revoked card; low storage warning banner when target volume free space (if available) is below total size (only when sizes known).

States: default; pressed/focused rows/buttons; disabled `Move here` when invalid destination with helper text above button; loading skeletons while destination lists; empty destination folder `This folder is empty` inline compact (`Copy here` still enabled); error `Couldn't open this folder` + `Retry`; permission revoked card.

## B. Delete confirmation

- **Trash flow:** dialog title `Move 3 items to Trash?`; body lists up to 3 names + `and 9 more` and line `Items in Trash are kept for 30 days.` Actions: `Cancel` (text) / `Move to Trash` (filled danger? destructive but reversible; use filled `danger` for strong signal or tonal? Spec: reverse-able trash uses **tonal accent**? Anti-slop: keep one danger style. Use `danger` filled for permanent delete, and for Move to Trash use filled `accent`? Material convention: move-to-trash is a normal destructive-ish action; choose **filled accent** for `Move to Trash` in trash-capable locations, and **filled danger** for `Delete permanently`. This distinguishes reversible from irreversible, not colour alone because labels differ.)
- **Permanent delete flow** (trash unavailable — e.g., SAF provider without trash support, or inside Trash): dialog title `Delete 2 items permanently?`; body names + `This can't be undone.`; `Cancel` / `Delete permanently` (filled danger). Confirm button shows in-button progress `Deleting…`; failure error inline (`Couldn't delete 1 item` + reason `Permission denied` / `Storage is read-only`) with `Retry` for remaining.
- **Empty Trash:** dialog `Empty Trash?` / `8 items will be deleted permanently. This can't be undone.` / `Cancel` / `Empty Trash` (filled danger).

## C. Conflict dialog (copy, move, extract, restore)

Reuses `components.md §15` conflict row.

```
┌────────────────────────────────────────┐
│ Replace existing file?                 │ headlineSmall
│ “invoice_2026-03.pdf” already exists   │ bodyMedium muted
│ in Download / invoices.                │
│ ┌────────────────────────────────────┐ │
│ │ [glyph] invoice_2026-03.pdf        │ │
│ │ Existing · 1.2 MB · 12 Mar 2026,   │ │
│ │            09:14                   │ │
│ │ Incoming · 1.4 MB · 14 Mar 2026,   │ │
│ │            14:22                   │ │
│ │ ( ) Replace existing               │ │ radio 48
│ │     The existing file will be      │ │
│ │     overwritten.                   │ │
│ │ (•) Keep both                      │ │ default safe
│ │     Saved as “invoice_2026-03 (2)  │ │
│ │     .pdf”                          │ │
│ │ ( ) Skip this file                 │ │
│ └────────────────────────────────────┘ │
│ [ ] Apply to all 6 remaining conflicts │ checkbox 48
│                        Cancel   Apply  │ buttons 48
└────────────────────────────────────────┘
```

- Default choice: `Skip this file` (safe) or `Keep both`? Brief says conflict dialog (replace/skip/keep both/apply to all). Safe default `Skip this file`; preview for Keep both shows computed name. Keep both preview line only when selected. `Apply` button label reflects choice: `Skip`, `Keep both`, `Replace`, or generic `Apply`; destructive replace-only uses danger text? Keep filled `accent` unless selection is Replace → filled `danger`? Simpler: `Apply` uses filled `accent`; replace option has warning glyph + danger-toned label? Our `dangerText` for Replace existing label with warning-triangle to signal destructiveness. Keep `Apply` accent.
- `Apply to all` applies the chosen action to all remaining conflicts (progress sheet then shows no further dialogs for that job). Checkbox 48 dp row.
- Batch mode: when multiple conflicts and `Apply to all` unchecked, dialog repeats with title `Replace existing file? (2 of 7)`? Use subline `Conflict 2 of 7` above file name; yes.
- States: default; pressed/focused radio/checkbox/buttons; disabled `Apply` while applying? shows in-button `Applying…`; loading: thumbnail/glyph only (no async needed); error inline below choices `Couldn't replace the file. It may be open in another app.` + buttons `Skip` / `Cancel`? Keep `Cancel` and `Retry`; permission revoked: rest of job pauses and permission card replaces dialog; conflict job keeps completed items.
- Copy into same folder: conflict existing/incoming are same file; title `File already exists`; Keep both default preselected (because Skip would skip all same-folder copies); explain `Copying into the same folder creates a copy with a new name.`

## D. Progress sheet and minimised job bar

```
┌──────────────────────────────────────────┐
│                 ────                     │ handle
│ Moving 3 items                           │ titleMedium
│ [██████████████░░░░░░░░░░░░░░░░░░]  46%  │ 4 dp bar + tabular %
│ Copying IMG_20260314_142233.jpg · 2 of 3 │ bodyMedium muted, truncated
│ 412 MB of 906 MB · 24.8 MB/s · 20 s left │ bodySmall muted tabular
│                                          │
│ [ Pause ]  [ Cancel ]                    │ two buttons 48
└──────────────────────────────────────────┘
```

- Title: `Moving 3 items`, `Copying 3 items`, `Moving 3 items to Trash`, `Deleting 2 items`, `Extracting project-assets.zip`, `Receiving 12 files from Pixel 8`. Status line includes current file name (stem middle-ellipsis preserving extension), item index. Metrics: bytes done/total, speed, remaining time — each shown only when the engine reports it; never estimated by UI. `Pause`/`Resume` appears only if the job reports pausable (copy/move/delete jobs per `rfa-ops`; **verify** WP-4 contract/event support; if unsupported, omit Pause rather than fake it). `Cancel` always present.
- Cancel confirmation (only when work already done): dialog `Stop moving?` / `1 item already copied will be kept. A partially written file will be removed.` / `Keep moving` (text) / `Stop` (filled danger). For first-item cancel with no completed work, cancel directly without dialog? Keep dialog always for consistency? Spec: confirm only if completed items > 0 or progress > 0; otherwise cancel immediately.
- Minimised job bar: 48 dp row docked above bottom inset and above bottom bars: top 4 dp progress track, glyph (moving/copying/archive/ferry), `Moving 3 items · 46%` (tabular), tap expands sheet, trailing `Cancel` 48 dp icon button (confirmation as above). Shown when user swipes down/dismisses an active non-modal job sheet; job continues under foreground service (WP-8) and journal (WP-4).
- Completion: progress reaches 100%, bar turns `success`, title `Moved 3 items`; sheet shows `Done` + `Open folder` (if destination) and auto-collapses to snackbar? Snackbar `Moved 3 items` [UNDO] for undoable ops; failures keep sheet open.
- Error: title stays, bar `danger`, headline `Moving stopped` / reason (`Not enough storage on SD card`, `Access was revoked`, `A file is open in another app`, `Connection lost` for Ferry) + completed count `2 of 3 items completed.` Actions: `Retry remaining` (filled) when resumable, `Close` (text). Cancelled: `Cancelled` / `1 item was copied before stopping.` / `Close`.
- Permission revoked: job pauses; sheet shows Revoked card copy + `Grant access` / `Stop job`; completed items remain.
- Low storage: if free space is knowable and < remaining bytes, warning banner appears before start in destination picker (`Not enough free space on SD card. Free up space or choose another folder.` primary disabled? Allow attempt? Spec: block start when platform reports insufficient space, with `Choose another folder`); if failure happens mid-job (`OutOfSpace`), error state above.

## E. Undo snackbar

- After `Move to Trash`: `Moved 3 items to Trash` [UNDO] (8 s). After move: `Moved 3 items to Download / invoices`? Space tight on phone; use `Moved 3 items to invoices` [UNDO]. After rename/bulk rename: `Renamed 3 items` [UNDO]. Undo goes through `Restore`/journal; if undo fails: snackbar error `Couldn't undo. The file may have moved.` + `Details`.
- Tapping UNDO applies immediately; announce `Moved 3 items back to Download / invoices` (or `Undo complete`), snackbar updates briefly `Restored 3 items`; if destination now conflicts, show conflict dialog with restored files as incoming.
- Repeated undo of one action only; no redo UI in v1.

## F. Trash screen

```
┌──────────────────────────────────────────┐
│ [back] Trash                  [more]      │ 56 app bar
│──────────────────────────────────────────│
│ [info] Items are kept for 30 days, then   │ info banner 48, accentSubtle
│        deleted. You can restore them.     │
│ [glyph] notes_draft.txt                   │ row 56
│         Deleted today · Download          │ meta muted
│ [glyph] old_invoice.pdf                   │
│         Deleted 12 Mar 2026 · invoices    │
│ [glyph] Screenshot_20260310.png           │
│         Deleted 10 Mar 2026 · Pictures    │
│ ...                                       │
└──────────────────────────────────────────┘
```

- App bar: `back` 48, title `Trash`, `more` 48 (menu: `Empty Trash` danger row, `Restore all`? restore all can be a text action at top of list? Keep selection: long-press enters selection mode with Restore / Delete permanently actions; `Select all` in More; app bar `Empty Trash` disabled (omitted) when Trash empty).
- Info banner: accentSubtle with info glyph, 48 dp min height, `Items are kept for 30 days, then deleted. You can restore them.` (retention policy from rfa-ops settings; verify value configurable; sample 30 days). No fake deleted dates.
- Row meta: `Deleted today · Download` / `Deleted 12 Mar 2026 · invoices`; original location included. Folders show `Folder · Deleted …`.
- Long-press menu: `Restore`, `Delete permanently`. Selection bar: close, `2 selected`, actions `Restore` (filled? icon restore on bar), `Delete permanently` (dangerText trash icon), More (`Select all`, `Clear selection`).
- Restore destination: original location; if the original volume/folder no longer exists → error dialog `Couldn't restore “notes_draft.txt”` / `The original folder no longer exists.` / `Choose another folder` / `Cancel`; if name conflict → conflict dialog with this item as incoming and `Keep both` default; restored rows disappear from Trash and snackbar `Restored 2 items` (no undo for restore? Could move back to Trash; keep snackbar plain 4 s).
- Deletion permanent confirmation per §B.

### Trash states

| State | Behaviour |
| --- | --- |
| Default | Rows as wireframed; info banner; app bar `more` available. |
| Pressed / Focused / Selected | Rows `statePressed`; focus rings; selection mode as described. |
| Disabled | Trash not supported on this location/backend: Home row `Trash` disabled with subtitle `Not available for this folder type`? Trash is app-level; if backend has no trash for a source, delete confirmation falls back to permanent delete (never silently discards). In Trash screen, no disabled rows. |
| Loading | 6 row skeletons while journal/index loads. |
| Empty | Geometric trash-bin illustration; `Trash is empty` / `Items you delete appear here for 30 days.`; no banner (hide info banner when empty) and no `Empty Trash` action. |
| Error | `Couldn't load Trash` / `The trash folder may be unavailable.` / `Retry`; restore failure dialog as above; empty-trash partial failure `2 items couldn't be deleted` + `Retry remaining` / `Close`. |
| Permission revoked | Revoked permission card at top; rows read-only (no restore/delete) until access is granted; actions disabled. |
| Low storage | Trash does not need extra space for deleting; banner not applicable. Restoring fails with `Not enough storage` inline dialog if destination full. |
| Offline / scanning | Trash is local; scanning not applicable. |

## Copy strings

- Picker: `Copy 3 items` / `Move 3 items`; `Copy here` / `Move here`; `Items are already in this folder.`; `New folder`; `Other pane` / `SD card / backups`; `Not enough free space on SD card. Free up space or choose another folder.`
- Delete: `Move 3 items to Trash?` / `“invoice_2026-03.pdf”, “notes_march.txt” and 1 more` / `Items in Trash are kept for 30 days.` / `Cancel` / `Move to Trash`; permanent: `Delete 2 items permanently?` / `This can't be undone.` / `Delete permanently`.
- Conflict: `Replace existing file?` / `File already exists` / `“invoice_2026-03.pdf” already exists in Download / invoices.` / `Existing` / `Incoming` / `Replace existing` / `The existing file will be overwritten.` / `Keep both` / `Saved as “invoice_2026-03 (2).pdf”` / `Skip this file` / `Apply to all 6 remaining conflicts` / `Cancel` / `Apply`; batch `Conflict 2 of 7`.
- Progress: `Moving 3 items` / `Copying IMG_20260314_142233.jpg · 2 of 3` / `412 MB of 906 MB · 24.8 MB/s · 20 s left` / `Pause` / `Resume` / `Cancel`; cancel dialog `Stop moving?` / `1 item already copied will be kept. A partially written file will be removed.` / `Keep moving` / `Stop`; done `Moved 3 items` / `Done` / `Open folder`.
- Errors: `Moving stopped` / `Not enough storage on SD card` / `2 of 3 items completed.` / `Retry remaining` / `Close`; `Access was revoked` / `Grant access` / `Stop job`.
- Snackbars: `Moved 3 items to Trash` [UNDO]; `Moved 3 items to invoices` [UNDO]; `Renamed 3 items` [UNDO]; `Couldn't undo. The file may have moved.` / `Details`; `Restored 2 items`.
- Trash: `Trash`; banner `Items are kept for 30 days, then deleted. You can restore them.`; rows `notes_draft.txt` / `Deleted today · Download`; `old_invoice.pdf` / `Deleted 12 Mar 2026 · invoices`; `Restore` / `Delete permanently` / `Empty Trash`; dialogs `Empty Trash?` / `8 items will be deleted permanently. This can't be undone.` / `Empty Trash`; `Trash is empty` / `Items you delete appear here for 30 days.`
- TalkBack: row `notes_draft.txt, text file, deleted today, originally in Download. Double tap to preview.`; job bar `Moving 3 items, 46 percent. Double tap to expand.`; live region announces job progress every 10% or phase change (not every 100 ms update).

## Accessibility

- Progress sheet/job bar are live regions (`aria-live="polite"`) announcing phase/percent in steps (e.g., `Copying, 46 percent, 2 of 3 items`); avoid announcing speed changes continuously. Job bar has a 48 dp cancel button labelled `Cancel move` / `Cancel copy`.
- Trash rows one focusable node; selection bar as Screen 05. Confirmation dialogs focus the safe action (`Cancel` / `Keep moving`); focus trapped; back cancels unless applying.
- Conflict choices are radio rows with 48 dp height; `Apply to all` checkbox label includes remaining count; `Existing`/`Incoming` metadata is read as pairs (`Existing: 1.2 megabytes, 12 March 2026, 09:14`).
- Error states pair `error-circle` glyph + `dangerText` headline + body + recovery button; never colour-only. Progress has percentage text + bar; cancelled/completed read by TalkBack.
- Font scaling 200%: dialogs scroll internally and stack actions vertically when < 296 dp effective width; progress metrics wrap to 2 lines; snackbar grows to 2 lines (min-height 48) and stays above insets.
- Reduced motion: dialog/sheet/snackbar instant; determinate progress updates width directly without tween; indeterminate becomes static with numeric text when available.

## RTL behaviour

- Destination picker rows/breadcrumb mirror; `Copy here`/`Move here` full-width button text centred; back/close icons mirror appropriately (close is symmetric).
- Conflict dialog: glyph at inline start; labels/values right-aligned; radio rows mirror; `Existing`/`Incoming` strings and dates LTR-isolated; computed filename in quotes bidi-isolated; action row `Cancel` before `Apply` in reading order (i.e., `Apply` at inline end).
- Progress sheet: handle centred; bar fills from inline start to end (right-to-left in RTL), percentage and metrics stay LTR-isolated tabular; `Pause`/`Cancel` order mirrors; job bar cancel icon at inline end (left).
- Trash rows: glyph at inline start (right), meta right-aligned; `Deleted 12 Mar 2026 · invoices` date and folder name bidi-isolated as needed.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Destination picker back/close, New folder, rows, `Copy here`/`Move here` | 48 × 48 dp icons; 56 dp rows; 48 dp button | PASS |
| Dialog choice / cancel / confirm actions | 48 dp tall, min 88 dp wide | PASS |
| Conflict radio rows / Apply-to-all row | 48 dp each | PASS |
| Cancel-confirm buttons | 48 dp tall | PASS |
| Progress sheet Pause/Resume / Cancel / Done / Open folder / Retry remaining | 48 dp tall | PASS |
| Minimised job bar cancel / expand | 48 dp tall row; cancel 48 × 48 dp | PASS |
| Snackbar `UNDO` / `Details` | 48 dp tall | PASS |
| Trash range selection rows, close/restore/delete/More actions, menu rows, Empty Trash | 56 dp rows; 48 × 48 icons; 48 dp menu rows | PASS |
| Trash info banner (non-interactive) | n/a | n/a |
