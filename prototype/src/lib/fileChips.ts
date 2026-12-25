import type { FsNode } from './fsTypes';

export interface FileChipMeta {
  label: string;
  bgVar: string;
  fgVar: string;
  typeLabel: string;
}

export function getFileExtension(name: string): string {
  const clean = name.trim();
  const dot = clean.lastIndexOf('.');
  if (dot <= 0 || dot === clean.length - 1) return '';
  return clean.slice(dot + 1).toLowerCase();
}

export function getFileChipMeta(name: string, kind: FsNode['kind'] = 'file'): FileChipMeta {
  if (kind === 'archive') {
    const ext = getFileExtension(name);
    return {
      label: ext === 'gz' ? 'TGZ' : ext === '7z' ? '7Z' : 'ZIP',
      bgVar: 'var(--chip-zip-bg)',
      fgVar: 'var(--chip-zip-fg)',
      typeLabel: 'Archive',
    };
  }

  const ext = getFileExtension(name);
  switch (ext) {
    case 'pdf':
      return {
        label: 'PDF',
        bgVar: 'var(--chip-pdf-bg)',
        fgVar: 'var(--chip-pdf-fg)',
        typeLabel: 'PDF document',
      };
    case 'zip':
    case 'tar':
    case 'gz':
    case '7z':
      return {
        label: ext === 'gz' ? 'TGZ' : ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-zip-bg)',
        fgVar: 'var(--chip-zip-fg)',
        typeLabel: 'Archive',
      };
    case 'xls':
    case 'xlsx':
    case 'csv':
      return {
        label: 'XLS',
        bgVar: 'var(--chip-xls-bg)',
        fgVar: 'var(--chip-xls-fg)',
        typeLabel: 'Spreadsheet',
      };
    case 'jpg':
    case 'jpeg':
    case 'png':
    case 'webp':
      return {
        label: ext === 'jpeg' ? 'JPG' : ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-neutral-bg)',
        fgVar: 'var(--chip-neutral-fg)',
        typeLabel: 'Image',
      };
    case 'txt':
    case 'md':
    case 'log':
      return {
        label: ext === 'md' ? 'MD' : ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-neutral-bg)',
        fgVar: 'var(--chip-neutral-fg)',
        typeLabel: ext === 'md' ? 'Markdown' : 'Text document',
      };
    case 'mp4':
    case 'mov':
    case 'mkv':
      return {
        label: ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-neutral-bg)',
        fgVar: 'var(--chip-neutral-fg)',
        typeLabel: 'Video',
      };
    case 'flac':
    case 'mp3':
    case 'wav':
      return {
        label: ext === 'flac' ? 'FLC' : ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-neutral-bg)',
        fgVar: 'var(--chip-neutral-fg)',
        typeLabel: 'Audio',
      };
    case 'apk':
      return {
        label: 'APK',
        bgVar: 'var(--chip-zip-bg)',
        fgVar: 'var(--chip-zip-fg)',
        typeLabel: 'Android package',
      };
    case 'rs':
    case 'ts':
    case 'tsx':
    case 'json':
    case 'toml':
      return {
        label: ext === 'json' ? 'JSN' : ext === 'toml' ? 'TML' : ext.toUpperCase().slice(0, 3),
        bgVar: 'var(--chip-xls-bg)',
        fgVar: 'var(--chip-xls-fg)',
        typeLabel: 'Source file',
      };
    default:
      return {
        label: ext ? ext.toUpperCase().slice(0, 3) : 'DOC',
        bgVar: 'var(--chip-neutral-bg)',
        fgVar: 'var(--chip-neutral-fg)',
        typeLabel: 'File',
      };
  }
}

export function getSlashPath(nodes: FsNode[], nodeId: string | null): string {
  if (!nodeId) return '/';
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const parts: string[] = [];
  let cursor = byId.get(nodeId);
  let guard = 0;
  while (cursor && guard < 32) {
    if (cursor.id !== 'root:internal') {
      parts.unshift(cursor.name);
    }
    cursor = cursor.parentId ? byId.get(cursor.parentId) : undefined;
    guard += 1;
  }
  return parts.length === 0 ? '/' : `/${parts.join('/')}`;
}

export function formatShortDateDayMonth(ts: number): string {
  const date = new Date(ts);
  const day = date.getUTCDate();
  const month = date.toLocaleString('en-GB', { month: 'short', timeZone: 'UTC' });
  return `${day} ${month}`;
}

export function formatFullDate(ts: number): string {
  const date = new Date(ts);
  const day = date.getUTCDate();
  const month = date.toLocaleString('en-GB', { month: 'short', timeZone: 'UTC' });
  const year = date.getUTCFullYear();
  return `${day} ${month} ${year}`;
}

export async function computeSha256Hex(input: string): Promise<string> {
  if (typeof crypto !== 'undefined' && crypto.subtle) {
    const encoded = new TextEncoder().encode(input);
    const buffer = await crypto.subtle.digest('SHA-256', encoded);
    return Array.from(new Uint8Array(buffer))
      .map((b) => b.toString(16).padStart(2, '0'))
      .join('');
  }
  let hash = 0x811c9dc5;
  for (let i = 0; i < input.length; i += 1) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, '0');
}
