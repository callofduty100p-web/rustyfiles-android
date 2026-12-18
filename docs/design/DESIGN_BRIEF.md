# Design Brief — RustyFiles for Android

*Owner-approved direction: **RustyFiles identity, refined**. This brief binds WP-D (designer) and
WP-9 (ui-builder). Load `.opencode/skills/ui-design` when working on either.*

## 1. Why this exists

The app must look like a **deliberate, professional file manager with its own identity**, not a
generic AI-generated template. Design is part of the product, reviewed like code.

## 2. Visual direction

- **Heritage:** upstream RustyFiles brand — rust-orange accent (`#FF6A1A` brand range; final
  primary token proposed `#E8622C` with pressed/hover variants), warm neutrals, fast/industrial
  precision, no-nonsense file manager.
- **Neutral palette:** warm charcoal surfaces in dark theme, warm ivory/light grey in light theme,
  subtle warm hairline dividers, muted secondary text. Avoid cold blue-grey defaults.
- **Material 3 Android patterns, customised:** correct Android back/gesture behaviour, ripple-like
  press feedback, edge-to-edge with insets, bottom sheets, snackbars, FAB only where it earns its
  place (e.g., new folder / transfer), Material You dynamic-colour optional fallback to brand
  tokens, not replacing identity.
- **Density:** file rows ~56–64 dp standard (48 dp absolute minimum), compact info hierarchy,
  right-aligned tabular size/date columns, thumbnails/type glyphs aligned consistently, breadcrumb
  bar that stays out of the way, clear selection bar.
- **Typography:** platform sans (Roboto/system); 3 weights max; tabular numerals for size/date;
  clear title/body/label scale; respect system font scaling up to 200% without clipping.
- **Signature details (pick a few, keep consistent):** thin rust accent bar on the active tab /
  selected row, subtle corner notch or squared 8–12 dp radius language, crisp custom folder/file
  glyphs, warm empty-state illustrations built from simple geometric shapes (not emoji, not
  generic blobs).
- **Motion:** 120–220 ms tap/selection feedback, shared-axis forward/back folder transition,
  bottom-sheet slide, progress sheet minimal; no scroll animation, no decorative splash; respect
  reduce-motion settings.

## 3. Screens & states WP-D must spec

1. Onboarding / permissions (all-files access intent + SAF fallback explanation, denied states).
2. Home / places (internal storage, SD card, recent, archives/ferry entry points) — minimal, not a
   marketing dashboard.
3. Browser — list view (dense details with name/size/date/type), grid view (thumbnails), sort &
   view menu, breadcrumbs, tabs strip and tab switcher, dual pane (≥ 600 dp), selection mode +
   action bar, long-press context menu, rename inline/dialog, new folder.
4. Operations — copy/move/delete confirmation, conflict dialog (replace/skip/keep both/apply to
   all), progress sheet with pause/resume/cancel, undo snackbar, trash screen with restore.
5. Bulk rename queue/dialog with preview list (pattern, numbering, find/replace).
6. Archives-as-folders view, extract dialog with destination + conflict policy, progress.
7. Search screen (index status building/ready/off, filters, results grouped by folder, direct walk
   fallback notice).
8. Quick preview (image zoom/pan, text/code viewer, archive contents, system hand-off for
   audio/video/PDF).
9. Settings (appearance light/dark/system + dynamic color, sorting defaults, hidden files,
   thumbnails, name index toggle, Ferry visibility/trusted devices, trash, about/licences).
10. Ferry — discover/send/receive, pairing code confirmation, progress, incoming offer sheet.
11. Global states: loading skeleton, empty folder, error, permission revoked, offline, low storage.

For each screen: layout wireframe (ASCII or HTML/CSS mock), token usage, component list, all states
(default/pressed/focus/selected/disabled/loading/empty/error), copy strings, accessibility notes,
RTL behavior, and 48 dp touch target check.

## 4. Deliverables (WP-D)

- `design/tokens.json` — colour (light/dark/dynamic fallback), typography scale, spacing, radius,
  elevation/border, icon stroke, motion.
- `design/components.md` — buttons, icon buttons, list rows, grid tile, breadcrumb, chip/tab,
  checkbox/selection, bottom sheet, dialog, snackbar, progress bar, empty state, skeleton.
- `design/screens/*.md` — one file per area above with state matrix.
- `design/previews/*.html` (optional) — static visual mocks for key screens; inspect via existing
  browser/browse MCP only.
- `docs/wp/WP-D.md` — decisions, gaps, review notes.

## 5. Anti-slop checklist (fails review)

- Purple/violet/blue-pink gradients, neon glow, glassmorphism, generic SaaS dashboard hero.
- Stock Material template with zero custom identity or file-manager density.
- Emoji icons, mixed icon packs, inconsistent corner radii/shadows/spacings.
- Lorem ipsum, fake stats, avatar grids, meaningless charts, marketing filler.
- Oversized headers/cards in a utility app; huge empty padding that wastes file-list space.
- Missing error/empty/loading/permission states; unlabeled icon buttons.
- Contrast below AA, touch targets < 48 dp, broken long-name truncation/RTL/font scaling.
- Scroll-time animation, heavy splash, distracting motion.

## 6. Review gate

1. WP-D self-checks against this brief and the `ui-design` skill.
2. Orchestrator reviews with the anti-slop checklist; owner approves direction/tokens before WP-9
   implements screens (recorded in `docs/gates/G1.md` or `docs/wp/WP-D.md`).
3. WP-9 UI review checks rendered Slint screens against tokens and checklist; any deviation requires
   a CR to WP-D.
