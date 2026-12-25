# WP-9 — `rfa-ui`: Slint user interface (after G1 + WP-D)

- **Agent role:** ui-builder
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for icon path data,
  fixture copy strings, repetitive Slint property wiring/tests once patterns exist; layout,
  motion, theming and design judgement stay on primary.
- **Depends on:** WP-0, WP-D; Gate G1 toolkit/licence decision. Codes against `rfa-mock` first;
  real engine integration in Wave 2.
- **Owns:** `crates/rfa-ui/`, `docs/wp/WP-9.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md` §9, `docs/CONTRACTS.md`,
  `docs/design/DESIGN_BRIEF.md`, `design/` tokens+specs
- **Skills/MCP:** load `.opencode/skills/ui-design`; `browse`/`browser` only for visual checks

## Do

- Implement the Slint UI following `design/tokens.json` and `design/screens/*.md`; no ad-hoc
  colours/sizes — keep a generated/tokens mapping in sync with WP-D.
- Browse screen (list and grid), breadcrumbs, tabs strip + tab switcher, selection mode with
  action bar, sort and view menu, long-press menu, bulk rename dialog, conflict dialog, progress
  sheet, settings, permission/onboarding screens. Search/archive/preview/ferry shells as specs
  allow, wired to mock events.
- Adaptive dual pane for wide screens, foldables and landscape (>= 600 dp).
- Models read directly from the `rfa-core` arena read-only view; every action goes through the
  command channel; bounded channel; cancel stale navigation.
- Dark mode; dynamic colour through bridge; RTL layout; TalkBack labels to the extent toolkit
  allows **(verify)**; 48 dp targets; reduced-motion support.
- Debug assertion: any blocking disk/network/decode call on UI thread fails tests.
- Visual check all key screens/states against anti-slop checklist; use browser only if helpful.
- No new MCP servers/skills; one skill only (`ui-design`).

## Accept

- 100k-row scroll within frame budget on reference device (label emulator/host if device
  unavailable); PSS within budget.
- Touch targets at least 48 dp; no blocking call on UI thread (debug assertion test).
- All design screens/states implemented or explicitly listed as Wave 2 shell with gap noted;
  visual review passes anti-slop checklist and token consistency.
- `docs/wp/WP-9.md` with measurements and gaps; commit on branch `wp/9-ui`, report per §13.4.
