# Screen 13 — Ferry (send, receive, pairing, transfers)

**Purpose:** Ferry-compatible nearby transfer over local Wi-Fi (QUIC/TLS, mDNS `_rustyfiles._udp.local`). Off by default; discovers only while the Ferry screen is open and the screen is on; files go directly between devices, never through a cloud.
**Surfaces:** Ferry main (Off / discovering / devices / empty / offline / permission), Send flow (choose items → choose device → pairing → progress), Receive mode (waiting + incoming offer sheet + pairing code), Active transfers list, transfer progress, failure/completion.
**Tokens:** `background`, `surface`, `surfaceRaised`, `surfaceInverse`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `onSurfaceInverse`, `actionInverse`, `accent`, `onAccent`, `accentPressed`, `accentText`, `accentSubtle`, `onAccentSubtle`, `accentSubtlePressed`, `signature`, `focusRing`, `outline`, `outlineStrong`, `warningSubtle`, `warningText`, `danger`, `dangerText`, `dangerSubtle`, `onDangerSubtle`, `successSubtle`, `successText`, `success`, `onSuccess`, `scrim`, `skeletonBase`, `radius.sm/md/lg`, `elevation 3`, motion `press 120`, `sheetEnter 220`, `dialogEnter 160`, `snackbar 180`, `progress indeterminate 1200 ms (static under reduced motion)`, type `displaySmall/titleLarge/titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium/codeSmall`.

## A. Ferry main wireframe — phone 360 × 640

```
┌──────────────────────────────────────────┐
│ [back] Ferry                   [settings]│ 56 top app bar
│──────────────────────────────────────────│
│ Ferry is off                             │ (state: Off)
│ [geometric two-device illustration 96]   │ outlineStrong + accent detail
│ Turn on Ferry to send and receive files  │ bodyMedium muted, max 320
│ directly with devices on this Wi-Fi.     │
│ [ Turn on ]        Visibility: Off       │ two controls
│                                          │
│ — or when turned on —                    │
│ Ferry is on · Visible to trusted devices │ status strip bodySmall muted
│ [Scanning for nearby devices…  bar]      │ 4 dp indeterminate
│                                          │
│ NEARBY DEVICES                           │ group header 32 (Nearby devices)
│ ┌──────────────────────────────────────┐ │
│ │ [device] Nadia's Galaxy Tab          │ │ row 64? use 64 for 2-line+glyph
│ │          Ready to pair             › │ │ 56 works: title + subtitle
│ └──────────────────────────────────────┘ │
│ [device] Workshop-Laptop                 │
│          Trusted · Ferry open            │
│                                          │
│ [info] Keep this screen open while        │ 48 dp banner accentSubtle
│        discovering devices.              │
│                                          │
│ [ Send files ]   [ Receive ]? no — send  │ bottom actions? Let's use actions:
│ [ Send files ]                           │ filled 48 full width 16 margins
│ [ Choose files first? ]                  │ Actually send flow starts from selection:
└──────────────────────────────────────────┘
```

Design decision for **Send entry**: users can send from the browser selection bar (`More`/share? Add `Send with Ferry` in selection More actions sheet → opens Send sheet listing nearby devices) **or** from Ferry screen `Send files` (opens a folder picker to select files: destination picker-like screen with checkboxes, then device list). Both converge on the same **Send** sheet. `Receive` is not a separate pairing button: a device with Ferry on and visibility set can receive incoming offers automatically; the Ferry screen shows `Ready to receive` status? Protocol expects receiver accepts offer. Design: main screen shows visibility and nearby devices; bottom fixed actions: `Send files` (filled 48 dp) and `Turn off` / `Turn on`. Incoming offers arrive as a sheet when Ferry screen open (and also notification via foreground service? WP-8/10 verify). Receiving is always-on while Ferry is on; add helper `Other devices can send you files while Ferry is on. You'll be asked before anything is saved.` Hidden in simplification? Keep as status helper under visibility. Main screen states below.

- **Top app bar (56 dp):** back 48 dp (`Back`), title `Ferry` (`titleMedium`), trailing `settings` icon button 48 dp (opens Ferry settings quickly — routes to Settings Ferry section? Simpler: shows Ferry visibility menu? Since visibility control is on main screen, trailing `info`? Spec: trailing `history`? No. Keep trailing `settings` icon button that opens a small `Ferry settings` sheet with `Visibility` radio rows, `Trusted devices` row (opens trusted devices), `Device name` row (opens name dialog). This duplicates Settings entries; acceptable shortcut and keeps main simple? Alternatively no trailing button. Brief lists Ferry visibility/trusted in Settings; main screen can stay clean with a trailing `more` icon opening sheet `Ferry settings` with those same rows. Do that.)
- **Visibility control:** status line `Ferry is on · Visible to trusted devices` + text button `Change` (48 dp) opening visibility sheet (same radio rows as Settings). Or visibility selector directly on the off state: `Turn on` primary + visibility picker link `Visible to: Trusted devices` (48 dp). Turning on uses last visibility (default Trusted devices only; `Everyone on this network` requires confirmation dialog: `Visible to everyone on this Wi-Fi?` / `Any device with Ferry open can find this device and ask to pair. You'll still confirm a 6-digit code before any files are sent.` / `Cancel` / `Visible to everyone`). Default when first turned on: `Trusted devices only`.
- **Discovery status:** scanning: 4 dp indeterminate bar + `Scanning for nearby devices…` (`aria-live` polite); with results header `Nearby devices`; when discovery stopped because screen off/background: `Scanning paused. Open Ferry to find devices again.` (no animation). Multicast lock only while screen on + Ferry page open. No continuous radar animation; static illustration + progress bar under reduced motion.
- **Device rows:** 56 dp: 24 dp device glyph (`devices` custom glyph: phone/tablet/laptop outline), name `bodyLarge` (truncated), subtitle `bodySmall onSurfaceMuted`: `Trusted` (with `shield` 14 dp in `successText`) or `Ready to pair`; chevron `chevron-end` 16 dp. Tap device → pair sheet if untrusted, or send flow if trusted? On main screen tapping a device with no send selection opens device action sheet: `Send files…` / `Forget trusted device`? Keep: tap unpaired device → pairing sheet if we initiated? Pairing requires a transfer/purpose. Simpler: main screen device tap opens bottom sheet `Nadia's Galaxy Tab` with `Send files…` (opens file picker then pairing/send) and `Pair only`? Pair purpose exists in protocol (`Hello purpose pair`) — include `Pair` action? Pairing without transfer is useful to add to trusted devices. Keep actions: `Send files`, `Pair` (for unpaired), `Remove trusted device` (for trusted; confirmation). Each row 56 dp; sheet rows 56 dp.
- **Bottom fixed actions:** when off: `Turn on` filled button (48 dp, full width 16 dp margins) above bottom inset. When on: `Send files` filled full-width; secondary text button `Stop discovering`? Turning Ferry off is in top bar `more` sheet (`Turn off Ferry`)? Simpler: main screen bottom has `Send files` filled + `Turn off` text button beside/below (48 dp). Incoming offers are accepted via system notification/sheet.
- **Status strip:** when on and visible: `Visible to trusted devices · 2 trusted` or `Visible to everyone on this Wi-Fi` with `wifi`/`ferry` glyph; if offline: warning banner `Not connected to Wi-Fi` / `Connect to a Wi-Fi network to find nearby devices.` + `Wi-Fi settings` (opens system settings 48 dp). If multicast unavailable: `Ferry can't use this network. Some Wi-Fi networks block device discovery. Try another network or a hotspot.` + `Retry`.

## B. Send flow

1. **Choose items:** from browser selection (1+ items) → More actions → `Send with Ferry`, or Ferry main `Send files` opens picker (top bar close 48, title `Choose items to send`, breadcrumb + folder rows with 48 dp checkbox slot per row 56 dp, bottom bar `Next` with `3 items selected`; add folder navigation). Selection summary uses item count and total size only when all sizes known (`3 items · 1.4 GB`); otherwise `3 items`.
2. **Choose device:** bottom sheet `Send to device` listing nearby devices 56 dp rows (same device row) + `Scanning…` line if discovery still running + `Rescan` 48 dp text button; if none: compact empty state inside sheet `No devices found` / `Make sure the other device is on the same Wi-Fi and has Ferry open.` / `Scan again`. Tapping device starts pairing (if needed) or transfer offer.
3. **Pairing (6-digit code), both confirm:** if device not trusted (or visibility untrusted peer), show **Pairing sheet** modal (cannot dismiss by scrim while connecting? allow Cancel):
   ```
   ┌────────────────────────────────────────┐
   │            ────                        │
   │ Pair with Nadia's Galaxy Tab           │ titleMedium
   │ Confirm this 6-digit code on both      │ bodyMedium muted
   │ devices.                               │
   │                                        │
   │            482 913                     │ displaySmall 28/36 600, tabular,
   │                                        │ letterSpacing 0.08em, LTR-isolated
   │ Codes didn't match? Cancel to keep     │ bodySmall muted
   │ your files private.                    │
   │                                        │
   │ [ Cancel ]        [ Codes match ]      │ buttons 48
   └────────────────────────────────────────┘
   ```
   Group digits as `482 913` with tabular figures, `displaySmall` 28/36 600; high contrast `onSurface` on `surfaceRaised`; copy button? Not needed. Both devices must tap `Codes match`; other device's choice `Codes don't match` or Cancel cancels with error state `Codes didn't match. The connection was cancelled to keep your files private.` [Close] / [Try again]. Timeout (protocol pairing timeout; engine reports) → `Pairing timed out. Make sure both devices are on the same Wi-Fi and try again.` [Try again] / [Cancel]. TalkBack reads digits individually: `Code 4 8 2 9 1 3. Confirm on both devices.`; code is LTR-isolated in RTL. Success: sheet transitions to sending state: `Paired with Nadia's Galaxy Tab` snackbar/status, device saved to trusted list (engine/event), transfer offer proceeds.
4. **Sending progress:** uses progress sheet / job bar: title `Sending 12 files to Pixel 8`; status current file `Sending IMG_20260314_142233.jpg · 3 of 12`; metrics `412 MB of 1.2 GB · 24.8 MB/s` (speed/time only if engine reports); per-file list (expand) with statuses: waiting (`clock`), transferring (progress/active), verifying (`shield`), done (`check` successText), failed (`error-circle` dangerText). Controls: `Pause`/`Resume` if protocol supports resume pause (verify WP-10; else omit), `Cancel` (confirmation if files completed: `Stop sending?` / `4 files already sent will stay on Pixel 8.` / `Keep sending` / `Stop`). Destination on receiver: protocol saves to a chosen folder? Receiver default: `Download/Ferry` (or app-scoped received folder under scoped storage; WP-8/WP-10 verify); show in incoming offer: `Will be saved to Download/Ferry` if known, otherwise `Files are saved to Download/Ferry.`.

## C. Receive mode and incoming offer sheet

- While Ferry is on, the device is discoverable per visibility and listens for offers. When an offer arrives while Ferry screen is open, show **Incoming offer sheet** (modal bottom sheet, cannot be silently accepted):
  ```
  ┌──────────────────────────────────────────┐
  │                 ────                     │
  │ [device glyph]  Incoming files            │ titleMedium
  │                 from Pixel 8             │
  │                                          │
  │ Pixel 8 wants to send 12 files (1.2 GB)  │ bodyMedium
  │ Save to Download / Ferry                 │ bodySmall muted
  │                                          │
  │ New device? You'll confirm a 6-digit     │ bodySmall muted
  │ code before files are saved.             │
  │                                          │
  │ [ Decline ]          [ Accept ]          │ buttons 48
  └──────────────────────────────────────────┘
  ```
  If sender device trusted, skip code; if not, Accept starts pairing code confirmation sheet (both devices confirm) then receiving progress: `Receiving 12 files from Pixel 8`, destination `Download/Ferry`, per-file statuses, `Pause` if supported, `Cancel` (confirms: `Stop receiving?` / `Files already received stay saved.` / `Keep receiving` / `Stop`). Decline sends declined notice to sender (engine protocol) and sheet closes; TalkBack announces offer via live region + sheet title focus. If incoming offer arrives while app is not on Ferry screen (background), foreground service notification (WP-8) opens the sheet; verify platform notification permission (Android 13 POST_NOTIFICATIONS) and state: permission missing → banner `Turn on notifications to accept incoming files when RustyFiles is in the background.` with `Allow notifications` (system settings) — design copy present; verify WP-8.
- Sender-side result: when receiver declines → `Pixel 8 declined the transfer.` snackbar/sheet error with `Close`; timeout → `Pixel 8 didn't respond. Try again.` [Try again]; connection lost → `Transfer stopped` / `Connection lost. 4 of 12 files were sent.` / `Retry remaining` (protocol resume offsets) / `Close`; receiver storage full (protocol error) → `Not enough space on Pixel 8` / `Free up space on Pixel 8 and try again.` / `Retry` / `Close`; receiver unreachable after pairing → `Connection lost` / `Retry`.
- Completion: `Sent 12 files to Pixel 8` / `Received 12 files · Open folder` (opens `Download/Ferry` in browser; [OPEN] snackbar 8 s) and transfer moves to a compact history? Keep completion sheet with `Done` / `Open folder`; job bar disappears. Failures keep sheet with error state + retry.

## D. Ferry states matrix

| State | Behaviour / visual |
| --- | --- |
| Default (Off) | Main screen with geometric illustration, `Ferry is off`, explanation, `Turn on` filled button; no scanning, no multicast lock, no discovery. |
| On / discovering | Status `Ferry is on · Visible to …`, indeterminate 4 dp bar + `Scanning for nearby devices…`, device rows append as discovered (no per-row animation; appear in stable order by name). |
| Pressed / Focused | Device rows/sheet rows `statePressed`; buttons 120 ms; focus rings on all controls; modal sheets trap focus and restore to invoking control. |
| Selected | Visibility radio rows in sheet; chosen files in send picker show checkboxes (48 dp slot, checked accent + check glyph) + bottom `Next` count; no colour-only. |
| Disabled | `Send files` disabled while no items chosen in picker (bottom `Next` disabled until 1 selected); `Turn on` disabled while permission request pending (`Opening settings…` ring). No devices yet: Send still available to open picker? Keep enabled in case a device appears. |
| Loading | Volume listing/picker skeletons (reuse browser skeletons); discovery scanning bar; pairing `Connecting…` status under title with 16 dp ring and code area skeleton while exporter-derived code is computed (code appears once ready, no fake placeholder digits); transfer preparing `Preparing 12 files…` indeterminate then per-file list. |
| Empty | No devices found: empty-state block in main list (or compact in sheet) `No devices found` / `Make sure the other device is on the same Wi-Fi and has Ferry open.` / `Scan again` (tonal 48). No trusted devices: handled in Settings/Trusted devices. No files in send picker folder: `This folder is empty` inline empty state. Empty history not shown (no history screen). |
| Error | Discovery error/multicast unavailable banner; transfer failure sheet as above; pairing mismatch/timeout; sender declined; no Wi-Fi; permission errors. Error states use glyph + `dangerText` + recovery. |
| Offline / no Wi-Fi | Warning banner `Not connected to Wi-Fi` / `Connect to a Wi-Fi network to find nearby devices.` + `Wi-Fi settings` (48 dp); scanning stops; visibility can stay on; Send button disabled? Allow choosing files offline but device list shows offline banner and `Scan again` disabled? Simpler: Send files opens picker; device sheet shows offline banner + disabled scan; `Next`/send not blocked until device selection. No cellular data used. |
| Permission (nearby devices) | Android requires nearby Wi-Fi devices permission (and location on older versions depending API — verify WP-8/WP-10): permission card `Nearby devices permission needed` / `RustyFiles needs permission to find devices on this Wi-Fi. Nothing is sent without your confirmation.` / `Allow` (opens system permission dialog) / `Not now`. If denied: card changes to `Nearby devices permission is off` / `Open Android settings to allow Nearby devices, then try again.` + `Open settings` / `Choose...` no second option? Add `Not now`. Revoked mid-session: stop discovery/transfers; card shown; active transfers fail with `Access was revoked`? Nearby permission revocation stops discovery; active QUIC connection may continue but spec: pause/cancel with error `Nearby devices permission was turned off. Turn it back on to continue.` [Open settings] / [Stop]. |
| Notifications permission | Android 13+ background offers need notifications permission; banner in Ferry screen `Turn on notifications to accept incoming files when RustyFiles is in the background.` / `Allow notifications` (opens system settings). |
| Scanning | Discovery scanning bar (indeterminate; static bar+text under reduced motion); mDNS discovery stops when screen off/leaves Ferry; on return resumes and shows scanning. |
| Low storage | Receiver side: before accepting? If inventory/space check (protocol may not send total upfront; if offer includes total bytes and platform reports free space < total, warn in incoming offer sheet `Not enough free space to save all 12 files` in `warningText` + `You can free up space before accepting.`; Accept allowed? Block accept or allow engine to fail? Spec: show warning and disable `Accept` with `Open storage settings`; if free space unknown, accept and handle `OutOfSpace` mid-transfer with error `Not enough space on this device` / `Free up space and try again.` / `Retry remaining` / `Close`. Sender side low storage irrelevant. |
| Permission revoked (all-files) | Send picker cannot read storage → Revoked permission card within picker; if all-files revoked while browsing, send selection stops; receiving still works to app-owned `Download/Ferry` (scoped storage) if permitted — verify WP-8. Mark: with no file access at all, received-folder opening may need SAF; show error card `Access revoked` / `Grant access` / `Cancel`. |
| Background / screen off | Discovery pauses (no multicast lock); active transfers continue while foreground service runs (verify WP-8/10); returning to Ferry screen resumes scanning; job bar reflects active transfers if app foregrounded. |

## Copy strings

- Main: `Ferry`; `Ferry is off` / `Turn on Ferry to send and receive files directly with devices on this Wi-Fi.` / `Turn on`; `Ferry is on · Visible to trusted devices` / `Change`; `Visible to everyone on this Wi-Fi`; confirmation `Visible to everyone on this Wi-Fi?` / `Any device with Ferry open can find this device and ask to pair. You'll still confirm a 6-digit code before any files are sent.` / `Cancel` / `Visible to everyone`; `Scanning for nearby devices…`; `Nearby devices`; device row `Nadia's Galaxy Tab` / `Ready to pair`; `Workshop-Laptop` / `Trusted`; helper `Other devices can send you files while Ferry is on. You'll be asked before anything is saved.`; `Keep this screen open while discovering devices.`; `Send files`; `Turn off`; `Send files` sheet menu? Device sheet title `Nadia's Galaxy Tab` / `Send files` / `Pair` / `Remove trusted device`.
- Offline/permission: `Not connected to Wi-Fi` / `Connect to a Wi-Fi network to find nearby devices.` / `Wi-Fi settings`; `Ferry can't use this network` / `Some Wi-Fi networks block device discovery. Try another network or a hotspot.` / `Retry`; `No devices found` / `Make sure the other device is on the same Wi-Fi and has Ferry open.` / `Scan again`; `Nearby devices permission needed` / `RustyFiles needs permission to find devices on this Wi-Fi. Nothing is sent without your confirmation.` / `Allow` / `Not now`; denied `Nearby devices permission is off` / `Open Android settings to allow Nearby devices, then try again.` / `Open settings` / `Not now`; `Turn on notifications to accept incoming files when RustyFiles is in the background.` / `Allow notifications`.
- Send picker: `Choose items to send` / `3 items selected` / `Next`; folder names `Download`, `invoices`, `photos`; send sheet `Send to device` / `Rescan`; `Scanning…`.
- Pairing: `Pair with Nadia's Galaxy Tab` / `Confirm this 6-digit code on both devices.` / `482 913` / `Codes didn't match? Cancel to keep your files private.` / `Cancel` / `Codes match`; errors `Codes didn't match. The connection was cancelled to keep your files private.` / `Close` / `Try again`; `Pairing timed out. Make sure both devices are on the same Wi-Fi and try again.` / `Try again` / `Cancel`; `Connecting…`.
- Incoming: `Incoming files from Pixel 8` / `Pixel 8 wants to send 12 files (1.2 GB)` / `Save to Download / Ferry` / `New device? You'll confirm a 6-digit code before files are saved.` / `Decline` / `Accept`; low space `Not enough free space to save all 12 files` / `You can free up space before accepting.` / `Open storage settings`.
- Transfer: `Sending 12 files to Pixel 8`; `Sending IMG_20260314_142233.jpg · 3 of 12`; `412 MB of 1.2 GB · 24.8 MB/s`; `Receiving 12 files from Pixel 8`; `Saved to Download / Ferry`; per-file states `Waiting`, `Sending`, `Verifying`, `Received`, `Failed` (icons + text); `Pause` / `Resume` / `Cancel`; `Stop sending?` / `4 files already sent will stay on Pixel 8.` / `Keep sending` / `Stop`; `Stop receiving?` / `Files already received stay saved.` / `Keep receiving` / `Stop`.
- Results/errors: `Sent 12 files to Pixel 8` / `Done`; `Received 12 files` / `Open folder`; `Pixel 8 declined the transfer.` / `Close`; `Pixel 8 didn't respond. Try again.` / `Try again`; `Transfer stopped` / `Connection lost. 4 of 12 files were sent.` / `Retry remaining` / `Close`; `Not enough space on Pixel 8` / `Free up space on Pixel 8 and try again.` / `Retry` / `Close`; receiver `Not enough space on this device` / `Free up space and try again.` / `Retry remaining` / `Close`; `Nearby devices permission was turned off. Turn it back on to continue.` / `Open settings` / `Stop`.
- TalkBack: pairing code digits read individually `Code 4 8 2 9 1 3`; transfer progress live region announces phase + percentage at steps; incoming offer sheet announced as dialog + title; device row `Nadia's Galaxy Tab, Ready to pair, double tap for actions`.

## Accessibility

- Pairing code uses large `displaySmall` 600 tabular `482 913`, max contrast `onSurface` on `surfaceRaised` (16.57:1 light / 13.58:1 dark); TalkBack spells digits individually; do not auto-read continuously. Buttons `Codes match` / `Cancel` 48 dp; both devices confirm.
- Incoming offer sheet is modal; focus moves to title, actions reachable; decline is safe default focus; offer also announced via live region. No auto-accept.
- Transfer list rows expose file name, status text + icon, percent; overall progress `aria-live=polite` throttled to 10% steps or phase change.
- Errors always paired with glyph + text + recovery; offline/permission cards use warning glyph. Low space warnings use warning triangle + text; Accept disabled reason attached.
- Font scaling 200%: pairing sheet scrolls, code scales (28 sp × 2 = 56 sp) and wraps? Group `482 913` stays one line if fits (360 dp width at 56 sp digits ~6 digits + space ≈ 230 dp fits; at 200% with padding ~300 dp fits; if not, scale down? Don't disable scaling; allow code to wrap onto two lines grouping `482` / `913` while still readable — or use `maxLines`? Spec: allow wrap between the two 3-digit groups, never clip). Buttons/sheets/rows grow via min-height.
- Motion: scanning bar only while scanning; static under reduced motion; no perpetual radar animation; sheets/dialogs 120–220 ms then instant under reduced motion.

## RTL behaviour

- Main screen mirrors: back at inline start (right), more at inline end (left); illustration centred; status text right-aligned; device rows glyph at inline start (right), chevron at inline end (left) pointing left; bottom buttons full-width.
- Pairing code stays LTR digit order `482 913` isolated in RTL layout (`dir="ltr"` container) with bidi isolation; label/body right-aligned. Actions: `Cancel` then `Codes match` in reading order with confirm at inline end (left).
- Incoming offer sheet mirrors; device name/bytes bidi-isolated; `Save to Download / Ferry` path segments isolated with `/`.
- Transfer progress bar fills from inline start to end (right-to-left); metric string stays LTR-isolated; per-file status icons at inline start; Pause/Resume/Cancel order mirrors.
- Radio visibility rows mirror; switches not used here; trusted devices list mirrors.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Top bar back / more | 48 × 48 dp | PASS |
| `Turn on` / `Send files` / `Turn off` / `Change` | 48 dp tall full-width buttons / text button 48 dp | PASS |
| Device rows / device sheet rows | 56 dp min height | PASS |
| `Scan again` / `Rescan` / `Retry` / `Wi-Fi settings` / `Open settings` / `Allow` / `Allow notifications` | 48 dp tall buttons | PASS |
| Visibility radio rows | 48 dp min height | PASS |
| Send picker rows / checkboxes | 56 dp rows; 48 dp checkbox slot | PASS |
| Pairing `Cancel` / `Codes match` / `Try again` / `Close` | 48 dp tall | PASS |
| Incoming offer `Decline` / `Accept` | 48 dp tall | PASS |
| Transfer `Pause` / `Resume` / `Cancel` / per-file rows | 48 dp buttons; 48 dp per-file row | PASS |
| Cancel confirmation / result `Done` / `Open folder` | 48 dp tall | PASS |
| Permission card actions | 48 dp tall | PASS |
| Status banners with actions | 48 dp action height; banner grows | PASS |
