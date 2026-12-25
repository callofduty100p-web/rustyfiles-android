# Screen 06 — Tabs, tab switcher and dual pane

**Purpose:** multi-folder work without losing context; adaptive two-pane browsing on wide screens (>= 600 dp), foldables and landscape.
**Tokens:** shared shell tokens; adds `surfaceRaised`, `surfaceSunken`, `outline`, `outlineStrong`, `signature`, `focusRing`, `accentSubtle`, `onAccentSubtle`, `accent`, `onAccent`, `scrim`, radius `sm/md/lg`, elevation `0/1/3`, motion `selection 140`, `sharedAxis 200`, `sheetEnter 220`, type `titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`.

## A. Tabs strip and tab switcher (phones and all sizes)

### Tab strip wireframe (phone 360 × 300 excerpt)

```
┌──────────────────────────────────────────┐
│ status bar inset                         │
│ [places] Internal › Download › invoices  │ 56
│                      [search] [more]     │
│──────────────────────────────────────────│
│ [glyph] invoices × │ [glyph] DCIM × │[+] │ tab strip 48, min 144 / max 208
│ ▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔ │ (3 dp signature bar)│ active tab surfaceRaised + 500
│──────────────────────────────────────────│
│ list / grid content ...                  │
└──────────────────────────────────────────┘
```

- **Rules:** strip hidden with 1 tab; shown with 2+ tabs. Horizontal scroll; new-tab `+` button 48 × 48 dp sticky at inline end; each tab min 144 dp, max 208 dp, height 48 dp; close button 48 × 48 dp inside tab at inline end; active tab `surfaceRaised`, `onSurface` `labelLarge` 500, 3 dp `signature` bar along bottom; inactive `onSurfaceMuted` 400. Tab glyph 20 dp reflects folder/archive/volume/Trash? Tabs are folder locations only (archive paths also allowed). Tab title is folder name (or volume label at root).
- **Overflow of tabs:** tabs scroll; tabs clip cleanly at the strip edge with 8 dp padding (no fade or glass). Long-press a tab opens a 48 dp-row sheet: `Close tab`, `Close other tabs`, `Close tab` and `Close other tabs`.
- **Opening a tab:** folder context menus include `Open in new tab`. The strip `+` button opens a new tab at `Internal storage` root (or the current tab's volume root when known), then the user browses from there.
- **Tab switcher:** tap the tab count? There is no separate switcher button; the strip itself shows all tabs (scrollable). When > 4 tabs, add a trailing 48 dp `tab switcher` icon button after `+`? To satisfy "tab switcher" surface: tapping the tab strip's current tab title? Better: app bar overflow `more` includes `Tabs (5)` opening a bottom sheet list of all tabs with close buttons; plus when > 3 tabs show a leading 48 dp `chevron-down`? Let's define explicit: `+` button; when 4+ tabs exist a 48 dp `tab-switcher` icon button appears at strip inline end before `+`, opening the **Tabs** bottom sheet. The sheet lists tabs as 56 dp rows: type glyph, title `titleMedium`, path `bodySmall muted`, active check glyph `accentText`, close 48 dp icon; header `Tabs` + `Close all` text button (dangerText, disabled when 1 tab, confirmation dialog `Close all tabs?` / `Close 4 tabs` / `Cancel`); footer `New tab` tonal button 48 dp.
- **Per-tab state:** path, scroll anchor index, selection, sort key/dir, view mode (list/grid), listing generation. Only one tab is visible in single-pane; switching tabs cancels background listing of previous tab if still loading? Engine handles generations; UI keeps metadata only (memory budget).

### States for tabs

| State | Behaviour |
| --- | --- |
| Default | Active tab bar + label 500; inactive muted; strip height 48. |
| Pressed | `statePressed` on tab area, close target, `+`, switcher; 120 ms. |
| Focused | 2 dp inset `focusRing` on tab, 48 dp icon buttons show 2 dp ring. |
| Selected | Active tab: 3 dp `signature` bar + `surfaceRaised` + 500 label + TalkBack `selected`. Sheet current tab check glyph. |
| Disabled | Single tab: close button hidden? Keep close disabled? Closing the only tab is allowed if it navigates to Home (then app shows Home). Define: closing last tab returns to Home; close always enabled. `Close all` in sheet closes all tabs and returns Home, so never disabled; confirmation when > 1. No disabled tab state. |
| Loading | Tab whose listing is in flight shows 12 dp inline ring in place of type glyph; TalkBack `loading`. Strip remains interactive; switching away doesn't block. |
| Empty | Strip hidden when 1 tab; Tabs sheet never empty (closing last returns Home). New tab opens a root that may show empty-folder state. |
| Error | Tab shows 14 dp `error-circle` in `dangerText` with TalkBack `failed to load`; swiping/tapping shows the folder error state. Sheet row shows `Couldn't load` subtitle. |
| Permission revoked | Tab shows `lock` 14 dp glyph, tab remains viewable read-only; error state shown in content with Revoked card. |
| Scanning | Progress only inside tab content (not in tab item); no animated tab indicators. |

## B. Dual pane (>= 600 dp)

**Activation:** available whenever window width >= 600 dp (`layout.breakpoints.dualPaneMinDp`), including foldables unfolded and landscape phones/tablets. Default off on compact, available via a 48 dp `dual-pane` toggle in app bar? On >= 600 dp, the app bar shows a `Dual pane` toggle icon button (two rectangles glyph); when enabled, two panes show left/right (inline-start/inline-end), each with its own tab set? Design decision to keep memory low: each pane has one active location; tabs belong to the left/first pane? Better: each pane has its own active tab; the tab strip is per pane and hidden if that pane has 1 tab? That duplicates bars. Simpler and clear: dual pane shows two independent panes, each with a compact 48 dp path bar (breadcrumb + sort/view icon + more icon), and a shared top app bar for global controls (title, dual-pane toggle, search/overflow). Tabs exist per pane in single-pane; entering dual pane: left pane keeps the current tab (active), right pane gets the next tab if one exists or opens at the same volume root? Decide: right pane starts at the last-used secondary location (remembered), default `Internal storage` root. Panes can be swapped via overflow `Swap panes`; active pane indicated by a 3 dp rust bar along the top edge of its path bar plus active label in TalkBack; tapping any row in a pane makes it active. `≥ 600 dp` threshold is a design proposal; verify on foldables in WP-9.

### Wide layout wireframe (1024 × 720 dp, dual pane on)

```
┌──────────────────────────────────────────────────────────────────────────┐
│ status bar inset                                                         │
│ [places] RustyFiles           [dual-pane active] [search] [more]         │ 56
│──────────────────────────────────────────────────────────────────────────│
│ ┌─ inline-start pane ─────────────────────┐│┌─ inline-end pane (active)──┐│
│ │ Internal › Download         [sort][⋮]    │││▔▔▔ 3 dp signature       │││
│ │------------------------------------------│││ SD card › backups [sort][⋮] ││ 48 path bar
│ │ Name            Type  Size  Modified     │││ Name        Type Size Modified││ 32 col header
│ │ [glyph] march   Folder —  12 Mar 2026    │││ [glyph] 2026-03 Folder — 14 Mar││ 56 row
│ │ [glyph] invoice… PDF  1.2 MB 14 Mar 2026 │││ [glyph] photos.tar.zst ZST 1.28 GB 12 Mar││
│ │ [glyph] notes.md MD   4 KB  09 Mar 2026  │││ [glyph] rustydesk_backup Folder — 14 Mar││
│ │ ...                                      │││ ...                         │││
│ │                              [ + FAB ]   │││                    [ + FAB ] │││
│ └──────────────────────────────────────────┘│└─────────────────────────────┘│
│                                       1 dp outline divider                 │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Pane chrome:** each pane owns a 48 dp path bar: breadcrumb segments 48 dp tall (same breadcrumb component, horizontal scroll, current folder at inline end), trailing `sort` 48 dp and `more-vertical` 48 dp icon buttons opening Sort & view / context actions for that pane. No per-pane top app bar stacking; global app bar stays 56 dp.
- **Divider:** 1 dp `outline` vertical between panes, full content height; no drag handle in v1 (pane split fixed 50/50); `Swap panes` in app-bar overflow.
- **Column adaptation:** each pane re-evaluates variants by its own width (~512 dp at 1024 window → standard single-line with Size + Modified; at 600 window each pane ~300 dp → compact two-line rows). At 1280 window panes ~640 dp → still standard; wide (Type + Size + Modified) appears at pane >= 720 (window >= 1456 incl. divider). Good.
- **Operations across panes:** long-press / selection in active pane; `Move`/`Copy` destination picker defaults to the inactive pane's current location with a quick action `Copy to other pane`? Spec: destination sheet shows `Other pane` shortcut row (`SD card / backups`) above recents/locations; moving copies from active to inactive pane. After completion both panes refresh (watcher/ops event). Active pane never changes silently.
- **FAB:** one FAB per pane, bottom inline-end of each pane (56 dp, margin 16 dp from pane edges/insets? Pane-local FAB inside each pane at its bottom inline-end, 16 dp from divider and bottom). It acts on that pane and makes it active. In selection mode within a pane, that pane's FAB hides; selection bar replaces the **global** top app bar and shows count for active pane only; selection in the inactive pane is cleared when switching panes? Keep selection per active pane; switching panes exits selection mode in the old pane (clear selection, counts reset) to avoid ambiguous bulk actions — clear and predictable.
- **Tabs in dual pane:** tab strip is hidden in dual pane mode; entering dual-pane keeps the active tab in the inline-start pane and uses the tab to the inline-end of it? If only one tab exists, the inline-end pane opens `Internal storage` root. Exiting dual pane keeps the inline-end pane's location as a new tab? Define: exiting dual pane closes the inline-end pane; its location is remembered as the secondary location for next time; the inline-start pane retains its tab. Tabs return exactly as before. This is a product decision, documented in WP-D.md.
- **Breakpoint transitions:** resizing/folding across 600 dp: if dual-pane was manually on, keep on while >= 600; below 600 fall back to single pane showing the active pane's location as a tab, inline-end pane remembered (no data loss); resize uses 140 ms state change or instant on configuration change (no animated reflow while scrolling). On first launch on a >= 600 dp window, dual pane is off until toggled (predictable; can be turned on). `Dual pane` icon has `aria-pressed`.

### States for dual pane

| State | Behaviour |
| --- | --- |
| Default | Two panes with independent locations; active pane marked with 3 dp `signature` bar on its path bar and TalkBack `active pane`. |
| Pressed | Row/tile press in either pane activates that pane and opens/toggles; path bar buttons press layers. |
| Focused | Focus ring per control; Tab key moves focus within pane then across divider to other pane; active pane updates on focus enter. |
| Selected | Selection mode operates in the active pane only; other pane dims? No dimming (would harm readability); other pane rows ignore tap-to-toggle and a tap switches active pane + exits selection in old pane? To avoid accidental loss, tapping other pane while selection active prompts? Keep simple: other pane is non-interactive for row toggles until selection cleared; tapping its row exits selection and activates that pane? That loses selection accidentally. Spec: in selection mode, the inactive pane is hidden behind a scrim? Overkill. Decision: selection mode in dual pane applies to **both panes**? Counts would cross panes and copy-to-other-pane ambiguous. Better: selection mode is scoped to active pane; inactive pane rows still scroll but taps are ignored while selection bar is shown; user exits selection (`×`) to interact with other pane. TalkBack announces `Inactive pane while selecting in Download. Clear selection to switch panes.` This is predictable, no accidental loss. |
| Disabled | Read-only pane shows read-only banner in its own pane header area (inline banner 40–48 dp? use 48 dp banner row under path bar) and hides its FAB; other pane remains fully editable. |
| Loading | Each pane loads independently with its own skeletons/progress line; active pane path bar shows generation-appropriate content; switching panes does not cancel the other's listing if already loaded? Engine manages; UI shows skeleton per pane. |
| Empty | Empty state within the pane's content area (max width 320 dp); FAB hidden in that pane and empty-state `New folder` button shown (if writable). |
| Error | Error state within the affected pane; other pane unaffected; path bar remains for back/navigation. `Retry` retries that pane. |
| Permission revoked | Affected pane shows Revoked card and becomes read-only; other pane remains usable; if all-files revoked, both panes show cards. |
| Scanning | Per-pane progress line under path bar (4 dp, only if first batch > 150 ms) and progressive batches. |
| Low storage | Global warning banner spans above panes; destination picker shows warning before starting move/copy. |

## Copy strings

- Tabs: `invoices`, `DCIM`, `backups`, `Ferry`; sheet title `Tabs`; actions `Close tab`, `Close other tabs`, `Close all`, `New tab`; confirm `Close all tabs?` / `Close 4 tabs` / `Cancel`.
- Dual pane: `Dual pane` (toggle label), `Swap panes`, active label `Active pane: SD card, backups`; selection bar `3 selected`; pane read-only banner `This location is read-only` / `Dismiss`.
- Copy `Other pane` / `SD card / backups`; empty right pane `This folder is empty` / `New folder`.
- TalkBack: tab `invoices, tab 1 of 3, selected`; close `Close tab invoices`; new tab `Open new tab`; dual pane toggle `Dual pane, on, double tap to turn off`; pane `Download, active pane. 3 items.`.

## Accessibility

- Tabs are a tablist with `aria-selected`; close buttons have unique labels (`Close tab invoices`); new-tab label `Open new tab`; tab switcher sheet modal with focus trap.
- Dual pane: each pane is a labelled region (`Pane 1: Download`, `Pane 2: SD card, backups`); active state announced via 3 dp bar plus region state; after activating a pane with keyboard/tap, announce `Pane 2 active`; focus order is global app bar → pane 1 path bar → pane 1 list → pane 2 path bar → pane 2 list.
- During selection mode, inactive pane controls are disabled for row activation and announced as such (not silently ignored for TalkBack).
- Font scaling 200%: path bars grow in height? Path segments min-height 48 and grow; app bar 56 min height? Top app bar uses min-height 56 and grows if title wraps, but title is single-line ellipsis so stays 56; tabs grow? Tab height min 48 with single-line label. Pane content rows grow per Screen 03. At 200% on 600 dp foldable, columns drop to compact automatically by width, avoiding cramped columns.
- Focus ring 2 dp, contrast verified tokens; active pane not colour-only (bar + region label + announcement).

## RTL behaviour

- Dual pane panes mirror: inline-start pane appears on the right in RTL, inline-end pane on the left; divider symmetric; active-pane 3 dp bar at top of active pane stays; `Swap panes` swaps logical panes; FABs sit at each pane's inline-end (bottom-left of each pane's bounds in RTL? Each pane's inline-end is its left edge — careful: pane 1 at right has inline-end at its left edge near divider; acceptable logical behavior; state it explicitly).
- Tabs strip scrolls RTL with `+` sticky at inline end (left); close button at inline end of tab. Tabs sheet rows mirror glyph/close positions.
- Path bar breadcrumbs mirror; trailing sort/more icons sit at inline end (left); columns numeric LTR and aligned inline end.
- TalkBack reads panes in logical order (inline-start pane first).

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Tab item / close / new tab / tab switcher | 48 dp height / 48 × 48 / 48 × 48 / 48 × 48 | PASS |
| Tabs sheet row / close / New tab / Close all | 56 dp / 48 × 48 / 48 dp tall / 48 dp tall | PASS |
| Dual-pane toggle / search / more / places | 48 × 48 dp | PASS |
| Pane path bar breadcrumb segments | 48 dp tall | PASS |
| Pane sort / more icon buttons | 48 × 48 dp | PASS |
| Pane list rows / grid tiles | 56 dp / tile >= 112 dp | PASS |
| Per-pane FAB | 56 × 56 dp | PASS |
| Selection bar actions (dual pane) | 48 × 48 dp | PASS |
| Path menu rows / `Swap panes` | 48 dp / 56 dp | PASS |
