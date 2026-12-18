#!/usr/bin/env node
// Generates design/previews/assets/tokens.css from design/tokens.json.
// Usage: node design/tools/build_preview_css.mjs [--check]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

function kebab(name) {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/([A-Z])([A-Z][a-z])/g, '$1-$2').toLowerCase();
}

export function buildTokensCss(tokens) {
  const out = [];
  out.push('/* GENERATED from design/tokens.json by design/tools/build_preview_css.mjs — do not edit by hand. */');
  out.push(':root {');
  out.push('  color-scheme: light;');
  for (const [k, v] of Object.entries(tokens.color.themes.light)) out.push(`  --color-${kebab(k)}: ${v};`);
  out.push('  --font-sans: ' + tokens.typography.fontFamily + ';');
  out.push('  --font-mono: ' + tokens.typography.monoFamily + ';');
  for (const [name, s] of Object.entries(tokens.typography.scale)) {
    const n = kebab(name);
    out.push(`  --type-${n}-size: ${s.sizeSp}px;`);
    out.push(`  --type-${n}-line: ${s.lineSp}px;`);
    out.push(`  --type-${n}-weight: ${s.weight};`);
    out.push(`  --type-${n}-tracking: ${s.tracking};`);
  }
  for (const [k, v] of Object.entries(tokens.spacing.scale)) out.push(`  --space-${k}: ${v}px;`);
  for (const [k, v] of Object.entries(tokens.radius.scale)) out.push(`  --radius-${k}: ${v === 999 ? '999px' : v + 'px'};`);
  out.push(`  --border-hairline: ${tokens.border.hairlineDp}px;`);
  out.push(`  --border-focus: ${tokens.border.focusRingDp}px;`);
  out.push(`  --border-focus-offset: ${tokens.border.focusRingOffsetDp}px;`);
  out.push(`  --border-selected: ${tokens.border.selectedOutlineDp}px;`);
  out.push(`  --border-accent-bar: ${tokens.border.accentBarDp}px;`);
  for (const [lvl, e] of Object.entries(tokens.elevation.levels)) {
    out.push(`  --elevation-${lvl}: ${e.light};`);
    out.push(`  --elevation-${lvl}-dp: ${e.dp}px;`);
  }
  const l = tokens.layout;
  const px = (v) => `${v}px`;
  out.push(`  --touch-min: ${px(tokens.accessibility.minTouchTargetDp)};`);
  out.push(`  --layout-top-app-bar: ${px(l.topAppBarDp)};`);
  out.push(`  --layout-selection-bar: ${px(l.selectionBarDp)};`);
  out.push(`  --layout-tab-strip: ${px(l.tabStripDp)};`);
  out.push(`  --layout-tab-min: ${px(l.tabItem.minWidthDp)};`);
  out.push(`  --layout-tab-max: ${px(l.tabItem.maxWidthDp)};`);
  out.push(`  --layout-breadcrumb: ${px(l.breadcrumb.heightDp)};`);
  out.push(`  --layout-row-compact: ${px(l.listRow.compactHeightDp)};`);
  out.push(`  --layout-row-standard: ${px(l.listRow.standardHeightDp)};`);
  out.push(`  --layout-row-leading: ${px(l.listRow.leadingSlotDp)};`);
  out.push(`  --layout-row-start: ${px(l.listRow.startPaddingDp)};`);
  out.push(`  --layout-row-end: ${px(l.listRow.endPaddingDp)};`);
  out.push(`  --layout-column-header: ${px(l.listRow.columnHeaderHeightDp)};`);
  out.push(`  --layout-size-col: 72px;`);
  out.push(`  --layout-modified-col: 112px;`);
  out.push(`  --layout-type-col: 88px;`);
  out.push(`  --layout-grid-tile-min: ${px(l.grid.minTileWidthDp)};`);
  out.push(`  --layout-grid-gap: ${px(l.grid.gapDp)};`);
  out.push(`  --layout-grid-margin: ${px(l.grid.outerMarginDp)};`);
  out.push(`  --layout-button-height: ${px(l.button.heightDp)};`);
  out.push(`  --layout-button-pad: ${px(l.button.paddingInlineDp)};`);
  out.push(`  --layout-icon-target: ${px(l.iconButton.targetDp)};`);
  out.push(`  --layout-icon-visual: ${px(l.iconButton.visualDp)};`);
  out.push(`  --layout-fab: ${px(l.fab.sizeDp)};`);
  out.push(`  --layout-sheet-radius: ${px(l.bottomSheet.topRadiusDp)};`);
  out.push(`  --layout-sheet-pad: ${px(l.bottomSheet.paddingInlineDp)};`);
  out.push(`  --layout-dialog-max: ${px(l.dialog.maxWidthDp)};`);
  out.push(`  --layout-dialog-pad: ${px(l.dialog.paddingDp)};`);
  out.push(`  --layout-snackbar-max: ${px(l.snackbar.maxWidthDp)};`);
  out.push(`  --layout-menu-width: ${px(l.menu.widthDp)};`);
  out.push(`  --icon-stroke: ${tokens.icon.strokeWidth};`);
  for (const [k, v] of Object.entries(tokens.motion.durationMs)) out.push(`  --motion-${kebab(k)}: ${v}ms;`);
  for (const [k, v] of Object.entries(tokens.motion.easing)) out.push(`  --ease-${k}: ${v};`);
  out.push('}');
  out.push('');
  out.push('[data-theme="dark"] {');
  out.push('  color-scheme: dark;');
  for (const [k, v] of Object.entries(tokens.color.themes.dark)) out.push(`  --color-${kebab(k)}: ${v};`);
  for (const [lvl, e] of Object.entries(tokens.elevation.levels)) out.push(`  --elevation-${lvl}: ${e.dark};`);
  out.push('}');
  out.push('');
  out.push('@media (prefers-reduced-motion: reduce) {');
  out.push('  :root { --motion-press: 0ms; --motion-selection: 0ms; --motion-state-change: 0ms; --motion-enter: 0ms; --motion-snackbar: 0ms; --motion-shared-axis: 0ms; --motion-sheet-enter: 0ms; --motion-exit: 0ms; --motion-sheet-exit: 0ms; --motion-dialog-enter: 0ms; --motion-dialog-exit: 0ms; }');
  out.push('}');
  out.push('');
  return out.join('\n');
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
  const tokens = JSON.parse(fs.readFileSync(path.join(root, 'design', 'tokens.json'), 'utf8'));
  const css = buildTokensCss(tokens);
  const outPath = path.join(root, 'design', 'previews', 'assets', 'tokens.css');
  if (process.argv.includes('--check')) {
    const current = fs.existsSync(outPath) ? fs.readFileSync(outPath, 'utf8') : '';
    if (current !== css) {
      console.error('tokens.css is stale; run node design/tools/build_preview_css.mjs');
      process.exit(1);
    }
    console.log('tokens.css matches design/tokens.json');
  } else {
    fs.writeFileSync(outPath, css);
    console.log(`wrote ${path.relative(root, outPath)} (${css.split('\n').length} lines)`);
  }
}
