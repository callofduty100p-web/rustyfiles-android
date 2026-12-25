#!/usr/bin/env node
// Verifies design/tokens.json: WCAG contrast, dynamic fallback parity, spacing grid,
// typography weights, touch targets, motion budget and preview CSS sync.
// Usage:
//   node design/tools/verify_tokens.mjs            verify + rewrite contrast report
//   node design/tools/verify_tokens.mjs --update   recompute ratios into tokens.json
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const tokensPath = path.join(root, 'design', 'tokens.json');
const reportPath = path.join(root, 'design', 'contrast-report.md');
const update = process.argv.includes('--update');
const tokens = JSON.parse(fs.readFileSync(tokensPath, 'utf8'));

function srgbToLinear(c) {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}
function luminance(hex) {
  const h = hex.replace('#', '');
  if (!/^[0-9a-fA-F]{6}$/.test(h)) throw new Error(`Not a 6-digit hex colour: ${hex}`);
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map(srgbToLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(fg, bg) {
  const a = luminance(fg);
  const b = luminance(bg);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

const TEXT_PAIRS = [
  ['onSurface', 'background'], ['onSurface', 'surface'], ['onSurface', 'surfaceRaised'], ['onSurface', 'surfaceSunken'],
  ['onSurfaceMuted', 'background'], ['onSurfaceMuted', 'surface'], ['onSurfaceMuted', 'surfaceRaised'], ['onSurfaceMuted', 'surfaceSunken'], ['onSurfaceMuted', 'selectionFill'], ['onSurfaceMuted', 'accentSubtle'],
  ['onSurfaceSubtle', 'background'], ['onSurfaceSubtle', 'surface'], ['onSurfaceSubtle', 'surfaceRaised'], ['onSurfaceSubtle', 'surfaceSunken'], ['onSurfaceSubtle', 'selectionFill'], ['onSurfaceSubtle', 'accentSubtle'],
  ['onAccent', 'accent'], ['onAccent', 'accentPressed'],
  ['onAccentSubtle', 'accentSubtle'], ['onAccentSubtle', 'accentSubtlePressed'],
  ['accentText', 'background'], ['accentText', 'surface'], ['accentText', 'surfaceRaised'], ['accentText', 'surfaceSunken'], ['accentText', 'selectionFill'], ['accentText', 'accentSubtle'],
  ['onSurfaceInverse', 'surfaceInverse'], ['onSurfaceInverseMuted', 'surfaceInverse'], ['actionInverse', 'surfaceInverse'],
  ['onDanger', 'danger'], ['onDanger', 'dangerPressed'], ['onDangerSubtle', 'dangerSubtle'], ['dangerText', 'background'], ['dangerText', 'surface'],
  ['onWarning', 'warning'], ['onWarningSubtle', 'warningSubtle'], ['warningText', 'background'], ['warningText', 'surface'],
  ['onSuccess', 'success'], ['onSuccessSubtle', 'successSubtle'], ['successText', 'background'], ['successText', 'surface'],
  ['onPreview', 'previewCanvas'], ['onPreviewMuted', 'previewCanvas']
];
const UI_PAIRS = [
  ['focusRing', 'background'], ['focusRing', 'surface'], ['focusRing', 'surfaceRaised'], ['focusRing', 'surfaceSunken'], ['focusRing', 'selectionFill'], ['focusRing', 'accentSubtle'],
  ['outlineStrong', 'background'], ['outlineStrong', 'surface'], ['outlineStrong', 'surfaceRaised'], ['outlineStrong', 'surfaceSunken'],
  ['signature', 'background'], ['signature', 'surface'], ['signature', 'surfaceRaised'], ['signature', 'surfaceSunken'], ['signature', 'selectionFill'], ['signature', 'accentSubtle'],
  ['selectionBar', 'selectionFill'], ['selectionBar', 'accentSubtle'],
  ['accent', 'background'], ['accent', 'surface'], ['accent', 'surfaceRaised'], ['accent', 'surfaceSunken'],
  ['danger', 'surface'], ['danger', 'background'], ['success', 'surface'], ['warning', 'surface']
];
const EXEMPT_PAIRS = [
  ['disabledContent', 'disabledContainer'], ['disabledContent', 'surface'], ['disabledContent', 'background']
];

const errors = [];
const checks = [];
for (const themeName of ['light', 'dark']) {
  const theme = tokens.color.themes[themeName];
  const add = (fg, bg, usage, min) => {
    if (!(fg in theme)) throw new Error(`Missing role ${themeName}.${fg}`);
    if (!(bg in theme)) throw new Error(`Missing role ${themeName}.${bg}`);
    const ratio = contrast(theme[fg], theme[bg]);
    const rounded = Math.round(ratio * 100) / 100;
    const enforced = min > 0;
    const pass = enforced ? ratio + 1e-9 >= min : true;
    checks.push({
      id: `${themeName}.${fg}_on_${bg}`,
      theme: themeName,
      foreground: fg,
      background: bg,
      usage,
      minimum: min,
      required: enforced ? min : null,
      ratio: rounded,
      pass,
      enforced
    });
  };
  for (const [fg, bg] of TEXT_PAIRS) add(fg, bg, 'text', 4.5);
  for (const [fg, bg] of UI_PAIRS) add(fg, bg, 'ui', 3.0);
  for (const [fg, bg] of EXEMPT_PAIRS) add(fg, bg, 'disabled-exempt', 0);
}

// Compare against ratios stored in tokens.json.
const stored = tokens.color.contrast && Array.isArray(tokens.color.contrast.checks) ? tokens.color.contrast.checks : [];
const storedById = new Map(stored.map((c) => [c.id, c]));
let drifted = 0;
for (const c of checks) {
  const prev = storedById.get(c.id);
  if (!prev || Math.abs(prev.ratio - c.ratio) > 0.0001) drifted++;
  if (!c.pass) errors.push(`Contrast fail: ${c.id} = ${c.ratio}:1 (needs ${c.minimum}:1, ${c.usage})`);
}
if (drifted > 0 && !update) {
  errors.push(`tokens.json contrast ratios are missing or stale for ${drifted} check(s); run with --update`);
}
if (stored.length !== checks.length && stored.length > 0 && !update) {
  errors.push(`tokens.json has ${stored.length} contrast checks, expected ${checks.length}`);
}
if (update) {
  tokens.color.contrast = {
    standard: 'WCAG 2.1 relative luminance (sRGB)',
    thresholds: { text: 4.5, ui: 3.0, largeText: 3.0, nonText: 3.0, disabled: 'exempt' },
    roundedTo: 2,
    computedBy: 'design/tools/verify_tokens.mjs',
    report: 'design/contrast-report.md',
    note: 'Ratios are computed from color.themes hex values and checked by the script. Do not hand-edit.',
    checks
  };
  fs.writeFileSync(tokensPath, JSON.stringify(tokens, null, 2) + '\n');
}

// Dynamic-colour fallback must equal brand theme roles.
for (const themeName of ['light', 'dark']) {
  const theme = tokens.color.themes[themeName];
  const fb = tokens.color.dynamicColor.fallback[themeName];
  for (const [role, value] of Object.entries(fb)) {
    if (theme[role] !== value) errors.push(`dynamicColor.fallback.${themeName}.${role}=${value} differs from color.themes.${themeName}.${role}=${theme[role]}`);
  }
  for (const role of tokens.color.dynamicColor.adaptedRoles) {
    if (!(role in fb)) errors.push(`dynamicColor.fallback.${themeName} missing adapted role ${role}`);
  }
  // Theme key parity
  const lk = Object.keys(tokens.color.themes.light).sort().join(',');
  const dk = Object.keys(tokens.color.themes.dark).sort().join(',');
  if (lk !== dk) errors.push('Light and dark theme role sets differ');
}

// Typography checks.
const weightVals = Object.values(tokens.typography.weights);
if (weightVals.length > tokens.typography.maxWeights) errors.push('More than 3 font weights declared');
for (const [name, style] of Object.entries(tokens.typography.scale)) {
  if (!weightVals.includes(style.weight)) errors.push(`Type style ${name} uses weight ${style.weight} outside declared weights`);
  if (style.lineSp < style.sizeSp) errors.push(`Type style ${name} line height < font size`);
}

// Spacing 4/8 grid.
for (const [name, value] of Object.entries(tokens.spacing.scale)) {
  if (value % 4 !== 0) errors.push(`Spacing ${name}=${value} is not a multiple of 4 dp`);
}

// Touch targets >= 48 dp.
const minTouch = tokens.accessibility.minTouchTargetDp;
if (minTouch < 48) errors.push('minTouchTargetDp < 48');
for (const [name, value] of Object.entries(tokens.accessibility.touchTargets)) {
  if (value < minTouch) errors.push(`Touch target ${name}=${value} dp is below ${minTouch} dp`);
}

// Motion budget for tap/selection feedback (120–220 ms).
for (const key of ['press', 'selection', 'stateChange', 'enter', 'sharedAxis', 'sheetEnter', 'snackbar']) {
  const ms = tokens.motion.durationMs[key];
  if (ms < 120 || ms > 220) errors.push(`Motion ${key}=${ms} ms outside 120–220 ms`);
}
for (const [name, r] of Object.entries(tokens.motion.recipes)) {
  for (const k of ['durationMs', 'exitMs']) {
    if (typeof r[k] === 'number' && !['skeleton', 'progress'].includes(name) && (r[k] < 120 || r[k] > 220)) {
      errors.push(`Motion recipe ${name}.${k}=${r[k]} ms outside 120–220 ms`);
    }
  }
}

// Preview CSS sync.
const cssPath = path.join(root, 'design', 'previews', 'assets', 'tokens.css');
try {
  const { buildTokensCss } = await import('./build_preview_css.mjs');
  const expected = buildTokensCss(tokens);
  if (!fs.existsSync(cssPath)) {
    if (!update) errors.push('design/previews/assets/tokens.css missing; run build_preview_css.mjs');
  } else {
    const actual = fs.readFileSync(cssPath, 'utf8');
    if (actual !== expected) errors.push('design/previews/assets/tokens.css is stale; run node design/tools/build_preview_css.mjs');
  }
} catch (e) {
  if (e.code !== 'ERR_MODULE_NOT_FOUND') errors.push(`CSS sync check failed: ${e.message}`);
}

// Write report.
const rule = '| --- | --- |';
const lines = [];
lines.push('# RustyFiles Android — Computed Contrast Report');
lines.push('');
lines.push('Generated by `node design/tools/verify_tokens.mjs --update` from `design/tokens.json` (WCAG 2.1 relative luminance, sRGB, rounded to 2 decimals).');
lines.push('');
lines.push(`- Checks: **${checks.length}** (text 4.5:1, UI/graphics 3:1, disabled-exempt recorded only)`);
const enforced = checks.filter((c) => c.enforced);
const minText = enforced.filter((c) => c.usage === 'text').reduce((m, c) => (c.ratio < m.ratio ? c : m));
const minUi = enforced.filter((c) => c.usage === 'ui').reduce((m, c) => (c.ratio < m.ratio ? c : m));
lines.push(`- Lowest text ratio: **${minText.ratio}:1** — \`${minText.id}\` (min ${minText.minimum}:1)`);
lines.push(`- Lowest UI/graphic ratio: **${minUi.ratio}:1** — \`${minUi.id}\` (min ${minUi.minimum}:1)`);
lines.push(`- Result: **${enforced.every((c) => c.pass) ? 'PASS' : 'FAIL'}**`);
lines.push('');
for (const themeName of ['light', 'dark']) {
  lines.push(`## ${themeName === 'light' ? 'Light theme' : 'Dark theme'}`);
  lines.push('');
  for (const [usage, title] of [['text', 'Text pairs (minimum 4.5:1)'], ['ui', 'UI and graphical pairs (minimum 3:1)'], ['disabled-exempt', 'Disabled pairs (WCAG exempt; recorded for legibility)']]) {
    lines.push(`### ${title}`);
    lines.push('');
    lines.push('| Foreground on background | Ratio | Required | Result |');
    lines.push(rule);
    for (const c of checks.filter((x) => x.theme === themeName && x.usage === usage)) {
      const res = c.enforced ? (c.pass ? 'PASS' : 'FAIL') : 'exempt';
      const req = c.enforced ? `${c.minimum}:1` : '—';
      lines.push(`| \`${c.foreground}\` on \`${c.background}\` | ${c.ratio}:1 | ${req} | ${res} |`);
    }
    lines.push('');
  }
}
fs.writeFileSync(reportPath, lines.join('\n'));

// Console summary.
console.log(`tokens: ${Object.keys(tokens.color.themes.light).length} semantic roles x 2 themes; ${Object.keys(tokens.typography.scale).length} type styles; weights ${weightVals.join('/')}; ${Object.keys(tokens.spacing.scale).length} spacing steps`);
console.log(`contrast: ${checks.length} checks, ${enforced.length} enforced, text min ${minText.ratio}:1, ui min ${minUi.ratio}:1`);
console.log(`touch targets: ${Object.keys(tokens.accessibility.touchTargets).length} targets, minimum ${Math.min(...Object.values(tokens.accessibility.touchTargets))} dp (required >= ${minTouch})`);
if (errors.length) {
  console.error(`FAIL (${errors.length})`);
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}
console.log('result: PASS');
