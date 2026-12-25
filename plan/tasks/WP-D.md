# WP-D — Design system and screen specs (visual craft, anti-AI-slop)

- **Agent role:** designer
- **Model (primary):** `tokens/scaledown/toolcall`
- **Cheap-model subtasks (optional):** `tokens/qwen/qwen4-35b-a3b` for static HTML/CSS mock
  boilerplate and copy-string tables once tokens/layout are fixed; visual direction, tokens,
  component/screen design judgement stay on primary.
- **Depends on:** WP-0 scaffolding (design can start from product scope without waiting for code)
- **Owns:** `design/`, `docs/design/`, `.opencode/skills/ui-design/`, `docs/wp/WP-D.md`
- **Read:** `AGENTS.md`, `docs/AGENT_GUIDANCE.md` §9, `docs/design/DESIGN_BRIEF.md`,
  `docs/CASE_STUDY_RUSTYFILES.md` (upstream brand/fast professional identity)
- **Skills/MCP:** load `.opencode/skills/ui-design`; use existing `browse`/`browser` MCP only to
  render/inspect static previews. Do not add MCP servers/skills, do not use image generation.

## Direction (locked)

**RustyFiles identity, refined:** rust-orange accent on warm charcoal / ivory neutrals, crisp
typography, dense professional file-manager layout, subtle purposeful motion, Material 3 Android
patterns with a custom visual signature. Not stock Material template, not generic SaaS/AI slop.

## Do

1. Create `design/tokens.json`: colour (light/dark/dynamic fallback, semantic tokens, AA contrast),
   typography scale (<=3 weights, tabular figures), spacing (4/8 dp grid), radii, borders/
   elevation, icon stroke/glyph rules, motion durations/easing. Propose final accent token from
   the RustyFiles orange range (e.g. `#E8622C` primary, variants) and neutrals.
2. Write `design/components.md`: buttons, icon buttons, file list row, grid tile, breadcrumb,
   tab/chip, selection control, bottom sheet, dialog, snackbar, progress bar/sheet, empty state,
   skeleton, conflict row, search field, permission card. Include states and measurements.
3. Write `design/screens/*.md` for every v1 surface and state matrix:
   - onboarding/permissions (all-files intent + SAF fallback, denied/revoked);
   - home/places (recent, internal, SD, trash, archives, Ferry) — utility-first, not a marketing
     dashboard;
   - browser list view, grid view, sort/view menu, breadcrumbs, tabs strip/switcher, dual pane
     (>= 600 dp), selection mode + action bar, long-press menu, rename, new folder;
   - operations: copy/move/delete confirm, conflict dialog (replace/skip/keep both/apply all),
     progress sheet (pause/resume/cancel), undo snackbar, trash restore;
   - bulk rename dialog with preview;
   - archives-as-folders, extract dialog, extract progress;
   - search (index building/ready/off, filters, results by folder, direct-walk notice);
   - quick preview (image zoom/pan, text/code, archive contents, system hand-off);
   - settings (appearance, sorting, hidden files, thumbnails, name index, Ferry visibility/trusted,
     trash, about/licenses);
   - Ferry discover/send/receive, pairing code, incoming offer sheet, transfer progress;
   - global loading skeleton, empty, error, permission revoked, offline, low storage.
   Every screen: layout mock (ASCII or `design/previews/*.html`), tokens used, states
   (default/pressed/focus/selected/disabled/loading/empty/error), copy strings, accessibility,
   RTL, 48 dp touch-target check.
4. Build optional static HTML/CSS previews for the most important 6–8 screens under
   `design/previews/`; inspect them in the browser if available and note what was checked.
5. Self-review against the anti-slop checklist in `DESIGN_BRIEF.md` §5. Fix violations before
   reporting.
6. Write `docs/wp/WP-D.md` with decisions, gaps, preview notes.

## Accept

- All deliverables above exist; every v1 screen and state is specified; tokens cover light/dark/
  dynamic fallback; AA contrast verified with stated ratios; touch targets >= 48 dp; copy is real
  (no lorem ipsum).
- Anti-slop checklist passes; design has a recognizable RustyFiles identity.
- `docs/wp/WP-D.md` notes anything not verified (e.g. previews not rendered).
- Commit on branch `wp/d-design-system`, report per §13.4. Owner approval is recorded before WP-9.
