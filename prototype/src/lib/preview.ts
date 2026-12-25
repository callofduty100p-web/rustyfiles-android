export function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes / 1024;
  let unitIdx = 0;
  while (value >= 1024 && unitIdx < units.length - 1) {
    value /= 1024;
    unitIdx += 1;
  }
  const rounded = value >= 100 ? value.toFixed(0) : value.toFixed(1).replace(/\.0$/, '');
  return `${rounded} ${units[unitIdx]}`;
}

export function formatShortDate(timestamp: number): string {
  const d = new Date(timestamp);
  const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  const day = String(d.getUTCDate()).padStart(2, '0');
  return `${day} ${months[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}

export function formatDateTime(timestamp: number): string {
  const d = new Date(timestamp);
  const hh = String(d.getUTCHours()).padStart(2, '0');
  const mm = String(d.getUTCMinutes()).padStart(2, '0');
  return `${formatShortDate(timestamp)}, ${hh}:${mm}`;
}

export function formatDuration(seconds: number): string {
  const mins = Math.floor(seconds / 60);
  const secs = Math.floor(seconds % 60);
  return `${mins}:${String(secs).padStart(2, '0')}`;
}

/** Deterministic hex digest preview for quick-preview properties (pure JS, no WebCrypto async needed). */
export function computePreviewDigest(input: string): string {
  let h1 = 0xdeadbeef ^ input.length;
  let h2 = 0x41c6ce57 ^ input.length;
  let h3 = 0x9e3779b9 ^ input.length;
  let h4 = 0x85ebca6b ^ input.length;
  for (let i = 0; i < input.length; i += 1) {
    const ch = input.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 2654435761);
    h2 = Math.imul(h2 ^ ch, 1597334677);
    h3 = Math.imul(h3 ^ (ch + i), 2246822507);
    h4 = Math.imul(h4 ^ (ch * 31), 3266489909);
  }
  const hex = (n: number) => (n >>> 0).toString(16).padStart(8, '0');
  return `${hex(h1)}${hex(h2)}${hex(h3)}${hex(h4)}`.toLowerCase();
}

export interface HexRow {
  offset: string;
  hexBytes: string;
  ascii: string;
}

export function formatHexDump(text: string, maxBytes = 256): HexRow[] {
  const encoder = new TextEncoder();
  const bytes = encoder.encode(text).slice(0, maxBytes);
  const rows: HexRow[] = [];
  for (let offset = 0; offset < bytes.length; offset += 16) {
    const slice = bytes.slice(offset, offset + 16);
    const hexParts: string[] = [];
    let ascii = '';
    for (let i = 0; i < 16; i += 1) {
      if (i < slice.length) {
        hexParts.push(slice[i].toString(16).padStart(2, '0'));
        ascii += slice[i] >= 32 && slice[i] <= 126 ? String.fromCharCode(slice[i]) : '.';
      } else {
        hexParts.push('  ');
        ascii += ' ';
      }
    }
    rows.push({
      offset: offset.toString(16).padStart(8, '0'),
      hexBytes: `${hexParts.slice(0, 8).join(' ')}  ${hexParts.slice(8).join(' ')}`,
      ascii,
    });
  }
  return rows;
}

export type TokenKind = 'plain' | 'keyword' | 'string' | 'comment' | 'number' | 'type';

export interface CodeToken {
  kind: TokenKind;
  text: string;
}

const KEYWORDS = new Set([
  'pub', 'fn', 'struct', 'enum', 'impl', 'const', 'let', 'mut', 'if', 'else', 'match', 'return', 'use', 'mod', 'for', 'in', 'while', 'where', 'true', 'false', 'self', 'Self', 'async', 'await',
  'import', 'export', 'type', 'interface', 'function', 'from', 'class', 'extends', 'new', 'null', 'undefined',
]);

/**
 * Lightweight single-pass line tokenizer for WP-11 Quick Preview (zero heavy highlighter deps).
 */
export function tokenizeCodeLine(line: string): CodeToken[] {
  const tokens: CodeToken[] = [];
  let i = 0;
  while (i < line.length) {
    // Line comment
    if (line[i] === '/' && line[i + 1] === '/') {
      tokens.push({ kind: 'comment', text: line.slice(i) });
      break;
    }
    // String literal
    if (line[i] === '"' || line[i] === "'") {
      const quote = line[i];
      let j = i + 1;
      while (j < line.length) {
        if (line[j] === '\\') {
          j += 2;
          continue;
        }
        if (line[j] === quote) {
          j += 1;
          break;
        }
        j += 1;
      }
      tokens.push({ kind: 'string', text: line.slice(i, j) });
      i = j;
      continue;
    }
    // Number
    if (/[0-9]/.test(line[i]) && (i === 0 || !/[A-Za-z_]/.test(line[i - 1]))) {
      let j = i + 1;
      while (j < line.length && /[0-9a-fA-FxX._]/.test(line[j])) j += 1;
      tokens.push({ kind: 'number', text: line.slice(i, j) });
      i = j;
      continue;
    }
    // Identifier / keyword / type
    if (/[A-Za-z_]/.test(line[i])) {
      let j = i + 1;
      while (j < line.length && /[A-Za-z0-9_]/.test(line[j])) j += 1;
      const word = line.slice(i, j);
      if (KEYWORDS.has(word)) {
        tokens.push({ kind: 'keyword', text: word });
      } else if (/^[A-Z][A-Za-z0-9_]*$/.test(word)) {
        tokens.push({ kind: 'type', text: word });
      } else {
        tokens.push({ kind: 'plain', text: word });
      }
      i = j;
      continue;
    }
    // Plain character
    let j = i + 1;
    while (j < line.length && !/[A-Za-z0-9_"'/]/.test(line[j])) j += 1;
    tokens.push({ kind: 'plain', text: line.slice(i, j) });
    i = j;
  }
  return tokens;
}

export function windowTextLines(
  content: string,
  maxLines = 250
): { lines: string[]; totalLines: number; truncated: boolean } {
  const all = content.split(/\r?\n/);
  if (all.length <= maxLines) {
    return { lines: all, totalLines: all.length, truncated: false };
  }
  return {
    lines: all.slice(0, maxLines),
    totalLines: all.length,
    truncated: true,
  };
}
