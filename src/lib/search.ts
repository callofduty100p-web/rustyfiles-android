import { getDisplayPath, getFileCategory } from './fsOps';
import type { FileCategory, FsNode } from './fsTypes';

export type SearchFilter = 'all' | 'folder' | 'image' | 'document' | 'code' | 'archive' | 'media';

export interface SearchIndexEntry {
  node: FsNode;
  lowerName: string;
  parentPath: string;
  category: FileCategory;
}

export function buildNameIndex(nodes: FsNode[], includeHidden = false): SearchIndexEntry[] {
  const entries: SearchIndexEntry[] = [];
  for (const node of nodes) {
    if (node.backend === 'trash') continue;
    if (node.id.startsWith('root:')) continue;
    if (!includeHidden && (node.hidden || node.name.startsWith('.'))) continue;
    entries.push({
      node,
      lowerName: node.name.toLowerCase(),
      parentPath: node.parentId ? getDisplayPath(nodes, node.parentId) : 'Internal storage',
      category: getFileCategory(node),
    });
  }
  return entries;
}

export function queryNameIndex(
  index: SearchIndexEntry[],
  rawQuery: string,
  filter: SearchFilter = 'all'
): SearchIndexEntry[] {
  const query = rawQuery.trim().toLowerCase();
  const hasWildcard = query.includes('*') || query.includes('?');
  const wildcardRegex = hasWildcard
    ? new RegExp(
        `^${query
          .replace(/[.+^${}()|[\]\\]/g, '\\$&')
          .replace(/\*/g, '.*')
          .replace(/\?/g, '.')}$`,
        'i'
      )
    : null;

  const matched: { entry: SearchIndexEntry; score: number }[] = [];

  for (const entry of index) {
    if (filter !== 'all') {
      if (filter === 'media') {
        if (entry.category !== 'audio' && entry.category !== 'video') continue;
      } else if (entry.category !== filter) {
        continue;
      }
    }

    if (!query) {
      matched.push({ entry, score: 0 });
      continue;
    }

    if (wildcardRegex) {
      if (wildcardRegex.test(entry.node.name)) {
        matched.push({ entry, score: 20 });
      }
      continue;
    }

    const idx = entry.lowerName.indexOf(query);
    if (idx === -1) {
      // Subsequence fuzzy fallback for short queries
      let qPos = 0;
      for (let i = 0; i < entry.lowerName.length && qPos < query.length; i += 1) {
        if (entry.lowerName[i] === query[qPos]) qPos += 1;
      }
      if (qPos === query.length) {
        matched.push({ entry, score: 1 });
      }
      continue;
    }

    const score = entry.lowerName === query ? 100 : idx === 0 ? 50 : 25;
    matched.push({ entry, score });
  }

  return matched
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      const aDir = a.entry.node.kind === 'dir' ? 0 : 1;
      const bDir = b.entry.node.kind === 'dir' ? 0 : 1;
      if (aDir !== bDir) return aDir - bDir;
      return a.entry.node.name.localeCompare(b.entry.node.name, undefined, { numeric: true });
    })
    .map((m) => m.entry);
}
