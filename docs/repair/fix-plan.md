# Fix Plan (file-partitioned work packages)

Ground rules for every edit subagent: edit ONLY the listed files; do NOT run cargo/gradle/any build
(builds are serialized in the main session); use `Theme.*` palette functions from
`crates/rfa-ui/ui/theme.slint` (never hardcoded hex for chrome, no blue #3B82F6/#E0E7FF/#2563EB —
orange is the accent); preserve existing layout structure and features; keep `AppActions.action`
names/args as in `crates/rfa-ui/UI_CONTRACT.md`; use `read`/`edit`/`write` tools; report a short
list of changed lines.

## WP-S1 `ui/widgets.slint` + `ui/app.slint` (kit + shell)
- Replace every hardcoded color in `widgets.slint` with `Theme.*`:
  RfButton (primary=accent/onAccent, tonal+accent=accentSubtle/onAccentSubtle, outline border
  outline + text accentText, ghost text accentText, danger/danger-tonal=dangerSubtle/onDangerSubtle,
  disabled=disabledContainer/disabledContent, pressed=accentPressed for primary else pressed()),
  IconButton (active accentSubtle, danger dangerSubtle, icon ink / onAccentSubtle / dangerText,
  disabled disabledContent, hover Theme.hover(), pressed Theme.pressed()),
  RfTextField (surfaceRaised, disabledContainer, border accent on focus else outline, text ink,
  placeholder+icon inkMuted, selection-background-color accent),
  ToggleSwitch (checked accent else outline, knob surfaceRaised),
  ButtonItem (selected accentSubtle / onAccentSubtle, else inkMuted),
  Segmented (surfaceSunken), SectionLabel (inkMuted), EmptyState (icon inkMuted, title ink, detail inkMuted).
- `app.slint`: replace hardcoded colors with Theme.* (bg(), surface(), ink(), divider(), accent…),
  keep bindings to `Theme.dark` / `Theme.dynamic`.

## WP-S2 `ui/browser.slint` (phone layout + selection bar + menus)
- `SelectionAction` (lines ~12-53): remove `width: 100%`/`height: 100%`; inside the phone bottom
  action bar's HorizontalLayout each button must share width equally (`horizontal-stretch: 1`),
  height 48px, and the bar must show all 4 actions (Copy, Compress, Send, Trash) without clipping.
- Phone header/crumbs/sort row: remove `alignment: center` on outer HorizontalLayouts that have
  expanding spacers; left-align title/crumbs/sort controls.
- List row layout: rows must start at padding-left (checkbox column fixed width, then chip, then
  name column taking remaining width).
- More-menu popups (lines ~629-677, ~728-779, ~1312-1383): do not declare popup inside the header
  HorizontalLayout; position as overlay anchored to the right edge (x: parent.width - popup.width,
  y: header height) so it is not squeezed; popup height keyed to actual row count (selected count
  for selection menu, 4 for sort menu); dividers use `height: 1px; y: parent.height - 1px`
  (in a VerticalLayout just put a 1px Rectangle) instead of `y: parent.width - 1px`.
- Replace hardcoded colors in browser.slint with `Theme.*` equivalents (ink, inkMuted, surface,
  surfaceRaised, divider, selectionFill, accent, accentSubtle, onAccentSubtle, danger*, outline,
  hover/pressed, scrim, disabled*). Keep VM chip colors (`node.chip-bg` / `node.chip-fg`) as-is.
- `conflict-apply-all` etc. unchanged. Do not change action names/args.

## WP-S3 `ui/sidebar.slint` + `ui/topbar.slint`
- Sidebar Settings row: ensure `clicked` emits `AppActions.action("navigate", "settings", "", false)`;
  every nav item emits navigate(route) and binds active state from `VmStore.vm.route` (not static).
- Replace hardcoded colors with Theme.* (surface, ink, accentSubtle, onAccentSubtle, divider, hover…).
- TopBar / PhoneHeader: left-aligned titles, Theme.* colors, no blue.

## WP-S4 `ui/home.slint` + `ui/collections.slint` + `ui/settings.slint`
- Replace hardcoded light/blue colors with Theme.* (bg, surface, ink, inkMuted, accent, accentText,
  accentSubtle, onAccentSubtle, danger*, purple secondary only where tokens map to secondary).
  Selection segments (theme/density etc.) must use accentSubtle/onAccentSubtle, not lavender/blue.
- Ensure active/checked state reflects VM (settings.theme etc.).
- Keep all action names/args.

## WP-S5 `ui/modals.slint`, `ui/preview.slint`, `ui/inspector.slint`, `ui/operations.slint`,
`ui/ferry.slint`, `ui/remote.slint`, `ui/types.slint`
- Replace hardcoded colors with Theme.*; fix layout issues found by audit (centered header
  HorizontalLayouts with spacers, `width: 100%` inside horizontal layouts, popups in horizontal
  layouts, `y: parent.width` dividers, tap targets < 44px, missing a11y labels on icon-only buttons).
- `types.slint`: keep API (only fix if a color default is hardcoded light).

## WP-R1 Rust `src/vm.rs`, `src/store.rs`, `src/ops.rs`
1. Add `pub(crate) fn plural(n: usize, singular: &str, plural: &str) -> String` (or
   `count_label(n, singular, plural)`) and use at vm.rs:71,265,380,515,800,929,1083,1171,1173,
   1213,1220,1232 and store.rs:595,753,1270,1281,1295, ops.rs:360,437 (singular branch where
   already present stays; only plural wording fixed). Replace "item(s)" literals with real plural.
2. `store.rs` `"select-all"`: resolve pane from `arg` (`pane_ref(arg)` where arg=="secondary" else
   active) and select that pane's children via `list_children` using that pane's `location_id`.
   Archive browsing (location_id starts with "archive:" or pane.archive_sub non-empty): select the
   visible archive entry ids if available; if not representable, leave selection unchanged and
   show snackbar "Select all is unavailable in archives".
3. `store.rs` `"sel-rename"`: if `!arg.is_empty()` rename that single node (`start_rename(&[arg])`);
   else if `flag` force bulk modal on active pane selection; else use active pane selection.
4. `ops.rs` `is_valid_node_name`: `trimmed.chars().count() > 200`.
5. `vm.rs` `is_dark`: ThemeMode::Dark => true, Light => false, System => follow an explicit
   system-dark input; if none exists, add `pub fn is_dark_with_system(state, system_dark: bool)`
   and keep `is_dark` as Dark=>true, Light=>false, System=>false (documented fallback, do not treat
   System as dark silently). Update callers/tests.
6. Add unit tests covering: plural(1)/plural(2) and the fixed display strings, select-all on
   secondary pane, sel-rename single node id, name length with multibyte chars (e.g. 201 chars
   rejected, 200 accepted), theme dark/system mapping.
