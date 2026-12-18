# Screen 14 — Global states: loading, empty, error, permission, offline, scanning, low storage

**Purpose:** one cross-screen reference for shared non-happy states so every v1 surface handles them consistently. Screen-specific variants are in screens 01–13; this file defines the shared visual and copy patterns.
**Tokens:** `background`, `surface`, `surfaceRaised`, `surfaceSunken`, `surfaceInverse`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `onSurfaceInverse`, `actionInverse`, `accent`, `onAccent`, `accentText`, `accentSubtle`, `onAccentSubtle`, `signature`, `outline`, `outlineStrong`, `focusRing`, `danger`, `dangerText`, `dangerSubtle`, `onDangerSubtle`, `warningSubtle`, `warningText`, `successSubtle`, `successText`, `info` (uses accentSubtle/onAccentSubtle), `skeletonBase`, `skeletonHighlight`, `scrim`, `radius.sm/md/lg`, `elevation 3`, motion `press 120`, `stateChange 140`, `snackbar 180`, `sheetEnter 220`, `skeletonPulse 1200 (static under reduced motion)`, `indeterminate 1200 (static under reduced motion)`, type `headlineSmall/titleLarge/titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`.

## 1. Loading

### 1.1 List loading skeleton (folder open, first batch not yet arrived)

```
┌──────────────────────────────────────────┐
│ [places] Internal › Download › invoices  │ 56 (optimistic breadcrumb)
│                      [search] [more]     │
│──────────────────────────────────────────│
│ ▓▓  ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░░            │ row 56: glyph block 24, name bar 12
│     ▓▓▓▓▓▓▓▓▓▓░░░░░░                      │ meta bar 10
│ ▓▓  ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░          │
│     ▓▓▓▓▓▓▓▓▓░░░░░                        │
│ ... 8 rows total ...                      │
└──────────────────────────────────────────┘
```

- 8 skeleton rows (list) / 6 skeleton tiles (grid) fill the first viewport; rows match the real row layout (56 dp, 48 dp leading slot, 12 dp name bar 60% width, 10 dp meta bar 40% width, radius 4 dp) so swapping to real rows causes no layout jump.
- Animation: opacity pulse 0.55–0.85 over 1200 ms on `skeletonBase`↔`skeletonHighlight` **only while loading**; no animation on scroll; reduced motion → static `skeletonBase`. Skeleton has `aria-busy="true"`, TalkBack `Loading invoices`.
- Once names arrive from `ListingBatch`, rows become real immediately; size/date show static 10 dp metadata bars (no pulse) until `ListingMetadata` fills them. Never show a blocking full-screen spinner for listings.

### 1.2 Progress loading (jobs, extraction, Ferry, index build)

- Determinate 4 dp bar with numeric text (`48,210 of 61,304`, `46%`, `412 MB of 1.5 GB`); updates throttled to <= 10 per second; no layout jump (tabular numerals).
- Indeterminate 4 dp sweep 1200 ms only for short unknown waits (scanning, connecting, "Opening archive…"); reduced motion makes the track static with status text.
- Buttons show in-button progress: label swaps to `Creating…`, `Moving…`, `Rename 18 of 42`, `Opening…` with 16 dp inline ring; button keeps min 48 dp height and disabled while busy; width does not collapse.

### 1.3 Partial / progressive loading

- Listing batches append rows; a 4 dp indeterminate line appears under the tab strip only if the first batch takes > 150 ms and disappears on the first batch. Metadata bars fill in place.
- Index building shows partial search results with a progress strip; archive opening shows entries progressively if backend streams; thumbnails fade in 120 ms over a `surfaceSunken` placeholder (no movement).

## 2. Empty states

| Surface | Illustration (geometric line art) | Title | Body | Primary / secondary |
| --- | --- | --- | --- | --- |
| Empty folder (browser, archive folder) | Open folder frame + dashed insertion rectangle, `outlineStrong` + accent corner | `This folder is empty` | `Copy files here or create a new folder.` (archive folder: `This folder is empty.` only) | `New folder` (writable) / none; archive: none |
| Search — no results | Magnifier over document | `No matches for “invoices_2026”` | `Check the spelling or try a shorter name.` | `Clear search` |
| Search — empty query | Search glyph 64 dp | `Search file and folder names` | `Type a name to search. Results are grouped by folder.` | none |
| Trash empty | Trash bin with lid | `Trash is empty` | `Items you delete appear here for 30 days.` | `Back to files` (text) |
| Recent empty | Clock with file outline | `Nothing recent yet` | `Files you open or edit appear here.` | none |
| Ferry — no devices | Two device outlines + dashed signal arc | `No devices found` | `Make sure the other device is on the same Wi-Fi and has Ferry open.` | `Scan again` |
| Trusted devices empty | Two device outlines + link line | `No trusted devices yet` | `Pair from the Ferry screen to skip the code when you send files.` | `Open Ferry` |
| Archive empty | Archive box open | `This archive is empty` | `It contains no files or folders.` | none |
| Home — no volumes | Storage drive outline | `No storage available` | `Connect storage or check device storage settings.` | `Retry` |
| Text file empty (preview) | none (document area empty) | inline `This file is empty.` | — | none |

- Empty state block: max width 320 dp, centred horizontally, 24–48 dp vertical breathing room via flexible spacer (not a fixed hero); illustration 96 × 96 dp (`aria-hidden`); title `titleLarge` 20/28 500; body `bodyMedium` 14/20 `onSurfaceMuted`; actions 48 dp tall; primary button is tonal or filled per table. No emoji, no blobs, no marketing copy.
- An empty state is shown only after a load completes with zero results; during loading show skeletons; on error show error state, never a tinted empty state.

## 3. Error states

### 3.1 Full-area error (list/content cannot load)

```
┌──────────────────────────────────────────┐
│ [back] invoices                          │ 56 top bar stays usable
│──────────────────────────────────────────│
│                                          │
│          [geometric glyph 72]            │ error-circle in dangerText?
│          Couldn't open this folder       │ titleLarge 20/28 500
│          The storage may be busy or      │ bodyMedium muted
│          disconnected.                   │
│                                          │
│          [ Retry ]   Go to Internal      │ action 48 + text action
│                        storage           │
│                                          │
│          Technical details            ›  │ optional bodySmall, 48 row
└──────────────────────────────────────────┘
```

- Anatomy: glyph 72 dp (`error-circle` / `warning-triangle` / `lock` / `search` depending on error) in a 96 dp tonal badge (`dangerSubtle` + `dangerText` for errors; `warningSubtle` + `warningText` for limits/warnings; `accentSubtle` + `accentText` for informational limits) — not just a red text line; title `titleLarge`; body names cause + next step; primary recovery button 48 dp (filled or tonal) + optional secondary text button; optional `Technical details` expandable row 48 dp showing typed `FsError` debug code (e.g., `Io(5)`) in `bodySmall` — never the only message. `aria-live="assertive"` for error region? Use `role="alert"` for newly appearing full-area errors, focus the title.
- Mapping from `FsError`:

| Backend error | Title | Body | Recovery |
| --- | --- | --- | --- |
| `NotFound` (folder) | `Folder not found` | `It may have been moved or deleted.` | `Go to Internal storage` (text/filled) |
| `NotFound` (file preview) | `File not found` | `It may have been moved or deleted.` | `Back` / `Retry` |
| `PermissionDenied` | Revoked permission card variant (`Access revoked`) | `RustyFiles no longer has access to this folder. Re-grant access to continue.` | `Grant access` / `Choose another folder` |
| `Io` / storage busy | `Couldn't open this folder` | `The storage may be busy or disconnected.` | `Retry` |
| `OutOfSpace` | `Not enough storage` | `Free up space, then try again.` | `Retry` / `Cancel` |
| `ReadOnly` | `This location is read-only` (banner/card) | `You can browse and preview files here, but changes aren't allowed.` | `Dismiss` |
| `Unsupported` | `This format isn't supported` | `Try opening the file with another app.` | `Open in another app` / `Back` |
| `Cancelled` | Not an error; return to previous state silently (brief inline `Cancelled` only in job sheet) | — | — |
| `AlreadyExists` | Conflict dialog (not generic error) | `“invoice_2026-03.pdf” already exists in Download / invoices.` | Conflict choices |
| `IsADirectory` / `NotADirectory` | `Can't open that item` | `It isn't the kind of item expected here.` | `Back` / `Refresh` |
| `Other(msg)` | `Something went wrong` | `The operation didn't finish. Try again.` + optional technical details | `Retry` |

### 3.2 Inline errors (inside dialogs, sheets, rows, snackbars)

- Field error: 2 dp `danger` border + 16 dp `error-circle` glyph + `dangerText` message below field; input preserved; error described in field's accessibility label/description.
- Banner error (partial listing/job stopped): `dangerSubtle` background, 1 dp `danger` border, `onDangerSubtle` text, 24 dp `error-circle`, action at inline end (48 dp). Announced politely; not modal.
- Snackbar error: `surfaceInverse` + 3 dp `danger` inline-start accent + `error-circle` glyph + `onSurfaceInverse` text + optional `Details`; 8 s if action.
- Row/inline tile error: `error-circle` glyph + TalkBack note (`Thumbnail unavailable`), never blank.

### 3.3 Error copy rules

- Lead with what happened, then why if known, then what to do. No raw error codes as title; no blame ("You entered…"). Don't say "Oops", "Something went wrong :(", or exclamation marks.
- Sample errors: `Couldn't open this folder` / `The storage may be busy or disconnected.` / `Retry`; `Not enough space on SD card` / `Free up space and try again.` / `Retry remaining` / `Close`; `Couldn't open archive` / `The file may be damaged or in an unsupported format.` / `Retry` / `Open in another app`; `Search couldn't finish` / `The storage may be busy or disconnected.` / `Retry`.

## 4. Permission revoked / missing

See `components.md §17` permission card and Screen 01. Cross-screen rules:

| Situation | Surface treatment |
| --- | --- |
| First run, no access | Onboarding permission card (`Allow all files access` / `Choose folders instead`) |
| Home, access denied | Denied permission card above Storage; volume rows navigate to access screen instead of empty folders |
| Browser open when access revoked | List freezes read-only; stale rows remain visible; Revoked card pinned above rows; fab hidden; mutating actions disabled; `Grant access` re-opens system settings or SAF picker; `Choose another folder` opens picker |
| Search, index needs access | Permission card under field; direct walk of granted folder remains available (`Search this folder instead`) |
| Ferry, nearby permission needed | Permission card with `Allow` / `Not now`; discovery paused; active transfers paused with error + `Open settings` / `Stop` |
| Notifications permission (Ferry background) | Inline banner `Turn on notifications to accept incoming files when RustyFiles is in the background.` + `Allow notifications` |
| Read-only granted folder (write denied) | Info card/banner, not error: `This location is read-only` / `You can browse and preview files here, but changes aren't allowed.` / `Dismiss` |
| Permission revoked mid-job | Job pauses; progress sheet replaces controls with Revoked copy (`Grant access` / `Stop job`); completed items stay; journal retains undo where applicable |

- Never colour-only: lock/warning glyph + explicit text + disabled state; actions always 48 dp. Re-check on app resume (permission may change in system settings); UI updates from engine events, no UI-thread permission I/O.

## 5. Offline and network states

- **Local browsing is never blocked by lack of network.** No global offline banner on browser/Home/Search/Settings/Trash/archives/preview.
- **Ferry:** offline banner `Not connected to Wi-Fi` / `Connect to a Wi-Fi network to find nearby devices.` + `Wi-Fi settings` (48 dp); scanning stops; exposes warning glyph + text. Mid-transfer connection loss → progress sheet error `Transfer stopped` / `Connection lost. 4 of 12 files were sent.` / `Retry remaining` / `Close`.
- **Wave-3 network locations (SFTP/FTP, WP-13):** not in v1; when added, a location row shows `Offline` subtitle + `wifi-off` glyph, actions disabled, and the browser shows an inline offline banner with `Retry`; this spec is a placeholder for that wave only and is flagged as out of v1 implementation.
- **Airplane mode:** treat as offline for Ferry; local screens unaffected. No fake "sync" or cloud states.

## 6. Scanning / indexing states

- **Name index building/updating** (Settings status row, Search status strip, Home Archives subtitle): 4 dp determinate bar when counts are known, indeterminate when not; text `Building name index… 48,210 of 61,304 · Partial results` / `Updating changed folders… Showing results from the last index.`; remains usable; no blocking dialog. If permission revoked or storage full, transition to warning/error strip (`Needs access`, `Storage full · Index couldn't be saved`).
- **Listing in progress:** progressive rows; optional 4 dp indeterminate line under the tab strip if first batch > 150 ms; no full-screen spinner.
- **Archive opening:** status strip `Opening archive…` with 4 dp line; progressive entries; cancel/back always works.
- **Ferry discovery:** `Scanning for nearby devices…` with 4 dp indeterminate bar; stops when screen off or leaving Ferry screen; no perpetual animation; reduced motion static.
- **Thumbnails:** `surfaceSunken` placeholder + type glyph; no spinner per tile; decoded fade-in 120 ms.

## 7. Low storage

- **Inline warning banner** at top of Home/Settings/destination picker when platform reports low storage; `warningSubtle` background, 1 dp `warning` border, `onWarningSubtle` text, 24 dp `warning-triangle` glyph, `Dismiss` text button 48 dp: `Storage is almost full` / `Free up space to avoid failed copies.` / `Dismiss`. Banner is dismissible per session (reappears on next launch or when free space drops further if platform reports).
- **Destination picker / extract dialog:** if destination volume free space is known and smaller than required bytes, block start with inline warning + disabled primary: `Not enough free space in Download. Choose another destination.` (extract) / `Not enough free space on SD card. Free up space or choose another folder.` (copy/move). If free space is unknown, allow start and handle failure.
- **Mid-job `OutOfSpace`:** progress sheet error: `Moving stopped` / `Not enough storage on SD card` / `2 of 3 items completed.` / `Retry remaining` / `Close`; extract variant `Extraction stopped` / `Not enough storage in Download. Free up space and try again.`; index variant status `Storage full · Index couldn't be saved`; create-folder variant inline dialog error.
- **Ferry receive low space:** warning in incoming offer sheet (`Not enough free space to save all 12 files` / `Open storage settings`); mid-receive error `Not enough space on this device` / `Free up space and try again.` / `Retry remaining` / `Close`.

## 8. State coverage matrix (global)

| Surface | Loading | Empty | Error | Permission | Offline | Scanning | Low storage |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Onboarding / Access | Opening settings ring | — | Settings open failed card | Request / denied / revoked | n/a | Checking access ring | n/a |
| Home / Places | Volume + place skeletons | No storage / no recent | Storage read error | Request / denied / revoked card | local unaffected | Archives index line | Warning banner |
| Browser list / grid | Row/tile skeleton + meta bars | `This folder is empty` | Error state / partial banner / tile fallback | Read-only rows + Revoked card | local unaffected | Progressive + progress line | Create folder OutOfSpace |
| Tabs / dual pane | Per-tab/pane loading indicator | Empty per pane | Per-tab error glyph + pane error | Locked tab / pane card | local unaffected | Per-pane progress line | Global banner |
| Selection / menus | Sheet usable during listing | Selection exits when pruned | Snackbar error + Details | Mutating actions removed | n/a | Sort/view usable | n/a |
| Operations / Trash | Job preparing + skeletons | Trash empty state | Conflict + job errors + partial summary | Revoked pauses job | Ferry transfer error | n/a | Picker warning + OutOfSpace |
| Bulk rename | Preview skeletons + in-button progress | `Unchanged` preview | Field + collision + partial summary | Revoked during apply | n/a | Preview computing | n/a |
| Archives | Archive skeletons + strip | `This archive is empty` | Corrupt / unsupported / limits / entry damaged | Revoked card | n/a | Opening strip | Extract block + stopped |
| Search | Result skeletons / progressive | Empty query + no results | Index fallback strip + inline errors | Index permission card + direct walk | local unaffected | Building/updating strips | Index save warning |
| Quick preview | Placeholder / text lines / card skeleton | Empty text / empty archive | Themed error cards on canvas / card | Revoked card | n/a | n/a | n/a |
| Settings | Value skeletons / index bar | Trusted devices empty | Inline status + dialog errors + snackbar | Index permission card | local unaffected | Index status row | Banner + storage full status |
| Ferry | Scanning bar / connecting / preparing | No devices / no files | Pairing mismatch, declined, timeout, lost, full | Nearby permission card / notifications banner / revoked | No Wi-Fi banner | Discovery bar | Offer warning + receive stopped |

## Copy strings (global)

- Loading: `Loading invoices`; `Loading…`; `Preparing…`; `Opening archive…`; `Scanning for nearby devices…`.
- Empty: `This folder is empty` / `Copy files here or create a new folder.` / `New folder`; `No matches for “invoices_2026”` / `Check the spelling or try a shorter name.` / `Clear search`; `Trash is empty` / `Items you delete appear here for 30 days.` / `Back to files`; `Nothing recent yet` / `Files you open or edit appear here.`; `No devices found` / `Make sure the other device is on the same Wi-Fi and has Ferry open.` / `Scan again`; `No trusted devices yet` / `Pair from the Ferry screen to skip the code when you send files.` / `Open Ferry`; `This archive is empty` / `It contains no files or folders.`
- Error: `Couldn't open this folder` / `The storage may be busy or disconnected.` / `Retry`; `Folder not found` / `It may have been moved or deleted.` / `Go to Internal storage`; `Not enough storage` / `Free up space, then try again.` / `Retry`; `This format isn't supported` / `Try opening the file with another app.` / `Open in another app`; `Something went wrong` / `The operation didn't finish. Try again.` / `Retry`; `Technical details`.
- Permission: `Access revoked` / `RustyFiles no longer has access to this folder. Re-grant access to continue.` / `Grant access` / `Choose another folder`; `This location is read-only` / `You can browse and preview files here, but changes aren't allowed.` / `Dismiss`; `Nearby devices permission needed` / `RustyFiles needs permission to find devices on this Wi-Fi. Nothing is sent without your confirmation.` / `Allow` / `Not now`.
- Offline/scanning/storage: `Not connected to Wi-Fi` / `Connect to a Wi-Fi network to find nearby devices.` / `Wi-Fi settings`; `Building name index… 48,210 of 61,304 · Partial results`; `Storage is almost full` / `Free up space to avoid failed copies.` / `Dismiss`; `Not enough free space in Download. Choose another destination.`
- TalkBack: live regions announce loading start/end, result counts, job phase changes, snackbar messages; errors use `role=alert` and move focus to title when full-area; empty states announce title then body; banners read once when they appear (not on every scroll).

## Accessibility

- Every non-happy state has text (title + body), an icon (not colour alone), and a recovery action where one exists; actions >= 48 dp.
- Full-area states focus their title when replacing content and are announced as alerts; inline banners are polite live regions; skeletons mark busy and announce loading once, then completion with item count.
- Font scaling 200%: empty/error blocks scroll, illustrations stay fixed 96/72 dp (decoration), buttons wrap; banners wrap to multiple lines and grow beyond 48 dp; dialogs/sheets scroll; no clipping.
- Reduced motion: skeleton pulse off (static base), indeterminate bars static + text, sheet/dialog/snackbar instant, preview zoom instant.
- Contrast: error text `dangerText` on background/surface >= 4.5:1 (light 6.72+/6.72+; dark 9.18+); `onDangerSubtle` on `dangerSubtle` 9.95:1 light / 11.55:1 dark; `onWarningSubtle` on `warningSubtle` 10.10 / 10.43; banner text pairs verified in `design/contrast-report.md`.

## RTL behaviour

- Empty/error blocks centred; illustration mirrored only when it contains directional elements (folder tab, arrows, signal arcs); text right-aligned in RTL; action order mirrors with primary action at inline end when two buttons sit side by side.
- Skeletons mirror: leading glyph block at inline start (right), name/meta bars extend from inline start; in RTL bars start at right.
- Banners mirror: glyph at inline start (right), message text right-aligned, action at inline end (left); progress fills from inline start (right-to-left); numeric values LTR-isolated.
- Permission cards mirror per components §17; error `Technical details` chevron points down/up only (no direction); expandable row text right-aligned.
- Pairing code, dates, bytes, percentages remain LTR-isolated inside RTL text.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Empty-state primary/secondary actions | 48 dp tall buttons | PASS |
| Full-area error `Retry` / secondary action / `Technical details` | 48 dp tall buttons / 48 dp row | PASS |
| Banner actions (`Dismiss`, `Wi-Fi settings`, `Allow notifications`, `Open storage settings`, `Retry`) | 48 dp tall text buttons; banner grows to >= 48 dp | PASS |
| Permission card actions | 48 dp tall buttons | PASS |
| Permission banner on browser (`Dismiss`) | 48 dp tall | PASS |
| Snackbar action (`Details`, `UNDO`, `OPEN`) | 48 dp tall | PASS |
| Job/progress controls & job bar cancel | 48 dp tall / 48 × 48 dp | PASS |
| Search empty `Clear search`, error `Retry` | 48 dp tall | PASS |
| Ferry empty `Scan again`, `Open Ferry` | 48 dp tall | PASS |
| Illustrations, skeleton blocks, progress bars | non-interactive (n/a) | n/a |
