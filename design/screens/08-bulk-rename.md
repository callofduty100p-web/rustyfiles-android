# Screen 08 — Bulk rename (and shared rename rules)

**Surfaces:** single rename dialog (summary here; used from Screen 03/05), bulk rename screen/dialog with live preview for 2+ selected items, rename result snackbar, partial failure summary.
**Entry:** selection mode → More actions → Rename (1 item → single rename dialog; 2+ → bulk rename); long-press context menu → Rename; Settings? no. **Tokens:** `surface`, `surfaceRaised`, `surfaceSunken`, `onSurface`, `onSurfaceMuted`, `onSurfaceSubtle`, `accent`, `onAccent`, `accentPressed`, `accentSubtle`, `accentText`, `onAccentSubtle`, `outline`, `outlineStrong`, `focusRing`, `danger`, `dangerText`, `dangerSubtle`, `warningSubtle`, `warningText`, `successSubtle`, `successText`, `skeletonBase`, `scrim`, `radius.sm/md/lg`, `elevation 3`, motion `press 120`, `stateChange 140`, `sheetEnter 220`, `snackbar 180`, type `headlineSmall/titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium/codeSmall`.

## A. Single rename dialog

Title `Rename`; context line `in Download / invoices` (`bodySmall onSurfaceMuted`); 48 dp text field prefilled with the stem, extension shown as a locked suffix chip inside the field row (`.pdf` in `onSurfaceMuted` on `surfaceSunken`); below: checkbox/switch row 48 dp `Include extension` (default off; when on, field contains the full name and no suffix chip). Helper text switches to inline error (`dangerText` + `error-circle`). Actions `Cancel` (text) / `Rename` (filled, disabled if unchanged or invalid). States follow `components.md §10` / `§18`.

### Shared name validation (single and bulk)

| Rule | Message | Timing |
| --- | --- | --- |
| Empty / whitespace only | `Enter a name` | On confirm attempt and live after first edit; `Rename`/`Apply` disabled |
| Invalid characters `/ \ : * ? " < > |` or control chars (U+0000–U+001F) | `Names can't include / \ : * ? " < > |` | Live |
| Trailing dot or space; leading space | `Names can't end with a dot or space` (trim leading space silently? Spec: trim trailing  spaces/dots and show helper `Removed trailing space`) | Live |
| Name exceeds 255 UTF-8 bytes | `This name is too long. Shorten it by N characters.` | Live |
| Existing name in same folder (case-insensitive per backend rules; exact match always) | `A file or folder named “march.pdf” already exists.` | Live; blocks confirm |
| No change | No message; confirm disabled / `Apply` disabled when no names change | Live |
| Hidden file (`.nomedia`) | Allowed; `Include extension` treats leading dot as part of name (no stem) | — |

Names are validated by a shared pure-Rust helper in `rfa-ui`/`rfa-core`? Implementation owned by WP-9; rules documented here. Unicode normalization: do not silently normalize; compare using backend-provided name set from the current listing; if backend rule unknown, rely on engine `rename` error mapping (`AlreadyExists` → duplicate message).

## B. Bulk rename layout wireframe (360 × 640 dp; full-screen sheet over dimmed browser)

```
┌──────────────────────────────────────────┐
│ [×] Rename 42 items                       │ 56 app bar (sheet-style)
│──────────────────────────────────────────│
│ Pattern                                  │ labelMedium muted
│ ┌────────────────────────────────────┐   │ text field 48, focused
│ │ Holiday_{n}                        │   │ bodyLarge; cursor accent
│ └────────────────────────────────────┘   │
│ Use {n} for number, {name} for old name, │
│ {ext} for extension. Insert chips:       │
│ [ {n} ] [ {name} ] [ {ext} ] [ {date} ]  │ chips 48 touch / 32 visual
│                                          │
│ Numbering                                │ labelMedium
│ Start [ 1 ]  Step [ 1 ]  Digits [ 3 ]    │ three fields 48 + gap 8
│                                          │
│ Find / replace (optional)                │ labelMedium
│ Find     [ IMG_ ]                        │ 48
│ Replace  [ Holiday_ ]                    │ 48
│ [ ] Match case                           │ 48 row
│                                          │
│ PREVIEW · 42 files                       │ labelMedium, sticky
│ ┌────────────────────────────────────┐   │
│ │ IMG_20260314_142233.jpg        →   │   │ old bodySmall muted
│ │ Holiday_001.jpg                    │   │ new bodyMedium onSurface (500)
│ │ IMG_20260314_142255.jpg        →   │   │
│ │ Holiday_002.jpg                    │   │
│ │ IMG_20260314_142301.jpg        →   │   │
│ │ Holiday_003.jpg                    │   │
│ │ ...                                │   │ list scrolls inside preview
│ └────────────────────────────────────┘   │
│ [warning] 1 name already exists. Change  │ inline warning block
│ the pattern or numbering.                │
│                                          │
│                 [ Cancel ]  [ Rename 42 ]│ bottom bar 56 + inset
└──────────────────────────────────────────┘
```

- **Pattern rules:** tokens `{n}` (number), `{name}` (original stem), `{ext}` (extension without dot; when `Keep extension` is on, extension is appended automatically and `{ext}` is only allowed at the end). Default pattern `{name}_{n}`? For bulk rename of photos, default `{name}` would produce no change; default pattern `{name}_{n}` with numbering start 1, step 1, digits 3 → `IMG_20260314_142233_001.jpg` (long but valid). Better default pattern `{name}` and let user edit? Preview shows no changes until pattern includes `{n}` or find/replace. Spec default: pattern `{name}_{n}`, digits 3, start 1, step 1; preview immediately shows changes; example copy uses `Holiday_{n}`. `Keep extension` is a switch default on (48 dp row); when on, `{ext}` chip disabled with helper? Simpler: chip inserts `{ext}` only when Keep extension is off. Explain in helper text line under pattern: `Extension is kept automatically.` when on; when off, user must include `{ext}` or extension is dropped with warning? Spec: when Keep extension off, extension is not auto-appended; pattern `{name}_{n}` would remove extension and trigger warning `Files will have no extension.`? Allow but warn? Simpler product decision: Keep extension toggle off lets user include `{ext}`; if pattern lacks `{ext}` and original files have extensions, show warning `Pattern doesn't include {ext}. Files will be saved without an extension.` with Apply still enabled? That's risky; disable Apply until `{ext}` is present or warning acknowledged? Keep safe: show warning inline and require switching Keep extension on or adding `{ext}`; Apply disabled while this warning is active. Good.
- **Numbering fields:** Start (integer ≥ 0, default 1), Step (integer ≥ 1, default 1), Digits (1–9, default 3). Invalid values show inline error (`Start must be 0 or more`, `Step must be 1 or more`, `Digits must be between 1 and 9`) and Apply disabled.
- **Find / replace:** applies to the original full name (including extension? Spec: applies to the generated name after pattern? Predictable rule: Pattern builds the new name; Find/Replace applies to the result of the pattern. When pattern is just `{name}` (no numbering), Find/Replace on original stem/name works as expected. Document in helper: `Find and replace runs after the pattern.` Alternative common UX: find/replace transforms original name before pattern — too complex. We'll define clearly: new name = apply Find→Replace to the pattern result (before auto-extension? after? Apply to the base result before the extension is appended). With pattern `{name}_{n}` and find `IMG_` replace `Holiday_`, token `{name}` already old name containing IMG_, result `IMG_..._001`; replacing `IMG_` → `Holiday_20260314_142233_001.jpg`. Hmm sample preview `Holiday_001.jpg` wouldn't result. Adjust sample consistency: Choose pattern `Holiday_{n}` with no find/replace, OR pattern `{name}` with find `IMG_20260314_` replace `Holiday_` and numbering? Numbering only applies with `{n}`. Let's align preview copy with rules: pattern `Holiday_{n}`, numbering start 1 step 1 digits 3, find/replace empty (optional fields shown with placeholders `e.g. IMG_` / `e.g. Holiday_`). Then preview shows `Holiday_001.jpg`, `Holiday_002.jpg`. Find/Replace optional fields show placeholder text not values. Copy strings mention optional example separately. Good. Helper: `Find and replace runs after the pattern.` If user uses `{name}` with find/replace, works. 
- **Uniqueness/collision detection:** preview marks any generated name that (a) duplicates another generated name in the batch, (b) matches an existing entry in the same folder that is not itself being renamed away in this batch, or (c) equals its own unchanged name (row shows `Unchanged` chip, not an error). Collision rows show `warning-triangle` in `warningText` + inline message `“Holiday_002.jpg” is used twice. Adjust the pattern or numbering.` or `“Holiday_001.jpg” already exists in this folder.`; summary warning above bottom bar; Apply disabled until 0 collisions? For batch swaps (A↔B), engine needs two-phase rename; collisions against existing entries being renamed can be resolved safely by engine, but UI simplicity: only existing entries **not selected for rename** count as collisions; selected entries moving away are fine. State that. Duplicate generated names still block. Case-insensitive comparison on case-insensitive backends: use backend flag? Spec: compare exact + case-folded; flag case-only conflicts with warning `“Holiday_001.jpg” differs only by letter case from “holiday_001.jpg”.` and require confirmation? Keep safe: block on case-insensitive duplicates; note `(verify backend case rules WP-3)`.
- **Preview list:** 56 dp per row? 2 lines old (bodySmall muted, middle-ellipsis keeping extension) → new (bodyMedium onSurface 500); 8 dp vertical padding, hairline divider; scrolls inside 200 dp min/max? Flexible height; preview header sticky `Preview · 42 files` + count `42 files will be renamed` computed. Large selections: preview builds off UI thread in batches; initial state shows skeleton preview rows + `Preparing preview… 1,240 of 5,000` with 4 dp progress bar; fields remain editable (preview debounces 140 ms input; old preview stays dimmed? Keep previous preview visible with small 12 dp ring in header while recomputing).
- **Apply:** bottom bar fixed 56 dp + inset; `Cancel` text (48) + `Rename 42` filled (48). Tap → in-button `Renaming… 18 of 42` (progress on button or inline 4 dp bar above bar; upgrades to progress sheet if > 1.5 s? Simpler: button text updates with count and a 4 dp determinate bar sits atop bottom bar); fields locked. On success: screen closes, list refreshes, snackbar `Renamed 42 items` [UNDO]. Partial failure: keep screen open with result summary panel listing failures (`3 items couldn't be renamed` with reason per row `A file is open in another app.`, `Access was revoked`, `A file or folder named “Holiday_007.jpg” already exists.`), succeeded rows removed from preview? Keep failures list with `Retry failed` and `Close`; list behind refreshed for successes. Undo for partial? Undo renames succeeded items only; snackbar `Renamed 39 items` [UNDO] after closing summary? Keep summary primary `Close` then snackbar `Renamed 39 of 42 items` [UNDO] (if journal supports bulk undo). 
- **Constraint:** selection may span folders? Selection is within one folder (browser selection); bulk rename operates within the current folder. If selection includes entries across different folders? Not possible in v1 UI. Good.

## States

| State | Behaviour / visual |
| --- | --- |
| Default | Pattern `{name}_{n}` prefilled? Wait sample shows `Holiday_{n}`; default is `{name}_{n}`; user edited to `Holiday_{n}`. Dialog/screen layout as wireframed; preview visible; Apply enabled when valid changes exist. |
| Pressed | Chips `statePressed`; fields focus states; rows press only preview rows non-interactive (no press). |
| Focused | Pattern field auto-focused? Focus first field Pattern with keyboard open; field focus 2 dp `focusRing`; insertion chips 48 dp targets; focus order Pattern → chips → Start → Step → Digits → Find → Replace → Match case → Keep extension → Cancel → Rename. |
| Selected | Insert chip not selectable; Match case checkbox check state; preview rows non-selectable; collapsed extension chip visual only. |
| Disabled | `Rename 42` disabled when no changes, collision, invalid numbering, missing extension warning, or during applying; fields disabled during applying with `disabledContainer`; chips still visible disabled. |
| Loading | Preview computing: skeleton rows + header progress text; applying: button `Renaming… 18 of 42` + 4 dp bar; no blocking spinner. |
| Empty | 0 valid items (should not open with <1; if selection vanishes, screen closes). Preview empty because pattern yields identical names: show preview rows marked `Unchanged` and helper `No names will change. Edit the pattern to continue.` Apply disabled. |
| Error | Inline field errors; collision summary block (warningSubtle, `warning-triangle`); apply failure summary panel (`dangerSubtle`, `error-circle`); permission revoked during apply → job pauses/fails for remaining, Revoked permission card replaces bottom bar? Show summary panel + `Grant access` / `Close`; engine error `OutOfSpace` not applicable to rename; `ReadOnly` → `This location is read-only.` panel. |
| Permission revoked | Before opening: Rename unavailable in read-only location (not in menu/disabled). During apply: remaining rows fail with `Access was revoked`; summary shows `Grant access` action + `Close`. |
| Scanning | N/A; preview computation state covers background work. |
| Low storage | Rename does not need extra data space; no banner. |

## Copy strings

- Screen title: `Rename 42 items`; single dialog title `Rename`; context `in Download / invoices`; single suffix chip `.pdf`; checkbox `Include extension`.
- Pattern: label `Pattern`, placeholder `Holiday_{n}`; helper `Use {n} for number, {name} for old name, {ext} for extension.`; chips `{n}`, `{name}`, `{ext}`, `{date}`; auto-extension helper `Extension is kept automatically.`; disabled-extension warning `Pattern doesn't include {ext}. Files will be saved without an extension.`; find helper `Find and replace runs after the pattern.`
- Numbering: `Numbering`, `Start`, `Step`, `Digits`; errors `Start must be 0 or more`, `Step must be 1 or more`, `Digits must be between 1 and 9`.
- Find/replace: `Find / replace (optional)`, `Find`, placeholder `e.g. IMG_`; `Replace`, placeholder `e.g. Holiday_`; `Match case`; helper `Find and replace runs after the pattern.`
- Preview: `Preview · 42 files`, `42 files will be renamed`, `Preparing preview… 1,240 of 5,000`; old/new examples `IMG_20260314_142233.jpg` → `Holiday_001.jpg`, `IMG_20260314_142255.jpg` → `Holiday_002.jpg`, `IMG_20260314_142301.jpg` → `Holiday_003.jpg`; unchanged `Unchanged`; collision `“Holiday_002.jpg” is used twice. Adjust the pattern or numbering.`; existing `“Holiday_001.jpg” already exists in this folder.`; case warning `“Holiday_001.jpg” differs only by letter case from “holiday_001.jpg”.`
- Actions: `Cancel`, `Rename 42`, `Renaming… 18 of 42`, `Retry failed`, `Close`.
- Validation: `Enter a name`, `Names can't include / \ : * ? " < > |`, `Names can't end with a dot or space`, `This name is too long. Shorten it by N characters.`, `A file or folder named “march.pdf” already exists.`
- Result: `Renamed 42 items` [UNDO]; failure `3 items couldn't be renamed` / `A file is open in another app.` / `Retry failed` / `Close`; read-only `This location is read-only.`
- TalkBack: title `Rename 42 items`; preview row reads `IMG_20260314_142233.jpg becomes Holiday_001.jpg`; collision row appended `Error: Holiday_002.jpg is used twice.`; chips `Insert number token`, `Insert old name token`, `Insert extension token`, `Insert date token`; fields announce labels + values.

## Accessibility

- Fields have visible labels (`Pattern`, `Start`, `Step`, `Digits`, `Find`, `Replace`) and helper/error associations; errors use `error-circle` + text and are announced politely when they appear.
- Preview updates are not announced on every keystroke; announce after 500 ms idle or on focus leaving the field: `42 files will be renamed. 1 conflict.`
- Collision/limit summary is a live region; Apply button's `aria-disabled` + explanatory text prevents silent failure.
- Insert chips are buttons with full token names for TalkBack; they insert at cursor position in Pattern.
- 200% font scale: pattern field and chips wrap; Start/Step/Digits stack vertically if three columns don't fit (min field width 88 dp + labels); preview rows grow; bottom bar buttons stack if needed while staying 48 dp. Keyboard (IME) action `Next` moves through fields; `Done` on last field dismisses keyboard, does not auto-apply.
- Apply result announces `Renamed 42 items` via snackbar live region; `UNDO` reachable.

## RTL behaviour

- All labels, fields, chips, preview rows and bottom bar mirror; pattern text can contain RTL/LTR file names — the text field is bidi-aware; tokens `{n}`/`{name}`/`{ext}` stay LTR-isolated; insert chips stay in logical order.
- Preview row old → new: arrow `→` mirrors to `←`? Use a neutral arrow that keeps reading direction: in RTL old appears at inline start (right), arrow points toward inline end (left), i.e. use `chevron-end`/arrow mirrored; old/new block order mirrors. File names are bidi-isolated with extension LTR.
- Numbering fields: numeric values LTR-isolated; Start/Step/Digits order mirrors (Start at inline start/right). Bottom bar actions mirror: `Cancel` before `Rename 42` in reading order (`Rename 42` at inline end/left).
- Inline errors use glyph at inline start; collision text wraps right-aligned.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| App bar close `×` | 48 × 48 dp | PASS |
| Insert chips `{n}`, `{name}`, `{ext}`, `{date}` | 48 dp touch height (32 dp visual container) | PASS |
| Pattern / Start / Step / Digits / Find / Replace fields | 48 dp min height | PASS |
| Match case / Include extension rows | 48 dp min height; 48 dp checkbox target | PASS |
| Preview list | non-interactive; scroll only | n/a |
| Bottom bar `Cancel` / `Rename 42` | 48 dp tall | PASS |
| Failure summary `Retry failed` / `Close` | 48 dp tall | PASS |
| Permission `Grant access` in summary | 48 dp tall | PASS |
| Single rename dialog actions + suffix chip | 48 dp tall buttons; suffix chip non-interactive | PASS |
