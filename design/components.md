# RustyFiles Android — Component Specifications

*Companion to `design/tokens.json` (v1.0.0, 2026-12-18). All colours, type, spacing, radii, borders, elevation, motion and touch-target numbers come from the tokens file; values below are specifications, not device measurements. Preview reference: `design/previews/assets/base.css`.*

## 1. Conventions

- **Units:** `dp` for layout, `sp` for text, `ms` for motion. CSS previews use 1 px = 1 dp at 1x for token inspection only.
- **Direction:** Layout uses logical start/end. In RTL, leading/trailing elements, chevrons, the shared-axis direction, sheet drag affordances and the 3 dp selection marker all mirror; numbers, file extensions and pairing codes stay LTR (bidi-isolated).
- **Colour:** Always use semantic tokens (`color.themes.light|dark`). Never hard-code a hex in a component. Status is never encoded by colour alone: every state adds an icon, label, weight change, bar or check.
- **Focus:** Visible 2 dp `focusRing` ring with 2 dp offset on every interactive element for keyboard/D-pad/TalkBack Switch Access. Focus ring follows the element's radius.
- **Pressed feedback:** 120 ms state layer (`statePressed` / `accentPressed`) or ripple-like tint; no scale bounce.
- **Default state:** Resting surface, `outline` hairline or no border. Selected/pressed/disabled states are additive on top of the resting geometry.
- **Sample copy** is realistic fixture copy; ellipsis is written `…`.
- **Font scaling:** Use `min-height` not fixed height; at system font scale > 1.3x rows and controls grow, text wraps where specified, and truncation never clips glyphs.

### State vocabulary

| State | Visual contract | Non-colour cue |
| --- | --- | --- |
| Default | Resting surface/border | Icon + label |
| Pressed | `statePressed` layer (120 ms) or `accentPressed` fill | Ripple-like tint, no move |
| Focused | 2 dp `focusRing`, 2 dp offset, 8 ms-less transition | Ring stays visible until focus leaves |
| Selected | `selectionFill` row/tile + 3 dp `selectionBar` at inline start + checked control | Check mark + bar + selection bar title/count |
| Disabled | `disabledContainer` + `disabledContent`, non-interactive, removed from focus order | Reduced emphasis + TalkBack "disabled" |
| Loading | Skeleton block or inline progress; existing content remains tappable when safe | `aria-busy` / TalkBack "Loading" + progress text |
| Empty | `empty-state` component with geometric glyph, title, body and one primary action | Icon + explanatory text |
| Error | `dangerText` headline + error glyph + body + recovery action | Error icon + explicit wording |
| Permission revoked | `permission-card` (warning/lock glyph, explanation, re-grant action); affected actions disabled | Lock/warning glyph + "Access revoked" text |
| Offline | Inline banner/card on network-dependent surfaces (Ferry, future network locations); local browsing unaffected | `wifi-off` glyph + "Not connected" text |
| Scanning / indexing | Status strip with determinate or indeterminate bar and numeric text; list remains usable | Progress bar + numeric/status text |

---

## 2. Buttons

**Variants:** Filled (primary action), Tonal (secondary, accent-tinted), Outline (neutral secondary), Text (low emphasis, inline/snackbar), Danger filled (destructive confirmation), Danger text (inline destructive in menus/sheets).

| Property | Value |
| --- | --- |
| Height | 48 dp minimum (`layout.button.heightDp`), grows with font scale |
| Horizontal padding | 16 dp; icon + label gap 8 dp; leading/trailing icon 20 dp |
| Min width | 88 dp (text buttons may be narrower but keep 48 dp height and 16 dp inline padding) |
| Radius | 8 dp (`radius.sm`) |
| Label | `labelLarge` (14/20, 500), sentence case; no ALL CAPS |
| Filled | `accent` bg, `onAccent` label/icon; pressed `accentPressed`; focus ring `focusRing`; disabled `disabledContainer`/`disabledContent` |
| Tonal | `accentSubtle` bg, `onAccentSubtle` label; pressed `accentSubtlePressed` |
| Outline | Transparent bg, 1 dp `outlineStrong` border, `onSurface` label; pressed `statePressed` layer; focused border becomes `focusRing` 2 dp |
| Text | Transparent bg, `accentText` label; pressed `accentSubtle` rounded 8 dp; disabled `disabledContent` |
| Danger filled | `danger` bg, `onDanger` label; pressed `dangerPressed` |
| Danger text | `dangerText` label; pressed `dangerSubtle` rounded 8 dp |
| Loading | Label swaps to `labelLarge` status text ("Moving…"), 16 dp inline spinner/indeterminate ring in `onAccent`; button keeps width, becomes non-interactive, `aria-busy` |
| Layout | Actions stack vertically full-width in confirmation sheets below 360 dp, otherwise align inline-end with 8 dp gap; RTL mirrors to inline-start |
| Touch target check | Height 48 dp >= 48 dp; min width >= 88 dp |

**Copy:** Verb + object, sentence case: `New folder`, `Move to Trash`, `Keep both`, `Allow all files access`, `Extract here`, `Apply to all`, `Turn on index`. Never "OK"/"Yes"; confirmation buttons repeat the action (`Delete permanently`, `Move here`).

**States:** default, pressed, focused, disabled, loading. No selected state for buttons; use a segmented control or chips for selection.

---

## 3. Icon buttons and FAB

### Icon button

| Property | Value |
| --- | --- |
| Hit target | 48 × 48 dp (`layout.iconButton.targetDp`) |
| Visual container | 40 × 40 dp, radius 8 dp, centred in target |
| Icon | 24 dp custom geometric line glyph, stroke 1.75 at 24 viewBox |
| Default | Transparent container, `onSurfaceMuted` icon (toolbar actions use `onSurface`) |
| Pressed | `statePressed` rounded container (120 ms) |
| Focused | 2 dp `focusRing` ring around 40 dp container with 2 dp offset |
| Selected (toggle, e.g. grid view active) | `accentSubtle` container, `accentText` icon, plus `aria-pressed`; not colour-only because the paired view mode label or tooltip states it |
| Disabled | `disabledContent` icon, non-interactive |
| Loading | Icon replaced by 16 dp indeterminate ring in `accentText`; keeps 48 dp target |
| Label rule | Every icon button requires a `contentDescription`; visible 24 dp icons never appear without an accessibility label. Toolbars use `more-vertical` with label `More actions` |

### FAB (extended or compact)

- **Compact FAB:** 56 × 56 dp, radius 12 dp, `accent` container, `onAccent` 24 dp icon, elevation 2. Margin 16 dp from pane inline-end and bottom inset; above a snackbar, FAB moves above it (or is temporarily hidden by layout, not by scroll animation).
- **Where it earns its place:** browser list/grid `New folder` (single pane and active pane of dual pane). Hidden in Trash, Search (keyboard open), archives (read-only), selection mode, Ferry. No FAB in Settings or Home.
- **States:** default, pressed (`accentPressed`), focused (2 dp `focusRing` offset 2 dp), disabled (hidden rather than shown disabled), loading (hidden while creation opens). Content description: `New folder`.
- **Touch target check:** 56 dp >= 48 dp.

---

## 4. File list row

Content-first, dense, scannable. Three responsive variants driven by the **pane width**, not the window width, so dual pane behaves correctly.

| Variant | Pane width | Height | Row content |
| --- | --- | --- | --- |
| Compact (default on phones) | < 480 dp | 56 dp (`layout.listRow.compactHeightDp`) | Two lines: name (`bodyLarge` 16/24) + meta (`bodySmall` 12/16, tabular, `onSurfaceMuted`): `14 Mar 2026 · 4.2 MB` or `Folder · 12 Mar 2026` |
| Standard | 480–719 dp | 56 dp (`layout.listRow.standardHeightDp`) | Single line: name + right-aligned Size 72 dp + right-aligned Modified 112 dp |
| Wide | >= 720 dp | 56 dp | Single line: name + Type 88 dp + Size 72 dp + Modified 112 dp |

### Anatomy (logical start → end)

```
| start pad 4 | leading slot 48 | text flex (min 0) | trailing columns | end pad 16 |
|             | glyph 24 /      | name + meta        | size 72 / date 112 |           |
|             | checkbox 20     |                    | gap 8 between cols |           |
```

- **Leading slot 48 dp** always reserves space, so file glyphs and selection checkboxes align without jumping: normal mode shows the 24 dp type glyph centred (`folder`/`archive` = `accentText`, others `onSurfaceMuted`); selection mode replaces it with a 20 dp checkbox (48 dp target, radius 4 dp, `border` outline when unchecked; `accent` fill + `onAccent` check when checked; `accent` fill + `onAccent` dash for partial).
- **Divider:** 1 dp `outline`, inset 52 dp from inline start and 16 dp from inline end; last row has no divider.
- **Name:** `bodyLarge` 16/24 regular, `onSurface`; truncation keeps the extension visible (middle-ellipsis of the stem: `Quarterly_Rep…Q1_2026.pdf`) on one line at 1.0x; at system font scale > 1.3x allow 2 lines and grow row via `min-height`.
- **Meta (compact):** `bodySmall` 12/16, `onSurfaceMuted`, `tnum`; format `d MMM yyyy · size` (e.g. `14 Mar 2026 · 4.2 MB`) or `Folder · 14 Mar 2026`. While metadata is still loading (progressive listing), show a 48 × 10 dp skeleton bar for size and a 72 × 10 dp bar for date; the name is already visible and tappable.
- **Columns (standard/wide):** column header row 32 dp high, non-interactive, `labelMedium` 12/16 `onSurfaceMuted`, tabular for Size/Modified; text right-aligned for Size/Modified/Type. Size format: `4.2 MB`, `820 KB`, `1.28 GB`; date format: `14 Mar 2026`; Type: `PDF`, `Folder`, `JPEG`, `ZIP`, `APK`.
- **Folder rows first** by default (user setting), folders show no size unless the backend provides it; never invent `0 B` for folders.
- **No per-row shadow, no card chrome.**

### States

| State | Treatment |
| --- | --- |
| Default | Transparent on `surface`/`background`; hairline divider |
| Pressed | `statePressed` full-row layer, 120 ms; folder/file tap opens on release |
| Focused | 2 dp `focusRing` inset ring (inside row bounds), no layout shift; keyboard focus moves row-by-row |
| Selected | `selectionFill` full-row fill + 3 dp `selectionBar` at inline start (full height) + checked checkbox in leading slot + selection bar count updates. Name stays `onSurface`; glyph stays per token. |
| Disabled | `disabledContent` text/glyph, no press layer, removed from focus order; used only when a location is read-only and row would mutate (not for opening/previewing) |
| Loading (names pending) | 8 full-row skeletons (see §15); replaced row-by-row by `ListingBatch` |
| Loading (metadata pending) | Name + glyph visible; size/date replaced by 10 dp skeleton bars |
| Empty | Row list replaced by Empty state (not per-row) |
| Error | Row list replaced/overlaid by Error state; if a single entry is unreadable, show `Unknown` meta with `error-circle` glyph and TalkBack note, never blank |
| Permission revoked | Rows become non-interactive; `permission-card` replaces the list header area; actions disabled; stale rows kept visible with a read-only lock indicator |
| Scanning | Progressive rows appear in batches; no full-screen spinner; optional 4 dp linear indeterminate bar under tab strip when a listing is in flight > 150 ms |

**Interaction:** single tap opens folder or previews file; long-press (500 ms) enters selection mode with that item checked and opens no menu until release (Android standard long-press selects; a separate long-press on an already selected item opens more actions). Tap checkbox toggles; checkbox is 48 dp target. TalkBack announces: "`invoice_2026-03.pdf`, PDF document, 1.2 megabytes, modified 14 March 2026, not selected. Double tap to preview." Selected: "selected". 

**Long names / RTL:** logical start/end mirrors; glyph slot moves to inline end in RTL; numerical columns keep LTR numerals and align inline end; date tokens are LTR-isolated; chevrons mirror. At 360 dp compact pane, name area = 360 − 4 − 48 − 16 = 292 dp; at 200% font scale the row grows to fit wrapped text. 
**48 dp check:** row height 56 dp >= 48; checkbox target 48 × 48 dp. 

---

## 5. Grid tile

| Property | Value |
| --- | --- |
| Grid | Adaptive columns; minimum tile width 112 dp, gap 8 dp, outer margin 12 dp (`layout.grid`) |
| At 360 dp | 2 columns (106.7 dp each would be below 112) → 2 × 160 dp tiles |
| At 412 dp | 3 columns of 124 dp |
| Tile layout | 1:1 thumbnail/illustration area with 8 dp radius (`radius.sm`), 8 dp gap, name up to 2 lines (`bodyMedium` 14/20, `onSurface`), 2 dp gap, meta (`bodySmall` 12/16, `onSurfaceMuted`, tabular size or `Folder`) |
| Thumbnails | Decoded off the UI thread; `surfaceSunken` placeholder while loading; type glyph centred in `surfaceSunken` for non-media files (folder glyph = `accentText`) |
| Full tile hit target | Whole tile is tappable; minimum width >= 112 dp, height >= 112 + text |
| Selection mode | Leading 3 dp bar is not used here; selected tile gets 2 dp `accent` outline on the thumbnail area, `selectionFill` tint behind name, and a 28 dp circular check badge at the thumbnail's top-end with 24 dp `accent` fill + `onAccent` check; the check badge's touch target is the whole tile (>= 48 dp) and tapping toggles selection |

### States

| State | Treatment |
| --- | --- |
| Default | Thumbnail or type tile, 2-line name, meta |
| Pressed | `statePressed` layer over thumbnail + text, radius 8 dp, 120 ms |
| Focused | 2 dp `focusRing` around whole tile with 2 dp offset |
| Selected | 2 dp `accent` thumbnail outline + check badge + `selectionFill` name tint (never colour alone: check badge present) |
| Disabled | `disabledContent` name, thumbnail at 40% opacity, no press layer |
| Loading | Thumbnail shows `skeletonBase` block; name may already be visible; when thumb decodes, fade in 120 ms (no layout shift) |
| Empty | Grid replaced by Empty state |
| Error | Thumbnail falls back to type glyph tile + small `error-circle` badge with TalkBack "Thumbnail unavailable"; tap still previews |
| Long names | 2 lines then ellipsis on line 2; full name in TalkBack and preview header |

**48 dp check:** tile >= 112 dp wide and >= 144 dp tall; whole tile is the target. RTL: name/meta align inline start; check badge is at inline-end top. 

---

## 6. Breadcrumb

Lives inline in the browser top app bar: `[places 48] [breadcrumb flex, scrollable] [search 48] [more 48]` in a 56 dp bar. Each segment is a 48 dp tall text button; ancestor segments `bodyMedium` 14/20 `onSurfaceMuted`, current segment `labelLarge` 14/20 500 `onSurface` (not clickable, no press state).

| Property | Value |
| --- | --- |
| Height | 48 dp per segment (`layout.breadcrumb.heightDp`) |
| Padding | 8 dp inline per segment |
| Separator | 16 dp `chevron-end` glyph, `onSurfaceSubtle`; mirrors in RTL |
| Max segment width | 140 dp, end-ellipsis; full name in TalkBack and path menu |
| Overflow | When ancestors exceed available width, leading segments collapse into a 48 dp `…` button opening a path menu; strip auto-scrolls so current folder is always visible at inline end |
| Volume root | First segment uses volume glyph + label (`Internal storage`, `SD card`) |
| States | Default ancestor (`onSurfaceMuted`); pressed (`statePressed` rounded 8 dp); focused (2 dp `focusRing`); current (no interaction, `onSurface`, 500 weight, `aria-current="location"`); disabled (read-only archive path still navigable; no disabled state); loading (breadcrumb shows current path optimistically while listing skeleton runs; segments are not blocked) |
| Long names / RTL | Horizontal scroll follows writing direction; in RTL the current folder sits at inline end (left); segments mirror order; path separators mirror |
| 48 dp check | Each segment height 48 dp; overflow `…` 48 × 48 dp |

Copy examples: `Internal storage › Download › invoices`; `SD card › backups › 2026-03`; `Internal storage › Download › backup_2026-03-01.tar.zst › photos` (archive segment shows archive glyph).

---

## 7. Tabs, tab switcher and chips

### Browser tab strip (shown when 2 or more tabs are open)

- Height 48 dp (`layout.tabStripDp`), horizontal scroller, `surface` background, hairline `outline` bottom divider.
- Tab item: min width 144 dp, max width 208 dp, height 48 dp, radius 0 (rectangular strip), label `labelLarge` 14/20; inactive `onSurfaceMuted` + type glyph 20 dp; active `onSurface` 500 with a **3 dp `signature` bar along the bottom edge** and `surfaceRaised` background.
- Close button inside tab: 48 × 48 dp target at inline end (icon `close` 16 dp, `onSurfaceMuted`); title gets remaining width with end ellipsis.
- New tab button: 48 × 48 dp `plus` icon at strip end; always visible, sticky at inline end while strip scrolls.
- Pressed: `statePressed` overlay on tab area. Focused: 2 dp inset `focusRing`. Selected: active tab rules above + TalkBack `selected`. Disabled: not used (closing last tab not offered; close button hidden when only one tab? strip hidden when one tab). Loading: 12 dp inline ring replaces type glyph on a tab whose listing is in flight. Error: tab shows small `error-circle` glyph in `dangerText` with TalkBack "failed to load". Empty: strip hidden when <= 1 tab. Permission revoked: tab keeps title, shows `lock` 14 dp glyph + "Read-only".
- RTL: strip scrolls from inline end; new-tab button sticks at inline end; close button sits at inline-end of each tab; 3 dp bar is symmetric.
- 48 dp check: tab height 48; close 48 × 48; new tab 48 × 48.

### Tab switcher (overflow / tab count button)

Opens a bottom sheet titled `Tabs`, listing open tabs as 56 dp rows: tab type glyph, folder title (`titleMedium`), path summary (`bodySmall`, `onSurfaceMuted`), close 48 dp icon button, trailing `Home`/active label. Tapping row switches tab; `Close all` text button in sheet header (danger text, disabled when only one tab) opens confirmation `Close all tabs?` / `Close tabs` / `Cancel`. Footer `New tab` full-width tonal button.

### Chips (filters, view mode)

- Filter chip: height 48 dp touch target; visual container 32 dp high with 8 dp radius, 12 dp inline padding, optional 16 dp leading icon, 8 dp gap; `labelMedium` 12/16 500. Unselected: `surface` + 1 dp `outlineStrong`; selected: `accentSubtle` + 1 dp `accent` border + `onAccentSubtle` text + check glyph (if single-select radio semantics, use `aria-checked`; check glyph makes selection non-colour-only). Pressed `statePressed`; focused 2 dp `focusRing`; disabled `disabledContainer`/`disabledContent`; loading swaps leading icon for 12 dp ring.
- Segmented control (List / Grid, Light / Dark / System): 48 dp tall container split into 2–3 equal segments, 8 dp outer radius; selected segment `accentSubtle` + `onAccentSubtle` 500 + check or view glyph; unselected `surface` + `outlineStrong` border; each segment >= 48 dp tall and >= 72 dp wide.
- Chips scroll horizontally on compact screens; never wrap into pill clutter.

**48 dp check:** chip touch target 48 dp height; segmented segment height 48 dp. RTL: icon leading/trailing mirrors; horizontal chip scroller follows direction.

---

## 8. Selection controls

| Control | Visual | Touch target | States | Notes |
| --- | --- | --- | --- | --- |
| Checkbox | 20 × 20 dp box, radius 4 dp, 16 dp check glyph | 48 × 48 dp row (or 48 dp slot) | Unchecked: 2 dp `outlineStrong` border on transparent. Checked: `accent` fill, `onAccent` check. Partial (`Select all` when some selected): `accent` fill, `onAccent` horizontal dash. Pressed: `statePressed` circular/rounded 8 dp layer behind box. Focused: 2 dp `focusRing` around 20 dp box with 2 dp offset. Disabled: `outlineDisabled` border / `disabledContainer` fill + `disabledContent` glyph | Label sits to inline end, 8 dp gap, `bodyLarge` 16/24; whole label+box hit area is at least 48 dp tall |
| Radio | 20 × 20 dp circle, 2 dp `outlineStrong` ring; selected has 10 dp `accent` inner dot + ring | 48 dp row | Same focus/pressed/disabled as checkbox; selected also uses 500 label weight or check dot | Used in single-choice sheets (sort key, conflict choice, dynamic theme) |
| Switch | Track 52 × 32 dp radius full; thumb 24 dp circle; on: `accent` track + `onAccent` thumb (24 dp) with optional 16 dp check glyph inside thumb; off: `surfaceSunken` track + `outlineStrong` border + `onSurfaceMuted` thumb | 48 dp high row | Pressed: `statePressed` layer + thumb grows to 28 dp for 120 ms. Focused: 2 dp `focusRing` around track offset 2 dp. Disabled: `disabledContainer` track + `disabledContent` thumb. Loading: not applicable (instant toggle; if async setting, label shows 12 dp ring and switch locked) | Label + optional summary column left, switch aligned inline end; track direction mirrors in RTL (on-thumb moves to inline end) |
| Selection badge (grid) | 24 dp circle `accent` + 16 dp `onAccent` check | Whole tile | Appears when selected; hidden otherwise | Backed by tile outline + tint so not colour-only |

**48 dp check:** every control has a 48 × 48 dp hit area (visual glyph is smaller). RTL: label order and switch thumb mirror.

---

## 9. Bottom sheet and menus

### Modal bottom sheet / menu sheet

| Property | Value |
| --- | --- |
| Container | `surfaceRaised`, top radius 16 dp (`layout.sheet-radius`), max height 90% of available window (scrolls inside), elevation 3, bottom edge follows navigation inset |
| Scrim | `scrim`; dismiss on scrim tap / back / drag down |
| Handle | 32 × 4 dp `outlineStrong` bar, radius full, 8 dp top margin, 8 dp bottom margin, centred (visual only) |
| Padding | 16 dp inline; 16 dp bottom + system inset; title `titleMedium` 16/24 500; optional supporting text `bodySmall` `onSurfaceMuted` |
| Motion | Enter 220 ms translateY 100%→0 with emphasized easing; exit 120 ms; scrim fade 140 ms; reduced motion instant |
| Menu row | 56 dp min height: 24 dp leading glyph (`onSurfaceMuted`), label `bodyLarge` 16/24 `onSurface`, optional trailing metadata; `dangerText` + `danger` glyph for destructive rows; pressed `statePressed`; focused 2 dp `focusRing` inset; disabled `disabledContent`; selected/current option shows check glyph `accentText` + 500 label |
| Grid sheet | 3 × 2 share-style grid of 96 × 96 dp tiles each with 48 dp icon target; not used for overflow menus (lists instead) |

**Menu sheet contents:** long-press context menu (file header 64 dp with glyph, name, meta, then Preview, Copy, Move, Rename, Delete); sort/view sheet; More actions sheet for selection mode. Sheet opens with focus trapped on the title; TalkBack announces "Bottom sheet, <title>".

### Anchored popover menu (wide screens only, pane width >= 480 dp)

Width 280 dp (`layout.menu.widthDp`), radius 12 dp, `surfaceRaised`, elevation 3, 8 dp vertical padding, items 48 dp high, 16 dp inline padding. Anchored to the triggering icon (8 dp below, aligned inline end; flips/shifts to stay inside window). Same row states as menu sheet. On compact widths, use a bottom sheet instead of a popover.

**48 dp check:** rows >= 48 dp (sheet rows 56 dp); drag handle is not the only dismiss target; back and scrim both dismiss. RTL: sheet content mirrors; menu anchor aligns inline end.

---

## 10. Dialog

| Property | Value |
| --- | --- |
| Container | `surfaceRaised`, radius 12 dp (`radius.md`), width `min(400 dp, window − 32 dp)`, padding 24 dp, elevation 3, vertically centred above keyboard/insets |
| Scrim | `scrim`; back cancels (unless a destructive job confirmation is mid-apply — then back is ignored while applying) |
| Title | `headlineSmall` 22/28 600 `onSurface`, max 2 lines |
| Body | `bodyMedium` 14/20 `onSurfaceMuted`, supports inline bold filenames with bidi isolation |
| Custom content | Radio list / conflict rows / text fields with 8 dp gap |
| Actions | Inline-end aligned, 8 dp gap, Text buttons (Cancel first) + Filled or Danger filled for the confirm action; all 48 dp tall; wrap to vertical stack when width < 296 dp or font scale > 1.3x |
| Motion | Enter 160 ms opacity + 0.96→1 scale; exit 120 ms; reduced motion instant |
| Focus | Initial focus on the least destructive safe action (Cancel, or the text field for rename); focus trapped; Escape/back cancels |
| States | Default; pressed/focused per buttons; loading (confirm button shows in-button progress and title/actions lock); disabled confirm (e.g. `Rename` with empty/unchanged pattern, `Extract` without destination); error (inline error text in `dangerText` with `error-circle` glyph at top of actions, dialog stays open); permission (if permission revoked while open, dialog switches to permission card copy); empty not applicable |
| 48 dp check | Every action >= 48 dp tall and min 88 dp wide; radio/choice rows 48–56 dp |

Copy pattern: title states the outcome (`Move 3 items to Trash?`, `Replace existing file?`, `Rename 3 items?`), body explains consequence, confirm button repeats the verb.

---

## 11. Snackbar and inline banners

### Snackbar

- Container: `surfaceInverse`, radius 8 dp, min height 48 dp, elevation 3, max width 560 dp (`layout.snackbar-max`), 16 dp margin from screen edges and above bottom inset / above FAB when present.
- Text: `bodyMedium` 14/20 `onSurfaceInverse`; action label `labelLarge` 14/20 500 `actionInverse`, 48 dp tall target with 12 dp inline padding; optional dismiss icon button 48 dp target `onSurfaceInverseMuted`.
- Duration: 8000 ms when an action is present (undo), 4000 ms plain. Auto-dismiss pauses while TalkBack explores or pointer is over it.
- Motion: enter 180 ms translateY 16 dp→0 + opacity, exit 120 ms; reduced motion instant.
- Behaviour: new snackbar replaces current; queues max 1 action snackbar (undo wins).
- States: default, pressed/focused on action, disabled action (not used), error variant uses `danger` left accent 3 dp + `error-circle` glyph and `onSurfaceInverse` text.
- RTL: action sits inline end; enter from bottom unchanged.

### Inline status banner (non-floating)

Full-width inside content with 16 dp margins, radius 8 dp, 12 dp vertical + 16 dp horizontal padding, 1 dp border in the status tone, `warningSubtle` / `dangerSubtle` / `successSubtle` / `accentSubtle` background with matching `on*Subtle` text, 24 dp leading status glyph, optional trailing text button 48 dp target. Used for low storage, permission revoked explanation, index building, direct-walk notice, Ferry offline, read-only archive notice. Never colour-only: glyph + text always present.

**48 dp check:** snackbar min height 48 dp; action target 48 dp; banner action 48 dp.

---

## 12. Progress bar and progress sheet

### Linear progress bar

| Property | Value |
| --- | --- |
| Track | 4 dp tall (`layout.progressBar.heightDp`), radius full, `surfaceSunken` (on inverse surfaces use `onSurfaceInverse` at 24% opacity); optional `outline` hairline |
| Indicator | Determinate: `accent` fill, width = percent, updates throttled to <= 10/s, no animation on scroll; Indeterminate: 32% wide `accent` segment sweeping 1200 ms linear. Reduced motion: indeterminate becomes static 100% tinted track with numeric status text. Error phase: indicator `danger`, text explains failure. Success phase: indicator `success`; completion noted in text. |
| Labels | Progress bar always paired with a text status or `aria-valuenow`/TalkBack; never the only indication |

### Progress sheet / job panel

- Bottom sheet (modal when opened from job tap or during copy/extract; non-modal minimized bar otherwise): handle + title `titleMedium` (`Moving 3 items`, `Extracting project-assets.zip`, `Receiving from Pixel 8`), 4 dp bar, status line with current file name (truncated, bidi-isolated) and item count, tabular metrics line (`412 MB of 906 MB · 24.8 MB/s · about 20 s left` when available; omit unknown fields rather than inventing), then controls.
- Controls: 48 dp buttons with icon + label: `Pause` / `Resume` (if backend supports pause; otherwise omitted — see operations spec), `Cancel` (text, danger on confirmation). For Ferry per-file list, rows 48 dp with state glyph (pending `clock`, active indeterminate `ferry`/spinner, done `check` successText, failed `error-circle` dangerText, verifying `shield`).
- States: default running; paused (bar stays at percent, label `Paused`, primary control `Resume`); loading/preparing (`Preparing…` skeleton metrics, bar indeterminate); error (`dangerText` headline + recovery `Retry` if resumable); complete (bar `success`, `Done` + `Open folder` if destination known, auto-collapses after 1500 ms? No auto-dismiss of failure; successful sheet collapses to snackbar/checks); cancelled (`Cancelled` + kept-items explanation); permission revoked (pauses job and shows permission-card copy + `Grant access`); low storage/out of space (`Not enough storage` + `Free up space` guidance); offline (Ferry: `Connection lost` + `Retry`).
- Minimised job bar: 48 dp tall row docked above bottom inset with 4 dp progress line along its top edge, status glyph, title + `46%` tabular, tap expands sheet, cancel icon 48 dp. One bar per active job; stacked max 2 then summarized `2 jobs running`.
- 48 dp check: every control is 48 dp tall/wide; job bar 48 dp.

---

## 13. Empty state

Centred block inside the content area: 24 dp top margin (more on tall screens only via flexible spacer, never a fixed hero height), max width 320 dp, 32 dp bottom margin.

- **Illustration:** 96 × 96 dp geometric line drawing built from simple shapes in `outlineStrong` + one `accent` detail (e.g., open folder frame with a dashed insertion outline; archive box with a folded corner; magnifier over a document; trash bin with lid; pair of device rectangles with link line). No emoji, no blobs, no stock clip-art, no animation. Pure decoration: `aria-hidden="true"`.
- **Title:** `titleLarge` 20/28 500 `onSurface`, e.g. `This folder is empty`.
- **Body:** `bodyMedium` 14/20 `onSurfaceMuted`, max 2–3 lines, actionable.
- **Actions:** one filled or tonal button (primary) + optional text button; 48 dp.
- **Variants:** empty folder (`This folder is empty` / `Copy files here or create a new folder.` / `New folder`); empty search (`No matches for “invoice”` / `Check the spelling or try a shorter name.` / `Clear search`); empty trash (`Trash is empty` / `Items you delete appear here for 30 days.` no action or `Back to files`); no devices on Ferry (`No devices found` / ... / `Scan again`); no trusted devices (`No trusted devices yet` / ... / `Open Ferry`); recent empty (`Nothing recent yet` / `Files you open or edit appear here.`).
- **Loading:** never show empty state while a listing is still in flight; show skeleton rows or progressive content. Empty only after `ListingDone` with zero entries.
- **Error / permission:** use Error state or Permission card, not the empty state with tinted colours.
- **48 dp check:** actions follow button rules >= 48 dp.

---

## 14. Loading skeleton

- **List skeleton row:** 56 dp tall, same leading slot 48 dp; 24 dp rounded square glyph block (`skeletonBase`, radius 4 dp), name bar 60% of available text width × 12 dp (radius 4 dp), meta bar 40% × 10 dp 6 dp below; shimmer/pulse is an opacity pulse 0.55–0.85 over 1200 ms on `skeletonBase`→`skeletonHighlight`, only while actively loading. Nothing animates on scroll; reduced motion shows static `skeletonBase`.
- **Grid skeleton tile:** 1:1 block radius 8 dp + 2 text bars (80% and 45%).
- **Metadata skeleton:** inline 10 dp bars replacing size/date on an already-visible row (48 × 10 dp size, 72 × 10 dp date); no pulse on metadata bars once names are tappable? Use static `skeletonBase` to keep scroll calm.
- **Count:** initial folder list shows 8 skeleton rows (or enough to fill viewport), replaced row-by-row by batches; never wrap the whole screen in a blocking spinner.
- **Accessibility:** container `aria-busy="true"` and TalkBack announcement "Loading folder"; after first batch, announce "`invoices`, 24 items" (or "Loading, 24 items so far").
- **Empty/error:** skeleton is removed once real rows or an empty/error state arrives; no skeleton flash for cached listings.

---

## 15. Conflict row (copy, move, extract, restore)

Used inside Conflict dialog or bottom sheet when a destination name exists.

```
[ 64 dp glyph/thumb ]  invoice_2026-03.pdf
                       Existing · 1.2 MB · 12 Mar 2026, 09:14
                       Incoming · 1.4 MB · 14 Mar 2026, 14:22
[ choice list: ( ) Replace existing   (•) Keep both   ( ) Skip this file ]
[ checkbox ] Apply to all 7 remaining conflicts
```

- Container: `surface` with 1 dp `outline` border, radius 8 dp, padding 12 dp, 12 dp gap between header and choices.
- Header: 40 dp thumbnail/type glyph + file name `titleMedium` 16/24 (truncated with extension kept, full name in TalkBack) + two metadata lines `bodySmall` 12/16 with tabular figures; labels `Existing` / `Incoming` are `onSurfaceMuted`; values `onSurface`.
- Keep-both preview line (only when Keep both checked): `Will be saved as “invoice_2026-03 (2).pdf”` in `bodySmall` `onSurfaceMuted`; suffix computed by engine collision rule, never invented client-side.
- Choices: radio rows, min height 48 dp each, 48 dp target; default selection is **Skip this file** (safe, non-destructive). Replace uses `dangerText`? Keep label `Replace existing` with `warning-triangle` glyph in `warningText` and explanatory subline `The existing file will be overwritten.`; not colour-only.
- `Apply to all` checkbox row 48 dp tall, `bodyMedium`; hidden when only one conflict remains; TalkBack label includes remaining count `Apply to all 7 remaining conflicts`.
- Actions: `Skip all`? Primary `Apply` (filled; for destructive replace-only selection label `Replace`), secondary `Cancel` (text). While applying, buttons show in-button progress and lock; error appears inline `dangerText` with `error-circle`.
- RTL: glyph at inline start; metadata mirrors; radio/checkbox labels mirror; suffix preview is bidi-isolated.
- 48 dp check: radio rows 48 dp, checkbox row 48 dp, action buttons 48 dp.

---

## 16. Search field

| Property | Value |
| --- | --- |
| Height | 48 dp (`layout.searchField.heightDp`); grow only via font scale |
| Container | `surfaceSunken`, radius 8 dp, 1 dp `outline` border at rest; focused: 2 dp `focusRing` + `surface` background; error: 2 dp `danger` border + `error-circle` trailing glyph with helper text |
| Padding | 12 dp inline start/end, 8 dp gap; leading `search` glyph 20 dp `onSurfaceMuted`, trailing `clear` icon button 48 dp target (appears when query non-empty) |
| Text | `bodyLarge` 16/24 `onSurface`; placeholder `onSurfaceSubtle` (`Search file and folder names`); cursor `accent`; selection highlight `accentSubtle` |
| Scope row | Optional breadcrumb/scope chip below field: `in Internal storage` with 48 dp dismiss/target, or `This folder` toggle chip |
| States | Default; focused; pressed (container `statePressed`); disabled (not used — search hidden if unavailable); loading (12 dp indeterminate ring replaces search glyph while a direct-walk query runs; results keep previous list dimmed? No: keep previous results with status bar text `Searching…`); empty (empty-state variant below field); error (`dangerText` inline: `Search couldn't start. Try again.` + `Retry` 48 dp); permission (index needs all-files access: inline permission card below field with `Allow access`; direct walk of granted folder still works); scanning (index building status strip under field with 4 dp progress bar and numeric count) |
| Behaviour | Debounce input 120–180 ms; IME action Search runs immediately; back clears query first, then exits search; Enter opens first result? No — keep list focus; TalkBack announces result count `12 results for invoice` |
| 48 dp check | Field 48 dp, leading/trailing icons 48 dp targets; clear button only visible when tappable |

---

## 17. Permission card

Inline card for onboarding, Home, browser revoked state, Search index permission, and Ferry nearby permission.

- Container: `surface` (or `surfaceRaised` on `background`), 1 dp `outline` border, radius 12 dp, padding 16 dp, width min(400 dp, container − 32 dp). Not floating; no shadow.
- Anatomy: 32 dp status glyph in a 48 dp square tonal badge (`warningSubtle` + `warningText` glyph, or `accentSubtle` + `accentText` for informational access request); title `titleMedium` 16/24 500 `onSurface`; body `bodyMedium` 14/20 `onSurfaceMuted`; actions row: primary 48 dp button + secondary text button, wrap vertically at narrow widths.
- Variants:
  - **Request all-files access:** title `Allow access to all files`; body explains why + what is read; primary `Allow all files access` (opens system settings), secondary `Choose folders instead`.
  - **SAF/folder access explanation:** title `Use folders instead`; body `Pick folders to grant access. RustyFiles can browse and edit files inside those folders only.`; primary `Choose folders`.
  - **Denied:** title `All files access is off`; body `You can still browse folders you grant access to, or open Android settings to allow all files access.`; primary `Open settings`, secondary `Choose folders`.
  - **Revoked:** uses `lock` glyph and `dangerSubtle`/`danger` badge; title `Access revoked`; body `RustyFiles no longer has access to this folder. Re-grant access to continue.`; primary `Grant access`, secondary `Choose another folder`.
  - **Read-only location:** `info` glyph, accent badge; title `This location is read-only`; body `You can browse, search and preview files here, but changes aren't allowed.`; action `OK`? Use `Dismiss` as text button.
- States: default; pressed/focused on actions; loading (primary button shows in-button progress `Opening settings…`); disabled (secondary unavailable while system dialog open); error (body prepends `dangerText` line with `error-circle`, e.g., `Couldn't open Android settings. Open Settings > Apps > RustyFiles > Special access manually.`).
- RTL: badge and glyph sit inline start; actions mirror; text wraps.
- 48 dp check: glyph badge not interactive; all buttons 48 dp tall.

---

## 18. App bars, selection bar, settings rows and text fields

### Top app bar

- Height 56 dp (`layout.top-app-bar`), `surface` background (edge-to-edge under status bar inset), 1 dp `outline` bottom divider only when content scrolls underneath; no shadow.
- Layout: leading 48 dp icon button (or back), flexible title/breadcrumb (`titleMedium` 16/24 500), trailing 48 dp icon buttons with 4 dp end margin; content padding 8 dp start when leading is absent.
- Browser variant embeds the breadcrumb (§6); secondary screens use a plain truncated title.
- States: default; scrolled (hairline divider + `surface` becomes opaque over content); selection mode replaced by selection bar; disabled/loading per trailing actions; error not shown in bar (use banner); RTL mirrors leading/trailing.

### Selection bar (replaces top app bar in selection mode)

Height 56 dp, `surfaceRaised` background, 1 dp `outline` bottom divider, elevation 1. Layout: `close` 48 dp (`Clear selection`, TalkBack "Clear selection"), count `titleMedium` `3 selected` flexible with end ellipsis, then actions as 48 dp icon buttons: compact width shows `copy`, `move`, `trash`, `more-vertical` (overflow opens actions sheet: `Rename` when 1 selected, `Select all`, `Clear selection`); pane widths >= 600 dp may show labels next to icons if space allows (text button style with 20 dp icon). Every icon has a content description; destructive `trash` uses `dangerText` icon when selection exists. Selected count updates live; if selection becomes empty, revert to top app bar (140 ms crossfade, no layout slide). 48 dp targets all actions.

### Settings / info row

56 dp min height (grows with wrapping), 16 dp inline padding (full-bleed hairline divider `outline` inset 16 dp inline start), 24 dp leading glyph optional, title `bodyLarge` 16/24 `onSurface`, summary `bodySmall` 12/16 `onSurfaceMuted` (max 2 lines), trailing control: switch 48 dp target, value text `bodyMedium` + `chevron-end` 16 dp (mirrors in RTL), or radio/check. Pressed: `statePressed` row layer; focused: 2 dp inset `focusRing`; disabled: title/summary `disabledContent` and trailing locked with reason in summary (e.g., `Available on Android 12 and later`); loading: trailing 16 dp ring or skeleton 60 × 10 dp bar. Group headers: 32 dp tall, `labelMedium` 12/16 500 `accentText` (or `onSurfaceMuted`), 16 dp inline padding, non-interactive. Full-width list, no cards.

### Text field (rename, new folder, pattern, password, device name)

Height 48 dp (min), `surfaceSunken` bg, radius 8 dp, 1 dp `outlineStrong` border, 12 dp inline padding, `bodyLarge` 16/24 `onSurface`, label above (`labelMedium`, `onSurfaceMuted`), helper/error below (`bodySmall`; error uses `dangerText` + `error-circle` 16 dp). Focused: 2 dp `focusRing` border + `surface` bg. Trailing icons (clear, show/hide password) 48 dp targets. Disabled: `disabledContainer` + `disabledContent`. Error: 2 dp `danger` border + message; preserves input. Loading: trailing 16 dp ring; input locked. All fields 48 dp tall; RTL mirrors alignment and trailing icons.

---

## 19. Illustration and glyph rules

- **Custom set only:** 24 × 24 viewBox, 1.75 stroke, round caps/joins, consistent 2 dp corner curvature. Use only glyph names listed in `tokens.json → icon.actionGlyphs` and file-family glyphs.
- **File-family glyphs:** folder and archive use `accentText`; image, video, audio, document, sheet, slides, code, apk, font, unknown use `onSurfaceMuted`; selected/emphasis uses `onSurface`; disabled `disabledContent`; preview uses `onPreview`.
- **Empty/onboarding illustrations:** compose 24 dp glyph geometry into 96–160 dp line art using `outlineStrong` strokes and at most one `accent` shape; no faces, mascots, blobs, emoji, gradients, glass or glow.
- **Brand mark:** squared folder outline with rust `signature` fill tab/notch; used on Home header and onboarding at 32–48 dp, never as a giant splash animation.

---

## 20. Component state matrix (summary)

| Component | Default | Pressed | Focused | Selected | Disabled | Loading | Empty | Error | Permission |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Button | yes | yes | yes | n/a (segmented) | yes | in-button | n/a | inline text | lock action if needed |
| Icon button / FAB | yes | yes | yes | toggle variant | yes | ring | n/a | n/a | hidden where inapplicable |
| File list row | yes | yes | yes | fill+bar+check | read-only rows | skeleton / meta bars | list-level | entry `Unknown` / state | read-only + card |
| Grid tile | yes | yes | yes | outline+badge | yes | thumb skeleton | grid-level | glyph fallback | read-only + card |
| Breadcrumb | yes | yes | yes | current segment | n/a | optimistic path | n/a | n/a | path menu still available |
| Tabs / chips | yes | yes | yes | active bar/check | yes | ring on tab | strip hidden | tab error glyph | lock on tab |
| Checkbox / radio / switch | yes | yes | yes | check/dot/thumb | yes | async row ring | n/a | n/a | n/a |
| Bottom sheet / menu | yes | yes | yes | current option check | yes | inline row ring | sheet-level | inline row text | permission row/card |
| Dialog | yes | yes | yes | radio choices | confirm disabled | confirm ring | n/a | inline error text | card copy |
| Snackbar / banner | yes | yes | yes | n/a | n/a | n/a | n/a | error variant | permission card variant |
| Progress bar / sheet | yes | yes | yes | n/a | controls hidden | preparing | n/a | error + retry | pause + card |
| Empty state | yes | yes | yes (action) | n/a | action disabled | never while loading | variant | replaced by error | replaced by card |
| Skeleton | animating/static | n/a | n/a | n/a | n/a | itself | replaced | replaced | replaced |
| Conflict row | yes | yes | yes | choice checked | apply-all disabled at 1 | applying lock | n/a | inline error | permission card |
| Search field | yes | yes | yes | n/a | hidden | ring + status | empty state below | inline error | card below |
| Permission card | request/denied/revoked/read-only | yes | yes | n/a | secondary busy | action ring | n/a | inline error | itself |
| Settings row | yes | yes | yes | checked/selected | locked + reason | trailing ring | n/a | inline summary error | permission row/card |

---

## 21. 48 dp touch-target audit

| Interactive element | Specified target | Tokens used | Result |
| --- | --- | --- | --- |
| Button / dialog action / sheet action | 48 dp height, min 88 dp width | `layout.button.heightDp`, `layout.bottomSheet.actionHeightDp`, `layout.dialog.actionHeightDp` | PASS |
| Icon button (toolbar, tab close, search clear, sheet close, job cancel) | 48 × 48 dp | `layout.iconButton.targetDp` | PASS |
| List row | 56 dp min height (compact two-line, standard, wide) | `layout.listRow.minHeightDp` | PASS |
| List checkbox | 48 × 48 dp slot | `layout.listRow.leadingSlotDp`, `layout.checkbox.targetDp` | PASS |
| Grid tile | whole tile, min width 112 dp, height >= 144 dp | `layout.grid.minTileWidthDp` | PASS |
| Breadcrumb segment / overflow | 48 dp height; 48 × 48 overflow | `layout.breadcrumb.heightDp` | PASS |
| Tab / tab close / new tab | 48 dp height; 48 × 48 close/new | `layout.tabItem.heightDp`, `closeTargetDp` | PASS |
| Filter chip / segmented option | 48 dp touch height, 48 dp segment height | `accessibility.touchTargets` | PASS |
| Radio / checkbox row | 48 dp row | `accessibility.touchTargets.checkbox` | PASS |
| Switch | 48 dp row height, 52 × 32 visual track | `layout.switch.targetHeightDp` | PASS |
| Search field + clear | 48 dp field; 48 dp clear target | `layout.searchField.heightDp` | PASS |
| Menu / sheet row | 56 dp (menu min 48 dp) | `layout.bottomSheet.actionHeightDp`, `layout.menu.itemHeightDp` | PASS |
| Snackbar action | 48 dp | `layout.snackbar.actionHeightDp` | PASS |
| FAB | 56 × 56 dp | `layout.fab.sizeDp` | PASS |
| Progress sheet controls | 48 dp | `layout.bottomSheet.actionHeightDp` | PASS |
| Settings row / trailing switch | 56 dp row; 48 dp switch | `accessibility.touchTargets.switch` | PASS |
| Conflict radio / apply-all | 48 dp row | `accessibility.touchTargets.checkbox` | PASS |

All values are design specifications; `node design/tools/verify_tokens.mjs` checks that every entry in `accessibility.touchTargets` is >= 48 dp and that preview CSS stays in sync with tokens.

---

## 22. Copy conventions

- **Tone:** direct, specific, calm. State what happened and what the user can do next. No exclamation marks, no marketing adjectives, no jokes.
- **Sentence case** for buttons, titles, labels, snackbars: `New folder`, `Move to Trash`, `Keep both`, `Apply to all`, `Turn on index`, `Open folder`.
- **Vocabulary:** `Trash` (never "Recycle Bin"), `All files access`, `Folder access` for SAF (technical name only in Settings/About), `Name index`, `Ferry`, `Internal storage`, `SD card`, `USB drive`, `Preview`, `Extract`.
- **Dates:** `14 Mar 2026` in rows/columns; `14 Mar 2026, 14:22` in details, conflicts and metadata. **Sizes:** binary units with one decimal for MB/GB (`4.2 MB`, `1.28 GB`), whole KB (`820 KB`). Use tabular figures.
- **Counts:** `1 item` / `3 items`; `3 selected`; never "3 item(s)".
- **Errors:** what failed + why (when known) + recovery: `Couldn't open this folder. The storage may be busy or disconnected.` [Retry]. Never show raw OS codes as the only message; put technical codes under a collapsible `Technical details` row if needed.
- **File names in copy:** wrap in typographic quotes where helpful (`“invoice_2026-03.pdf”`) and isolate with bidi controls in mixed-direction strings.
- **Accessibility labels:** start with the action/object, include state and type: `Sort and view`, `More actions`, `New folder`, `Clear selection`, `Close tab Download`, `Pause transfer`. Do not prefix with "Button".


