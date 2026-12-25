# Screen 02 — Home / Places

**Purpose:** utility-first starting point: open a storage volume, a recent file/folder, or a tool (Trash, Ferry, Archives, Settings). Not a marketing dashboard: no hero, no cards grid, no storage charts, no fake stats.
**Entry:** app launch (after onboarding), back from a browser tab at a root or via Places button. **Tokens:** `background`, `surface`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accentText`, `accent`, `onAccent`, `accentSubtle`, `onAccentSubtle`, `outline`, `outlineStrong`, `focusRing`, `warningSubtle`, `warningText`, `dangerSubtle`, `dangerText`, `radius.sm (8)`, `elevation 0`, rows 56 dp, type `titleLarge/titleMedium/bodyLarge/bodyMedium/bodySmall/labelMedium`.

## Layout wireframe — default (360 × 640 dp, scrollable)

```
┌──────────────────────────────────────────┐
│ status bar inset                         │
│ [mark 28] RustyFiles        [search] [more]│ top app bar 56
│──────────────────────────────────────────│ 1 dp outline
│                          [permission card]│ only if access missing/denied
│ Storage                                  │ group header 32, labelMedium
│ [internal glyph] Internal storage        │ row 56
│                  Phone storage        ›  │ bodySmall muted / chevron
│ [sd glyph]       SD card                 │ row 56
│                  Not inserted             │ disabledContent
│ [usb glyph]      USB drive               │ row 56, only when connected
│                  128 GB · 41 GB free   ›  │ optional volume info when platform gives it
│                                          │ 8 dp
│ Places                                   │ group header 32
│ [clock]          Recent                  │ row 56, 12 recent entries max
│                  IMG_20260314_142233.jpg  │ subtitle: most recent item
│ [archive glyph]  Archives                │ row 56
│                  Open ZIP, 7z, TAR, RAR…  │
│ [trash]          Trash                   │ row 56
│                  3 items                  │
│ [ferry]          Ferry                   │ row 56
│                  Off · Send files nearby  │
│                                          │ 8 dp
│ [settings]       Settings                │ row 56
│                                          │
└──────────────────────────────────────────┘
```

Top app bar: `RustyFiles` (titleLarge 20/28 500 with 28 dp brand mark at inline start); trailing `search` and `more-vertical` 48 dp icon buttons. `more` popover/sheet: `Settings`, `About RustyFiles`. No FAB on Home.

### Section rules

- **Storage:** one 56 dp row per volume from `VolumeProvider::volumes()` in stable order (Internal, SD card, USB, other), plus disabled rows for known empty slots (e.g., `SD card · Not inserted`) when the platform reports the slot. Volume label `Internal storage` (`bodyLarge`), subtitle uses `VolumeKind` text (`Phone storage`, `SD card`, `USB drive`) or label; free-space info is optional and shown only when the platform provides it — never fabricated. Tap opens browser list at volume root in the active tab.
- **Recent:** up to 12 most recent files/folders opened/edited in the app, persisted locally by `rfa-ui` (path + name + timestamp only). Subtitle shows the most recent file name or `Nothing opened yet`; tap opens Recent browser list (not a separate engine concept; UI-local list backed by locations). When empty, row subtitle `Nothing opened yet`, and opening it shows the `Nothing recent yet` empty state.
- **Archives:** shortcut that opens the archive file list (all supported archive files found on internal storage; read from the name index when ready, otherwise a direct-walk notice with `Scan now` action — see Screen 10). Tapping an archive file opens it as a folder (Screen 09).
- **Trash:** subtitle `3 items` or `Empty`; opens Screen 07 trash view.
- **Ferry:** subtitle `Off`, `Visible to trusted devices`, or `Visible to everyone`; opens Screen 13.
- **Settings:** opens Screen 12.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | As wireframed; volumes ordered; rows full-width on `background`, hairline `outline` inset 16 dp between rows of the same group; no dividers after last row of a group. |
| Pressed | `statePressed` full-row layer 120 ms; chevron does not move. |
| Focused | 2 dp inset `focusRing`; keyboard/D-pad focus order top-to-bottom: app bar search, more, permission card actions (if present), volumes, places, settings. |
| Selected | Not used on Home. |
| Disabled | Missing SD/USB slot row: `disabledContent` title/subtitle, no chevron press state, not focusable; TalkBack appends `Not inserted` / `Not connected`. |
| Loading | Initial volume query: 2 storage skeleton rows (56 dp: 24 dp glyph block, 120 × 12 dp title bar, 80 × 10 dp subtitle bar) + 4 place rows with static skeleton bars; no full-screen spinner. Recent row subtitle skeleton 96 × 10 dp until local store read completes. |
| Empty | No volumes reported: `No storage available` empty state (`Connect storage or check device storage settings.` + `Retry`). No recent entries: `Recent` list empty state `Nothing recent yet` / `Files you open or edit appear here.` / no primary action (back returns to Home). |
| Error | Volume provider failure or revoked permission: inline error block at top of Storage section: `Couldn't read storage` / `Check storage access and try again.` + `Retry` (48 dp text button). If all-files access was revoked, show the **Revoked** permission card (`Access revoked` / `Grant access` / `Choose another folder`) above Storage; volume rows become read-only entry points to granted folders only. |
| Permission (first run / denied) | **Request** permission card when access never granted (`Allow all files access` / `Choose folders instead`); **Denied** card when all-files is off after onboarding; the card uses the Denied variant copy from Screen 01. Opening Internal storage without access navigates to the Access screen (Screen 01) rather than an empty list. |
| Scanning / index | Archives row subtitle may show `Building name index… 48%` with a 4 dp determinate bar under the row when an archive scan is running; row stays tappable. |
| Low storage | Warning banner above Storage (only when platform reports low storage): `Storage is almost full` / `Free up space to avoid failed copies.` with `Dismiss` text action; details in Screen 14. |
| Offline | Home is local-first and works offline. No global offline banner. Ferry row keeps working; subtitle shows `Off` when Ferry is off. (Wave-3 network locations would add an offline section; not in v1.) |

## Copy strings

- App bar: `RustyFiles`; TalkBack `Search files`, `More actions`.
- Group headers: `Storage`, `Places`, `Settings` in sentence case (`labelMedium` 500, `onSurfaceMuted`; never uppercase).
- Volumes: `Internal storage` / `Phone storage`; `SD card` / `SD card · 123 GB free` (when reported) or `Not inserted`; `USB drive` / `128 GB · 41 GB free` or `Not connected`.
- Places: `Recent` / `IMG_20260314_142233.jpg`; `Archives` / `Open ZIP, 7z, TAR, RAR and ISO files as folders`; `Trash` / `3 items` or `Empty`; `Ferry` / `Off · Send files nearby` or `Visible to trusted devices`.
- Settings row: `Settings` / `Appearance, browsing, index, Ferry`.
- Empty/error: `No storage available` / `Connect storage or check device storage settings.` / `Retry`; `Couldn't read storage` / `Check storage access and try again.` / `Retry`.
- Permission: `Allow access to all files` / `Allow all files access` / `Choose folders instead`; denied: `All files access is off` / `Open settings` / `Choose folders`.
- Low storage banner: `Storage is almost full` / `Free up space to avoid failed copies.` / `Dismiss`.
- TalkBack row label example: `Internal storage, Phone storage, double tap to open`; `SD card, Not inserted, disabled`; `Trash, 3 items, double tap to open`.

## Accessibility

- Screen heading `RustyFiles`; sections are labelled groups (`Storage`, `Places`) so TalkBack can jump by heading.
- Row semantic: one focusable node per row with title + subtitle + role (`button`), not two separate text nodes; chevron is decorative.
- 200% font scale: rows use min-height 56 dp and grow to fit wrapped subtitles; group headers stay single line. Text never overlapped by chevrons (flex text column with 8 dp gap before trailing).
- Status tones always pair glyph + text; disabled rows append `Not inserted`/`Not connected` and are removed from focus order.
- No decorative animation; brand mark is static. Motion only on press state (120 ms) and optional shared-axis transition into a volume (200 ms, reduced-motion instant).

## RTL behaviour

- Logical padding and chevrons mirror (chevron-end points left in RTL). Volume/place glyphs sit at inline start (right in RTL), trailing chevrons at inline end (left). Group header text aligns inline start. Free-space strings like `128 GB · 41 GB free` stay LTR-isolated inside the RTL layout. Titles and subtitles align right.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| App bar search / more icon buttons | 48 × 48 dp | PASS |
| Volume row | 56 dp min height, full width | PASS |
| Places row | 56 dp min height, full width | PASS |
| Settings row | 56 dp min height, full width | PASS |
| Permission card actions | 48 dp tall buttons | PASS |
| Error `Retry` / banner `Dismiss` | 48 dp tall text buttons | PASS |
| Disabled volume row | not interactive; no target required | n/a |
