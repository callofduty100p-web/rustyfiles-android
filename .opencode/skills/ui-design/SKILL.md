---
name: UI Design — RustyFiles Android
description: Use when designing or reviewing Android UI for RustyFiles (WP-D design system, WP-9 Slint UI). Enforces the refined RustyFiles visual identity and rejects generic AI-looking UI.
---

# UI Design — RustyFiles Android

Use this skill for **WP-D (designer subagent)**, **WP-9 (ui-builder)** and design review. Do not
load it for unrelated backend work.

## Read first

- `docs/design/DESIGN_BRIEF.md` (design direction, states, anti-slop checklist)
- `docs/AGENT_GUIDANCE.md` (workspace and review bar)
- `docs/refactoring/MASTER_PROMPT.md` §5 (current UI packages P3, P4, P7, P14)

## Direction

**RustyFiles identity, refined.** Rust-orange accent on warm charcoal / ivory neutrals, crisp
type, dense professional file-manager layout, subtle purposeful motion, Material 3 Android
patterns with a custom visual signature (not stock Material, not a template).

## Non-negotiables

- Every screen has: default, pressed/focus, selected, loading/skeleton, empty, error, permission
  revoked, offline/disabled. No lorem ipsum; use realistic file names from fixtures.
- List/grid are content-first: dense, scannable, generous touch rows (≥ 48 dp), clear hierarchy,
  strong typographic alignment for size/date columns.
- One accent colour used with restraint. No purple/violet gradients, no glassmorphism panels, no
  floating pill nav clutter, no emoji as icons, no drop-shadow card soup, no "AI startup" hero
  layouts, no icon from a random pack if a simple geometric icon set is specified.
- Type scale: system sans (Roboto / platform default) with tabular figures for sizes and dates;
  clear weight contrast; no more than 3 weights; respect Android font scaling.
- Colour: define semantic tokens (surface, on-surface, muted, divider, accent, danger, success,
  warning, selection, focus) for light + dark + dynamic colour fallback. Check contrast AA (4.5:1
  text, 3:1 large/UI). Never encode state with colour alone.
- Motion: 120–220 ms for selection/tap feedback, shared-axis transitions between folders, no
  decorative animation on scroll. Honor "remove animations"/reduced motion.
- Accessibility: TalkBack labels, 48 dp targets, RTL mirroring, colour-blind-safe states, focus
  order, keyboard/foldable support where applicable.
- Touch + wide screen: adaptive dual pane on ≥ 600 dp / foldables / landscape; list and grid.
- Reuse the same tokens in design specs and in WP-9; no ad-hoc colours/sizes in Slint code.

## Verification

- Render every key screen/state as an HTML/CSS mock or Slint preview and inspect it with the
  existing `browser`/`browse` MCP when available (no extra MCP servers).
- Reviewer checks against the anti-slop checklist in `docs/design/DESIGN_BRIEF.md`. A generic or
  inconsistent design fails review.
