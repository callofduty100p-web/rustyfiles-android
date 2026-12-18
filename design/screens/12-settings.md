# Screen 12 — Settings

**Surfaces:** Settings list, Appearance (theme + dynamic colour), Browsing defaults, Search/name index status + rebuild confirmation, Ferry visibility + trusted devices, Trash, About/licences.
**Entry:** Home → Settings; app bar overflow; Search strip `Fix in Settings`; Ferry screen link. **Tokens:** `background`, `surface`, `surfaceRaised`, `surfaceSunken`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accent`, `onAccent`, `accentPressed`, `accentText`, `accentSubtle`, `onAccentSubtle`, `accentSubtlePressed`, `outline`, `outlineStrong`, `outlineDisabled`, `focusRing`, `disabledContainer`, `disabledContent`, `warningSubtle`, `warningText`, `danger`, `dangerText`, `successText`, `selectionFill`, `radius.sm/md`, `elevation 0`, rows 56 dp, type `titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`.

## Layout wireframe — phone 360 × 640 (scrollable; max width 720 on wide, centred)

```
┌──────────────────────────────────────────┐
│ [back] Settings                          │ 56 top app bar
│──────────────────────────────────────────│
│ Appearance                               │ group header 32
│ Theme                      System      › │ row 56 (opens choice dialog)
│ Dynamic colour        [switch off]       │ row 56; summary below
│   Use wallpaper colours on Android 12+   │ bodySmall muted
│──────────────────────────────────────────│
│ Browsing                                 │ group header 32
│ Default sort               Name        › │ row 56
│ Default view               List        › │ row 56
│ Sort folders first        [switch on]    │ row 56
│ Show hidden files         [switch off]   │ row 56
│ Thumbnails                [switch on]    │ row 56
│   Load image thumbnails in grid view.    │ summary: Uses more memory.
│──────────────────────────────────────────│
│ Search                                   │ group header 32
│ Name index                [switch on]    │ row 56
│   Search names across storage without    │
│   waiting for each folder.               │
│ Index status             Ready · 61,304 ›│ row 56 (opens Index details)
│ Rebuild index                             │ row 56 action (text button?)
│──────────────────────────────────────────│
│ Ferry                                    │ group header 32
│ Visibility       Trusted devices only ›  │ row 56
│ Trusted devices          2 devices     › │ row 56
│ Device name            Sharif's Pixel 9 ›│ row 56 (editable dialog)
│──────────────────────────────────────────│
│ Storage                                  │ group header 32
│ Trash              Kept for 30 days    › │ row 56 (opens Trash)
│ Clear thumbnail cache                     │ row 56 action
│──────────────────────────────────────────│
│ About                                    │ group header 32
│ Version                   1.0.0          │ row 56
│ Licences                              › │ row 56
│ Privacy                               › │ row 56
└──────────────────────────────────────────┘
```

- **Structure:** full-width groups on `background`; hairline `outline` dividers inset 16 dp between rows in a group; no cards, no shadows. Group headers `labelMedium` 12/16 500 `onSurfaceMuted` (sentence case, not uppercase), 16 dp inline padding, 32 dp height, non-interactive. Rows are `components.md §18` settings rows (56 dp min, grow with text scaling). Trailing value text `bodyMedium onSurfaceMuted` + `chevron-end` 16 dp; switches 52 × 32 visual in 48 dp target, aligned inline end.
- **Theme:** row value `System` / `Light` / `Dark`; tap opens single-choice dialog/sheet `Theme` with radio rows 48 dp: `System`, `Light`, `Dark`; selecting applies immediately (140 ms state change; no full-screen animation) and closes; previews use same tokens. Default `System`.
- **Dynamic colour:** switch row `Dynamic colour` with summary `Use wallpaper colours on Android 12+. RustyFiles keeps its rust marker and warm neutrals.`; default off. On Android < 12 (API < 31): row disabled (`disabledContent`), summary `Available on Android 12 and later.`, switch `disabledContainer`/`disabledContent`, not focusable? Keep focusable with TalkBack "disabled" and reason? Prefer disabled with reason in summary; removed from focus order, TalkBack reads summary when exploring by touch. Turning on requests system palette via WP-8 bridge; if palette fails contrast guard → stays on but uses brand fallback and summary shows `Using RustyFiles colours — wallpaper palette didn't meet contrast.`? Better: show inline helper `Using RustyFiles colours instead` without error; verify dynamic bridge WP-8/WP-9; marks gap.
- **Default sort:** value `Name` / `Modified` / `Size` / `Type`; choice dialog `Default sort` radio rows `Name`, `Modified`, `Size`, `Type` (48 dp) + `Folders first`? Folders first has its own switch row; dialog just key. Applies to new tabs; existing tabs keep their current sort until changed via Sort & view.
- **Default view:** value `List` / `Grid`; dialog `Default view` radio rows `List`, `Grid` with short descriptions? Radio rows 48 dp with leading icons `view-list`/`view-grid`; applies to new tabs.
- **Sort folders first:** switch default on.
- **Show hidden files:** switch default off; toggling triggers refresh of current listing (engine setting/command); summary `Show files and folders whose names start with a dot.`
- **Thumbnails:** switch default on; summary `Load image thumbnails in grid view. Uses more memory.`; turning off clears thumbnail cache? Spec: turning off stops loading and releases thumbnail cache on low memory; existing thumbnails cleared from view (list unaffected, grid shows type glyphs). Confirmation not needed. Disabled state while low-memory event? no.
- **Name index:** switch row default on? Product decision: name index is a v1 feature that scans in background; default **on** when all-files access granted? Privacy-sensitive scanning; brief says index toggle. Decide default **off** until user turns it on (explicit consent for storage-wide scan), with Search direct-walk fallback working. Hmm but search experience requires index; onboarding copy says "The name index is off until you turn it on." So default off, consistent with Screen 01 copy. Turning on opens confirmation dialog: title `Build name index?`; body `RustyFiles will scan file and folder names on this device in the background. File contents are never read. You can keep using the app, and you can turn the index off at any time.`; actions `Cancel` / `Turn on` (filled). While building: index status row shows `Building · 48,210 of 61,304` with trailing 16 dp ring or 4 dp linear bar under row? Use summary + 4 dp determinate bar at row bottom (row grows to 64? Keep row 56 + 4 dp bar inside bottom = fits within 56 with less padding? Use row min-height 60? Grid 4 multiplies: 60 is multiple of 4. Spec: status sub-line uses `bodySmall` and a 4 dp bar inserted below row content, row grows to 64 dp? Simpler: progress bar in status row summary area, row min-height 64 while building). Turning off confirmation? If index exists: dialog `Turn off name index?` / `Search will scan folders as you type until you turn it on again. The saved index will be deleted.` / `Keep on` / `Turn off`. If building: stops scan and deletes partial index. 
- **Index status row:** values: `Ready · 61,304 names` / `Building · 48,210 of 61,304` / `Off` / `Needs access` / `Storage full`; tap opens `Index details` sheet: status, last updated (relative if reported), saved size MB (only if reported), covered folders (`Internal storage`, SD card label), excluded folders list (`Android/data`, `Android/obb`, `.git`, `node_modules`, caches — sample policy; actual backend-defined list), actions `Rebuild index` (48 dp), `Delete index` (danger text, confirmation). Any unavailable metric is omitted, never invented.
- **Rebuild index:** row/action opens confirmation dialog `Rebuild name index?` / `Search will use folders as you type until the new index is ready.` / `Cancel` / `Rebuild`; progress shown on status row; Search shows building strip.
- **Permission needed for index:** if all-files access off, Name index row switch disabled? Direct folder-access grants still allow indexing those granted trees? Spec: enabling name index without all-files access opens permission card sheet `Name index needs access` (`Allow all files access` / `Use granted folders only` / `Cancel`) — direct matches Screen 10; marking verify backend scope WP-7.
- **Ferry visibility:** value `Off` / `Trusted devices only` / `Everyone on this network`; dialog `Ferry visibility` radio rows 48 dp with supporting lines (`Off` — `Ferry stays hidden. Nothing is discovered.`; `Trusted devices only` — `Only devices you paired before can find you.`; `Everyone on this network` — `Any device with Ferry open on this Wi-Fi can find you and ask to pair.`). Default `Off`. Mere opening Ferry screen doesn't turn visibility on? Screen 13 has a `Turn on` control with the same choices; visibility persists. For `Everyone`, pairing still requires code confirmation (protocol).
- **Trusted devices:** opens `Trusted devices` screen: app bar back + title; list rows 56 dp: device glyph, device name `Nadia's Galaxy Tab`, subtitle `Tablet · Paired 12 Mar 2026` (date from pairing record; if none omit), trailing `Remove` icon button 48 dp? A destructive action directly on row risky; use row tap/long-press? Spec: row trailing `more-vertical` 48 dp opening sheet `Remove trusted device` (danger, confirmation dialog `Remove “Nadia's Galaxy Tab”?` / `Ferry will ask for a new pairing code next time this device connects.` / `Cancel` / `Remove`). Empty state: geometric two-device illustration `No trusted devices yet` / `Pair from the Ferry screen to skip the code when you send files.` / `Open Ferry` (tonal button).
- **Device name:** value current name; dialog `Device name` with text field 48 dp (helper `Other Ferry devices see this name. Max 40 characters.`), validation empty → `Enter a device name`, > 40 chars → `Use 40 characters or fewer.`; buttons `Cancel` / `Save`; saved to local settings/platform identity (WP-10).
- **Trash:** value `Kept for 30 days` (or `Off`? no trash off); tap opens Trash screen (Screen 07); no destructive button here. Retention change? Brief says "Trash" settings; provide `Trash` row opens Trash, and inside Trash overflow? Keep retention fixed 30 days policy; not configurable v1 (gap note).
- **Clear thumbnail cache:** tap shows snackbar/progress? Action row with trailing text value `48 MB`? Only show size if engine reports it; tapping clears bounded caches (no confirmation; snackbar `Thumbnail cache cleared`); while clearing trailing 16 dp ring; error snackbar `Couldn't clear thumbnail cache` / `Details`.
- **About / Version:** `Version` `1.0.0` (read from app metadata at runtime; sample copy). `Licences` opens licence list screen (app bar + scrollable text: `RustyFiles — MIT`, `Open source components` with library names/licences; includes upstream RustyFiles MIT notice per AGENTS.md). `Privacy` opens short plain-language page: `RustyFiles doesn't collect or send data. Ferry transfers files directly between your devices over the local network. The name index stays on this device.` No external links required? Include `Source code`? Not in brief; keep Licences/Privacy.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Grouped rows as wireframed; values/switch states reflect settings; `System` theme follows device. |
| Pressed | Row `statePressed` 120 ms; switches thumb press grow 28 dp; dialog radio rows pressed layer. |
| Focused | 2 dp inset `focusRing` on rows/buttons/switches; focus order top-to-bottom per group; dialog radio rows focus ring. |
| Selected | Radio choices in dialogs show `accent` dot + 500 label + check? Radio dot + label weight; switches thumb position + 16 dp check glyph inside on-thumb (on state) so not colour-only. Selected row value reflects current choice. |
| Disabled | Dynamic colour on API < 31: `disabledContent` title/summary, switch disabled, reason in summary. Name index switch disabled while index is stopping (`Stopping index…`) or permission sheet open. `Rebuild index` disabled while building? Show `Index is building…` instead of action (not disabled action). |
| Loading | Initial settings from platform: skeleton values (e.g., 60 × 12 dp bars for Theme/Dynamic/Index status) while bridge queries; index building row shows progress bar + count + `Stop`? Switch on + building summary; clearing cache shows trailing ring; device name saving in-button `Saving…`. |
| Empty | Trusted devices empty state; Licences list always has entries; About not empty. |
| Error | Index error status `Storage full · Index couldn't be saved` summary + `Index details` shows reason and `Delete index` action; permission error `Needs access`; device name save failure keeps dialog open with inline error `Couldn't save device name. Try again.`; cache clear failure snackbar error. Settings values themselves never fail silently: fall back to defaults with inline helper? For unsupported platform features show disabled + reason. |
| Permission revoked / missing | Index row summary `Needs access` + tapping shows permission card (`Allow all files access` / `Use granted folders only` / `Cancel`); Ferry nearby-device permission missing → Ferry section row/banner `Nearby devices permission needed` with `Allow` (opens system permission). Revoked: `Access revoked` card variant. |
| Scanning | Index building/updating: status row `Building · 48,210 of 61,304` with 4 dp bar; Search strip mirrors; app remains fully usable. |
| Low storage | Index build/save fails: status `Storage full`; low storage banner at top of Settings? Only if platform reports low storage: warning banner `Storage is almost full` / `Free up space to avoid failed copies.` / `Dismiss` above Appearance. |
| Offline | Local settings work offline; Ferry section shows `Offline — connect to Wi-Fi to pair devices` helper? Ferry visibility can be set offline; trusted devices list local. Add helper under Ferry visibility only when Ferry screen open and offline; in Settings no offline banner needed. |

## Copy strings

- Title `Settings`; groups `Appearance`, `Browsing`, `Search`, `Ferry`, `Storage`, `About`.
- Appearance: `Theme` / `System` / `Light` / `Dark`; dialog `Theme`; `Dynamic colour` / `Use wallpaper colours on Android 12+. RustyFiles keeps its rust marker and warm neutrals.` / disabled `Available on Android 12 and later.`
- Browsing: `Default sort` / `Default view` / `Sort folders first` / `Show hidden files` / `Thumbnails` / `Load image thumbnails in grid view. Uses more memory.` / `Show files and folders whose names start with a dot.`; dialogs `Default sort` (`Name`, `Modified`, `Size`, `Type`), `Default view` (`List`, `Grid`).
- Search: `Name index` / `Search names across storage without waiting for each folder. File contents are never read.`; dialog `Build name index?` / `RustyFiles will scan file and folder names on this device in the background. File contents are never read. You can keep using the app, and you can turn the index off at any time.` / `Cancel` / `Turn on`; off dialog `Turn off name index?` / `Search will scan folders as you type until you turn it on again. The saved index will be deleted.` / `Keep on` / `Turn off`; `Index status` / `Ready · 61,304 names` / `Building · 48,210 of 61,304` / `Off` / `Needs access` / `Storage full`; `Index details` / `Rebuild index` / `Delete index`; dialog `Rebuild name index?` / `Search will use folders as you type until the new index is ready.` / `Cancel` / `Rebuild`; permission card `Name index needs access` / `Allow all files access to search all storage without waiting.` / `Allow all files access` / `Use granted folders only` / `Cancel`.
- Ferry: `Visibility` / `Off` / `Trusted devices only` / `Everyone on this network`; dialog `Ferry visibility` with supporting lines; `Trusted devices` / `2 devices`; `Device name`; dialog `Device name` / `Other Ferry devices see this name. Max 40 characters.` / `Enter a device name` / `Use 40 characters or fewer.` / `Cancel` / `Save`; Trusted devices screen: `Trusted devices`, row `Nadia's Galaxy Tab` / `Tablet · Paired 12 Mar 2026`; remove sheet `Remove trusted device`; dialog `Remove “Nadia's Galaxy Tab”?` / `Ferry will ask for a new pairing code next time this device connects.` / `Cancel` / `Remove`; empty `No trusted devices yet` / `Pair from the Ferry screen to skip the code when you send files.` / `Open Ferry`.
- Storage: `Trash` / `Kept for 30 days`; `Clear thumbnail cache`; `Thumbnail cache cleared`; error `Couldn't clear thumbnail cache` / `Details`.
- About: `Version` / `1.0.0`; `Licences`; `Privacy`; Privacy copy `RustyFiles doesn't collect or send data. Ferry transfers files directly between your devices over the local network. The name index stays on this device.`; Licences heading `Open source licences` and entry `RustyFiles for Android — MIT licence`.
- Error/status: `Storage full · Index couldn't be saved`; `Couldn't save device name. Try again.`; `Stopping index…`; `Using RustyFiles colours instead`.
- TalkBack: switch rows read `Dynamic colour, off, double tap to toggle`; disabled `Dynamic colour, unavailable on Android 12 and later?` — correct: `Dynamic colour, unavailable. Available on Android 12 and later.`; value rows `Theme, System. Double tap to change.`; index status `Index status, Building, 48,210 of 61,304 names`.

## Accessibility

- Each settings row is one focusable node exposing label, current value/switch state, and role; group headers are headings. Switches use `role=switch` with `checked`; radio dialogs use `role=radiogroup`; dialogs trap focus and restore it to the invoking row.
- Touchable whole row toggles switches? Standard Android: tapping row toggles switch; if a row opens a dialog, trailing chevron communicates. Summary text stays part of row label for TalkBack but is not a separate focus stop.
- Async changes announce politely: `Name index turned off. Saved index deleted.` / `Rebuild started.` / `Thumbnail cache cleared.` Disabled dynamic colour reason is read with the row.
- At 200% font scale: rows grow vertically; trailing value text truncates first with ellipsis while title wraps to max 2 lines? Titles can wrap; value text stays reachable via row label; switches never shrink; group headers wrap? single line ellipsis not needed; dialogs scroll and stack actions.
- Contrast: all pairs verified (lowest text 4.7:1; UI 3.57:1). Focus ring visible. Status uses glyph + text (`warning-triangle` for storage full, `lock` for needs access, progress bar + count for building).

## RTL behaviour

- Rows mirror: title/summary at inline start (right), trailing switches/values/chevrons at inline end (left); chevron points left in RTL. Group headers align inline start. Dividers inset from inline start 16 dp.
- Switch thumb starts at inline-start side when off and moves to inline-end side when on (so off = right? In RTL, mirroring means on moves left; visual track direction mirrors). Check glyph inside on-thumb remains centered.
- Dialogs/radio rows mirror: radio circle at inline start (right), supporting text right-aligned; actions reading order `Cancel` then confirm; confirm sits at inline end (left).
- Device names and numbers bidi-isolated; values like `Ready · 61,304 names` keep count LTR. `Index details` sheet mirrors. Licences/Privacy pages right-aligned.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Top bar back | 48 × 48 dp | PASS |
| Settings rows (value/action/switch rows) | 56 dp min height, full width | PASS |
| Switches | 48 dp row target; 52 × 32 visual track | PASS |
| Radio rows in dialogs/sheets | 48 dp min height | PASS |
| Text fields (device name) | 48 dp min height | PASS |
| Dialog buttons (`Cancel`/`Turn on`/`Rebuild`/`Save`/`Remove`) | 48 dp tall | PASS |
| Trusted devices rows, more button | 56 dp row; 48 × 48 dp | PASS |
| Trusted devices `Open Ferry` / remove sheet rows | 48 dp tall / 56 dp rows | PASS |
| Index details actions (`Rebuild index`, `Delete index`) | 48 dp tall | PASS |
| `Clear thumbnail cache` row | 56 dp | PASS |
| Licences / Privacy rows + back | 56 dp row; 48 × 48 back | PASS |
| Banner `Dismiss` | 48 dp tall | PASS |
