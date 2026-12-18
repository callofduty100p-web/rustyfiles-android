# WP-D notes — design system and screen specs

Branch `wp/d-design-system` · 2026-12-18 · Model: fallback per orchestrator (primary route unavailable).

## Deliverables

- `design/tokens.json` — light/dark semantic colours (53 roles), dynamic-colour fallback rules, typography (3 weights 400/500/600, tabular figures, 10-step scale), 4/8 dp spacing, radii 0/4/8/12/16, borders/elevation, icon stroke/glyph rules, motion 120–220 ms + reduced motion, accessibility targets.
- `design/components.md` — all listed components with states/measurements and 48 dp audit.
- `design/screens/01–14*.md` — every v1 surface with wireframes, tokens, state matrices, real copy, accessibility, RTL, 48 dp checks.
- `design/previews/` — 6 static screens (browse-list, browse-grid, home, operations, settings, ferry) sharing generated `assets/tokens.css` + `base.css`/`components.css`.
- `design/contrast-report.md` — generated WCAG table.
## Decisions

- Accent: light `accent` #C24C18 (onAccent #FFFBF7, 4.70:1), dark #E8622C (onAccent #1B0C05, 5.64:1); brand rust #E8622C stays the `signature` marker (3 dp bars, app mark). No purple/violet, no gradients.
- Neutrals warm: light ivory bg #F5F1EA, dark warm charcoal #171513; hairline `outline`, strong borders 3:1+.
- Typography: Roboto/system sans; weights 400/500/600 only; tabular figures for size/date/percent; sp units, font scaling to 200% with min-heights.
- Layout: 56 dp rows (compact two-line / standard / wide by pane width), 48 dp breadcrumb/tabs, 56 dp app bar, squared 8–12 dp radii, 3 dp accent bar, 48 dp minimum targets.
- Dynamic colour: optional, default off, adapts accent roles only; signature/status/neutrals fixed; brand fallback when disabled or contrast guard fails.
- Product calls: name index default off (explicit consent); trash kept 30 days; conflict default Skip; dual pane toggle at ≥600 dp; preview canvas fixed #12100E in both themes; error/empty cards on canvas use themed `surfaceRaised` for contrast.
## Contrast (computed, not hand-edited)

`node design/tools/verify_tokens.mjs` → 146 checks (140 enforced): text min **4.70:1**, UI min **3.57:1**; all PASS. Table: `design/contrast-report.md`. `node design/tools/build_preview_css.mjs --check` → tokens.css matches tokens.json.

## Preview notes (honest)

6 static HTML previews were written against the generated token CSS but **were not rendered in a browser in this session**; no visual/device verification was performed. Programmatic checks (contrast, spacing grid, 48 dp targets, CSS sync) passed.

## Gaps / verify later

- Previews not browser-rendered; no Android device or Slint build exists yet (G1 pending).
- Pause/resume support for copy/move/extract/Ferry: specs say "show only if backend supports"; verify WP-4/5/10.
- Dynamic-colour bridge, TalkBack labels, font scaling, case-insensitive rename collisions: verify WP-8/9/3.
- Owner approval (G1.7) still PENDING; no CRs needed.

