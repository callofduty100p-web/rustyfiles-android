import type { FsNode } from './fsTypes';


export function toggleFavoriteId(pinnedIds: string[], id: string): string[] {
  return pinnedIds.includes(id)
    ? pinnedIds.filter((item) => item !== id)
    : [...pinnedIds, id];
}

export function getFavoriteNodes(nodes: FsNode[], pinnedIds: string[]): FsNode[] {
  const idSet = new Set(pinnedIds);
  return nodes
    .filter((n) => idSet.has(n.id) && n.backend !== 'trash')
    .sort((a, b) => {
      const aDir = a.kind === 'dir' ? 0 : 1;
      const bDir = b.kind === 'dir' ? 0 : 1;
      if (aDir !== bDir) return aDir - bDir;
      return a.name.localeCompare(b.name, undefined, { numeric: true });
    });
}


export const INITIAL_PINNED_IDS = ['dir:download', 'dir:documents', 'dir:camera'];
