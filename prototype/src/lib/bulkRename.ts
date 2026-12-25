import { splitNameAndExt } from './fsOps';
import type { FsNode } from './fsTypes';

export type CaseTransform = 'none' | 'lower' | 'upper' | 'title' | 'kebab' | 'snake';

export interface BulkRenameOptions {
  find: string;
  replace: string;
  useRegex: boolean;
  caseSensitive: boolean;
  prefix: string;
  suffix: string;
  caseTransform: CaseTransform;
  enableNumbering: boolean;
  numberStart: number;
  numberStep: number;
  numberPad: number;
  numberPosition: 'prefix' | 'suffix';
  numberSeparator: string;
  preserveExtension: boolean;
}

export interface BulkRenamePreviewRow {
  id: string;
  oldName: string;
  newName: string;
  changed: boolean;
  error?: string;
}

export const DEFAULT_BULK_RENAME: BulkRenameOptions = {
  find: '',
  replace: '',
  useRegex: false,
  caseSensitive: false,
  prefix: '',
  suffix: '',
  caseTransform: 'none',
  enableNumbering: false,
  numberStart: 1,
  numberStep: 1,
  numberPad: 2,
  numberPosition: 'suffix',
  numberSeparator: '_',
  preserveExtension: true,
};

function applyCase(value: string, mode: CaseTransform): string {
  switch (mode) {
    case 'lower':
      return value.toLowerCase();
    case 'upper':
      return value.toUpperCase();
    case 'title':
      return value
        .toLowerCase()
        .replace(/\b([a-z])/g, (_, ch: string) => ch.toUpperCase());
    case 'kebab':
      return value
        .trim()
        .replace(/[\s_]+/g, '-')
        .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
        .toLowerCase();
    case 'snake':
      return value
        .trim()
        .replace(/[\s-]+/g, '_')
        .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
        .toLowerCase();
    default:
      return value;
  }
}

export function previewBulkRename(
  targets: Pick<FsNode, 'id' | 'name' | 'kind'>[],
  options: BulkRenameOptions,
  existingSiblingNames: Set<string> = new Set()
): { rows: BulkRenamePreviewRow[]; regexError?: string; hasErrors: boolean; changeCount: number } {
  let regex: RegExp | null = null;
  if (options.find && options.useRegex) {
    try {
      regex = new RegExp(options.find, options.caseSensitive ? 'g' : 'gi');
    } catch (e) {
      return {
        rows: targets.map((t) => ({ id: t.id, oldName: t.name, newName: t.name, changed: false })),
        regexError: e instanceof Error ? e.message : 'Invalid regular expression.',
        hasErrors: true,
        changeCount: 0,
      };
    }
  }

  const targetOldNames = new Set(targets.map((t) => t.name.toLowerCase()));
  const seenNewNames = new Map<string, number>();

  const rows: BulkRenamePreviewRow[] = targets.map((item, idx) => {
    const keepExt = options.preserveExtension && item.kind !== 'dir';
    const { stem: initialStem, ext } = keepExt
      ? splitNameAndExt(item.name)
      : { stem: item.name, ext: '' };
    let stem = initialStem;

    if (options.find) {
      if (regex) {
        stem = stem.replace(regex, options.replace);
      } else if (options.caseSensitive) {
        stem = stem.split(options.find).join(options.replace);
      } else {
        const escaped = options.find.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        stem = stem.replace(new RegExp(escaped, 'gi'), options.replace);
      }
    }

    stem = applyCase(stem, options.caseTransform);
    stem = `${options.prefix}${stem}${options.suffix}`;

    if (options.enableNumbering) {
      const num = options.numberStart + idx * Math.max(1, options.numberStep);
      const token = String(num).padStart(Math.max(1, options.numberPad), '0');
      const sep = options.numberSeparator;
      stem =
        options.numberPosition === 'prefix'
          ? `${token}${sep}${stem}`
          : `${stem}${sep}${token}`;
    }

    const newName = `${stem}${ext}`;
    const lower = newName.toLowerCase();
    seenNewNames.set(lower, (seenNewNames.get(lower) ?? 0) + 1);

    let error: string | undefined;
    if (!newName.trim()) error = 'Resulting name is empty.';
    else if (newName.includes('/') || newName.includes('\\')) error = 'Name cannot contain slashes.';

    return {
      id: item.id,
      oldName: item.name,
      newName,
      changed: newName !== item.name,
      error,
    };
  });

  // Collision check across batch and non-selected siblings
  const staticSiblings = new Set(
    Array.from(existingSiblingNames)
      .map((s) => s.toLowerCase())
      .filter((s) => !targetOldNames.has(s))
  );

  for (const row of rows) {
    if (row.error) continue;
    const lower = row.newName.toLowerCase();
    if ((seenNewNames.get(lower) ?? 0) > 1) {
      row.error = 'Duplicate name in batch.';
    } else if (row.changed && staticSiblings.has(lower)) {
      row.error = 'Conflicts with existing item.';
    }
  }

  return {
    rows,
    hasErrors: rows.some((r) => Boolean(r.error)),
    changeCount: rows.filter((r) => r.changed).length,
  };
}
