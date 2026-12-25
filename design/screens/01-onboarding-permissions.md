# Screen 01 — Onboarding and permissions

**Surfaces:** first-launch onboarding, all-files access request, folder-access (SAF) fallback explanation, access denied, access revoked, permission error while opening Android settings.
**Entry:** first launch; or Home → permission card when access is missing. **Exit:** `Internal storage` (all-files granted / folder access granted) or Stay in restricted mode with granted folders.
**Tokens:** `background`, `surface`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accent`, `onAccent`, `accentPressed`, `accentSubtle`, `onAccentSubtle`, `accentText`, `outline`, `outlineStrong`, `focusRing`, `warningSubtle`, `warningText`, `dangerSubtle`, `dangerText`, `danger`, `radius.md (12)`, `radius.sm (8)`, `elevation 0`, type `displaySmall/titleMedium/bodyMedium/bodySmall/labelLarge`, motion `press 120 ms`, `selection 140 ms`, `sheetEnter 220 ms`.

## Layout wireframe — first launch (360 × 640 dp, compact, scrollable)

```
┌──────────────────────────────────────────┐
│ status bar inset                         │
│                                          │ 16 dp
│  [folder mark 40]  RustyFiles            │ titleLarge + brand mark
│                                          │ 8 dp
│  Fast file manager for Android           │ displaySmall 28/36 600
│                                          │ 12 dp
│  Browse, move and preview files on this  │ bodyMedium onSurfaceMuted
│  device. No account, no cloud.           │
│                                          │ 24 dp
│ ┌──────────────────────────────────────┐ │
│ │ [shield/accent badge 48]             │ │ permission-card
│ │ Allow access to all files            │ │ titleMedium 16/24 500
│ │ RustyFiles needs access to read and  │ │ bodyMedium muted
│ │ manage files on internal storage     │ │
│ │ and SD cards. Folders are listed     │ │
│ │ only when you open them. The name    │ │
│ │ index is off until you turn it on.   │ │
│ │                                      │ │
│ │ [ Allow all files access        ]    │ │ filled button 48
│ │ [ Choose folders instead        ]    │ │ text button 48
│ └──────────────────────────────────────┘ │ radius 12, 1 dp outline
│                                          │ 16 dp
│ ┌──────────────────────────────────────┐ │
│ │ [folder-access glyph 24]             │ │ info row, not a card deck
│ │ Prefer folder access?                │ │ titleMedium
│ │ Grant access to specific folders     │ │ bodySmall muted
│ │ instead. You can add more later in   │ │
│ │ Settings. Some bulk actions are      │ │
│ │ slower on granted folders.           │ │
│ └──────────────────────────────────────┘ │
│                                          │
│  Your files stay on this device.         │ bodySmall onSurfaceSubtle
│  Ferry sends files directly over Wi-Fi.  │
└──────────────────────────────────────────┘
```

Notes: no carousel, no hero illustration, no splash animation; scrollable so 200% font scale never clips. When launched from the permission card inside the app, the app bar shows a 48 dp back button and title `Access`.

## Permission card variants

| Variant | Badge | Title | Body | Primary | Secondary |
| --- | --- | --- | --- | --- | --- |
| Request all-files | `shield` on `accentSubtle` | `Allow access to all files` | `RustyFiles needs access to read and manage files on internal storage and SD cards. Folders are listed only when you open them. The name index is off until you turn it on.` | `Allow all files access` (opens Android "All files access" settings) | `Choose folders instead` |
| Denied | `warning-triangle` on `warningSubtle` | `All files access is off` | `You can still browse folders you grant access to, or open Android settings to allow all files access.` | `Open settings` | `Choose folders` |
| SAF explanation (sheet or card) | `folder-access` on `accentSubtle` | `Use folders instead` | `Pick folders to grant access. RustyFiles can browse and edit files inside those folders only. Some bulk actions are slower here.` | `Choose folders` | `Not now` |
| Revoked mid-session | `lock` on `dangerSubtle` | `Access revoked` | `RustyFiles no longer has access to this folder. Re-grant access to continue.` | `Grant access` | `Choose another folder` |
| Settings open failed | `error-circle` on `dangerSubtle` | `Couldn't open Android settings` | `Open Settings > Apps > RustyFiles > Special app access > All files access manually, or choose folders instead.` | `Try again` | `Choose folders` |

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Onboarding content as wireframed; primary filled button + text secondary; both 48 dp. |
| Pressed | Buttons use 120 ms pressed state (`accentPressed` fill / `accentSubtle` text-button layer). No motion on the brand mark. |
| Focused | 2 dp `focusRing` with 2 dp offset on both buttons and back button; focus order: Allow → Choose folders → back (if present). |
| Selected | Selected folder rows in the SAF picker use checkbox checkmarks; not applicable on onboarding. |
| Disabled | `Choose folders` remains enabled during the system permission screen only after returning; while an intent is launching, primary shows `Opening settings…` with inline ring and both buttons lock (not colour-only: busy label). |
| Loading | Launching Android settings: primary button label `Opening settings…`, 16 dp ring; SAF picker opens system UI; returning from settings re-checks permission in background and settles in ≤ 1 frame of state update (UI never blocks). |
| Empty | No granted folders yet after choosing `Not now`: Home shows `No folders yet` empty state with `Choose folders` and `Allow all files access`. |
| Error | `SETTINGS_OPEN_FAILED` inline permission card variant above; `PERMISSION_DENIED` never shown as bare toast — it returns to the onboarding/Home card with the Denied variant. |
| Permission revoked | If revocation is detected by an `FsError::PermissionDenied` event or on resume, the current list becomes read-only and the Revoked card appears at the top of the list; Home also shows the Denied card. |
| Scanning / permission check | Returning from settings: card primary shows `Checking access…` with 16 dp ring until the platform replies; no full-screen spinner. |

## Copy strings

- Title: `RustyFiles`; headline `Fast file manager for Android`; lead `Browse, move and preview files on this device. No account, no cloud.`
- Primary: `Allow all files access`; secondary: `Choose folders instead`; SAF sheet: `Use folders instead` / `Choose folders` / `Not now`.
- Denied: `All files access is off` / `You can still browse folders you grant access to, or open Android settings to allow all files access.` / `Open settings` / `Choose folders`.
- Revoked: `Access revoked` / `RustyFiles no longer has access to this folder. Re-grant access to continue.` / `Grant access` / `Choose another folder`.
- Settings error: `Couldn't open Android settings` / `Open Settings > Apps > RustyFiles > Special app access > All files access manually, or choose folders instead.` / `Try again` / `Choose folders`.
- Footnote: `Your files stay on this device. Ferry sends files directly over Wi-Fi.`
- TalkBack: button labels read as written; card read as title, body, then actions; revoked card announced politely when it appears (`Access revoked. RustyFiles no longer has access to this folder.`).

## Accessibility

- Brand mark and decorative glyphs are `aria-hidden`; every text block is real text, no image-of-text.
- Headline is the screen heading; permission cards use accessible group labels (title + body + buttons) with 48 dp actions; focus starts on `Allow all files access` (or on the back button when opened from Home).
- Font scaling up to 200%: cards grow vertically, buttons wrap to 2 lines and keep min-height 48 dp; the page scrolls.
- Colour not only: warning/lock/error glyphs accompany every tone; primary vs secondary differs by fill and label, not just colour.
- Screen reader announces permission result on return: `All files access granted.` / `Access is still off.`

## RTL behaviour

- All padding, badge placement and text alignment use inline start/end; back icon mirrors to point toward inline start (right in RTL); permission card glyphs sit at inline start.
- Text in body wraps normally; no icons whose meaning flips (shield/lock/warning are symmetric). The installed path copy `Settings > Apps > …` is LTR-isolated if Android settings labels are localised; use the platform's localised settings labels where available (verify WP-8).

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| `Allow all files access` / `Open settings` / `Grant access` / `Try again` filled button | 48 dp tall, full-width in card | PASS |
| `Choose folders instead` / `Choose folders` / `Not now` / `Choose another folder` text button | 48 dp tall, min 88 dp wide | PASS |
| Back icon button on in-app access screen | 48 × 48 dp | PASS |
| Scrim / sheet dismiss targets (SAF explanation sheet) | scrim tap + back + 48 dp `Not now` | PASS |
| Whole screen scroll | no target; nothing hidden behind fixed bars | PASS |
