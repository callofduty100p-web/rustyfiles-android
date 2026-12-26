# Slint UI Audit Defects

## 1. Layout Defects

- **modals.slint:37** — `alignment: center` on HorizontalLayout in snackbar containing expanding text with `width: parent.width - (has-action ? 100px : 0)`. Text is centered in snackbar, which should left-align messages.
  > *Why wrong*: Center-aligning expanding text in a bottom toast creates visual confusion; users read snackbar messages left-to-right starting from the start.
  > *Minimal fix*: Change to `alignment: start` or remove the centering constraint.

- **preview.slint:70** — `width: 120px` fixed width on zoom-control Rectangle in top bar. Does not adapt to window resizing; overflows or leaves gap on narrower displays.
  > *Why wrong*: Fixed pixel width breaks responsive behavior; the 120px assumes a specific width range that may not hold.
  > *Minimal fix*: Use `width: parent.width * 0.15` or remove the fixed width to let contents size naturally.

- **preview.slint:297** — `width: 48px` fixed width for line-number column in text/code preview ScrollView. Does not adapt; causes overflow or excessive whitespace on narrower windows.
  > *Why wrong*: Fixed 48px ignores the parent width context; on a 360px-wide viewport this is 13% and may not scale.
  > *Minimal fix*: Use `width: 48px` only if truly constant, otherwise make it percentage-based or relative.

- **preview.slint:588** — `width: 200px` fixed width in binary preview section. Does not adapt to available space.
  > *Why wrong*: Fixed 200px is close to the 360-412px modal range; on narrower layouts it causes horizontal overflow or truncation.
  > *Minimal fix*: Use `width: min(parent.width - 48px, 200px)` or make it responsive.

- **ferry.slint:332** — `width: 210px` fixed width on Visibility Segmented control. Does not adapt; overflows on devices narrower than 210px + padding.
  > *Why wrong*: Fixed 210px is too rigid for a UI that runs on phones (360-412px typical width); segment overflows or gets cut off.
  > *Minimal fix*: Use `width: min(210px, parent.width - 32px)` or make it responsive to parent.

- **operations.slint:72** — `x: parent.width - 110px` fixed x-position for progress bar in JobRow. Does not adapt; progress bar can be cutoff or leave gap on narrower rows.
  > *Why wrong*: Fixed-from-right positioning assumes minimum width; on widths < 110 + content the bar clips or misaligns.
  > *Minimal fix*: Use `x: parent.width - progress_bar_width - margin` or make it percentage-relative.

- **operations.slint:118** — `x: parent.width - 100px` fixed x-position for action buttons (Pause/Resume/Cancel) in JobRow. Same adaptive failure.
  > *Why wrong*: Buttons positioned fixed from right overflow on narrow job rows; Cancel button can be cut off.
  > *Minimal fix*: Use `x: parent.width - buttons_total_width - spacing` or flow buttons naturally.

- **ferry.slint:198** — `width: 28px` on remove-button AppIcon in QueuedRow. Tap target below 44px minimum; users may fail to hit on touch.
  > *Why wrong*: 28px is well below the 44px FTC (Finger Touch Click) recommendation; error rate high on touch devices.
  > *Minimal fix*: Increase to `size: 44px` or add a larger TouchArea wrapper.

## 2. Hardcoded Colors Violating Orange Palette

- **ferry.slint:92** — `background: #E0E7FF`. This light blue/lavender has no place in an orange-palette UI; violates the orange accent rule.
  > *Hex*: `#E0E7FF`
  > *Why wrong*: #E0E7FF is a M3 blue-gray (secondary container), not an orange tone. The theme defines orange accents at `#FF9800`/`#EF6C00`.
  > *Minimal fix*: Replace with `Theme.divider()` (light: `#EBE7EF`) or `Theme.surface()` depending on intent; or use orange family `Theme.accentSubtle()`.

No other focus files contain the blue violation hexes `#3B82F6`, `#E0E7FF`, or `#2563EB`. Other hardcoded colors (e.g., `#6B7280`, `#E5E7EB`) are grays within the orange theme ecosystem and do not violate the palette.

## 3. Callbacks/Actions Mismatches & Missing Handlers

- **preview.slint:111** — `IconButton { icon: "info"; ... clicked => { /* Info drawer handled by Rust if needed */ } }`. Emits no `AppActions.action()` call; click handler is a comment-only stub.
  > *Issue*: Control with no emitted action; info drawer may never receive the signal.

- **preview.slint:230** — `RfButton { text: "Play preview"; ... clicked => { /* Visual only */ } }`. No `AppActions.action()` emitted; "Visual only" is not a real handler.
  > *Issue*: Button appears functional but does nothing; user expectation mismatch.

- **modals.slint:62-66** — Action button inside snackbar `TouchArea { width: parent.width; height: parent.height; clicked => { AppActions.action("snackbar-action", ..., false); } }`. The action name `"snackbar-action"` must be verified against `UI_CONTRACT.md`; if the contract uses a different verb (e.g., `"snackbar-confirm"`), this is a contract violation.

- **modals.slint:438-444** — Conflict "Apply to all" `AppActions.action("conflict-apply-all", ..., !VmStore.vm.conflict.apply-to-all)`. The fifth parameter `!VmStore.vm.conflict.apply-to-all` is a boolean flag, but action contracts may expect a simple string ID; verify contract signature.

## 4. Text/Pluralization & Accessibility

- **modals.slint:421** — `"Valid: " + VmStore.vm.bulk.valid-count`. When count is 1, displays `"Valid: 1"` — acceptable English, but if the UI pattern expects `"1 item"` style, this is a pluralization gap.
- **modals.slint:422** — `"Errors: " + VmStore.vm.bulk.error-count`. Same consideration; `"1 errors"` is grammatically incorrect if ever displayed.

- **preview.slint:271** — `"UTF-8 · " + VmStore.vm.preview.lines.length + " lines"`. When `lines.length` is 1, displays `"1 lines"` — grammatically incorrect. Should use pluralization: `"1 line"` vs `"N lines"`.
  > *Fix*: Add ternary: `+ (lines.length == 1 ? " line" : " lines")`.

- **topbar.slint:81-82** — `IconButton { icon: ""; size: 36px; icon-size: 18px; label: VmStore.vm.preview.zoom-label; }`. Icon-only button (empty icon "") with text label; ensures accessibility but verify the empty icon doesn't break screen readers.

- **modals.slint:31** — Snackbar `TouchArea { width: parent.width; height: parent.height; }` has no explicit `accessibility-label`; screen readers announce the touch area but not the dismiss intent clearly.
