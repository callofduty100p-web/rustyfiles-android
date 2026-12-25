import type {
  ArchiveEntry,
  ArchiveFormat,
  ConflictPolicy,
  FileCategory,
  FsNode,
  JournalEntry,
  PendingConflict,
  SortDir,
  SortField,
} from './fsTypes';

export const ROOT_INTERNAL_ID = 'root:internal';
export const ROOT_SD_ID = 'root:sd';
export const BENCH_100K_ID = 'virtual:bench-100k';
export const BENCH_100K_COUNT = 100_000;

export function getExtension(name: string): string {
  const trimmed = name.trim();
  const dot = trimmed.lastIndexOf('.');
  if (dot <= 0 || dot === trimmed.length - 1) return '';
  return trimmed.slice(dot + 1).toLowerCase();
}

export function splitNameAndExt(name: string): { stem: string; ext: string } {
  const dot = name.lastIndexOf('.');
  if (dot <= 0 || dot === name.length - 1) {
    return { stem: name, ext: '' };
  }
  return { stem: name.slice(0, dot), ext: name.slice(dot) };
}

export function getFileCategory(node: Pick<FsNode, 'kind' | 'name'>): FileCategory {
  if (node.kind === 'dir') return 'folder';
  if (node.kind === 'archive') return 'archive';
  const ext = getExtension(node.name);
  if (['jpg', 'jpeg', 'png', 'webp', 'gif', 'svg', 'heic'].includes(ext)) return 'image';
  if (['pdf', 'doc', 'docx', 'xlsx', 'csv', 'txt', 'md', 'rtf'].includes(ext)) return 'document';
  if (['rs', 'ts', 'tsx', 'js', 'mjs', 'json', 'toml', 'yaml', 'yml', 'kt', 'gradle', 'css', 'html', 'sh', 'py'].includes(ext)) return 'code';
  if (['zip', 'tar', 'gz', '7z', 'rar', 'iso', 'bz2', 'xz'].includes(ext)) return 'archive';
  if (['mp3', 'flac', 'wav', 'ogg', 'm4a'].includes(ext)) return 'audio';
  if (['mp4', 'mkv', 'mov', 'webm'].includes(ext)) return 'video';
  return 'other';
}

export function isArchiveName(name: string): boolean {
  const lower = name.toLowerCase();
  return (
    lower.endsWith('.zip') ||
    lower.endsWith('.tar.gz') ||
    lower.endsWith('.tgz') ||
    lower.endsWith('.7z') ||
    lower.endsWith('.tar')
  );
}

/**
 * WP-5 security invariant: sanitize archive entry paths to prevent zip-slip traversal.
 * Strips leading slashes, drive prefixes, and rejects `..` segments.
 */
export function sanitizeArchivePath(rawPath: string): string | null {
  const normalized = rawPath.replace(/\\/g, '/').replace(/^([a-zA-Z]:)?\/+/, '');
  if (!normalized) return null;
  const parts = normalized.split('/').filter((part) => part.length > 0 && part !== '.');
  if (parts.length === 0) return null;
  if (parts.some((part) => part === '..')) return null;
  return parts.join('/');
}

/**
 * Build breadcrumb path segments from root to a given nodeId.
 */
export function getBreadcrumbs(nodes: FsNode[], nodeId: string): FsNode[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const chain: FsNode[] = [];
  let cursor: FsNode | undefined = byId.get(nodeId);
  const visited = new Set<string>();
  while (cursor && !visited.has(cursor.id)) {
    visited.add(cursor.id);
    chain.push(cursor);
    cursor = cursor.parentId ? byId.get(cursor.parentId) : undefined;
  }
  return chain.reverse();
}

export function getDisplayPath(nodes: FsNode[], nodeId: string): string {
  const crumbs = getBreadcrumbs(nodes, nodeId);
  return crumbs.map((c) => c.name).join(' / ');
}

export function listChildren(
  nodes: FsNode[],
  parentId: string,
  options: { showHidden?: boolean; sortField?: SortField; sortDir?: SortDir } = {}
): FsNode[] {
  const { showHidden = false, sortField = 'name', sortDir = 'asc' } = options;
  const items = nodes.filter(
    (n) =>
      n.parentId === parentId &&
      n.backend !== 'trash' &&
      (showHidden || (!n.hidden && !n.name.startsWith('.')))
  );
  return sortNodes(items, sortField, sortDir);
}

export function sortNodes(items: FsNode[], field: SortField, dir: SortDir): FsNode[] {
  const mult = dir === 'asc' ? 1 : -1;
  return [...items].sort((a, b) => {
    // Directories always sort before files (RustyFiles browsing convention)
    const aIsDir = a.kind === 'dir' ? 0 : 1;
    const bIsDir = b.kind === 'dir' ? 0 : 1;
    if (aIsDir !== bIsDir) return aIsDir - bIsDir;

    let cmp = 0;
    if (field === 'name') {
      cmp = a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });
    } else if (field === 'size') {
      cmp = a.size - b.size;
    } else if (field === 'modifiedAt') {
      cmp = a.modifiedAt - b.modifiedAt;
    } else if (field === 'type') {
      const extA = getExtension(a.name) || a.kind;
      const extB = getExtension(b.name) || b.kind;
      cmp = extA.localeCompare(extB) || a.name.localeCompare(b.name, undefined, { numeric: true });
    }
    return cmp !== 0 ? cmp * mult : a.name.localeCompare(b.name, undefined, { numeric: true });
  });
}

export function countDirectChildren(nodes: FsNode[], dirId: string, showHidden = false): number {
  let count = 0;
  for (const n of nodes) {
    if (n.parentId === dirId && n.backend !== 'trash' && (showHidden || (!n.hidden && !n.name.startsWith('.')))) {
      count += 1;
    }
  }
  return count;
}

/**
 * Compute unique "name (2).ext" collision-free sibling name (WP-4 keep_both policy).
 */
export function makeKeepBothName(existingNames: Set<string>, desiredName: string): string {
  if (!existingNames.has(desiredName)) return desiredName;
  const { stem, ext } = splitNameAndExt(desiredName);
  let i = 2;
  while (existingNames.has(`${stem} (${i})${ext}`)) {
    i += 1;
  }
  return `${stem} (${i})${ext}`;
}

export function collectDescendantIds(nodes: FsNode[], rootIds: string[]): Set<string> {
  const result = new Set<string>(rootIds);
  let changed = true;
  while (changed) {
    changed = false;
    for (const n of nodes) {
      if (n.parentId && result.has(n.parentId) && !result.has(n.id)) {
        result.add(n.id);
        changed = true;
      }
    }
  }
  return result;
}

export function isValidNodeName(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return 'Name cannot be empty.';
  if (trimmed === '.' || trimmed === '..') return 'Name cannot be "." or "..".';
  if (trimmed.includes('/') || trimmed.includes('\\')) return 'Name cannot contain slashes.';
  if (trimmed.length > 200) return 'Name is too long (max 200 characters).';
  return null;
}

/**
 * List immediate entries inside an archive at `subPath` (WP-5 virtual archive browsing).
 */
export function listArchiveSubdir(archive: FsNode, subPath: string): {
  name: string;
  fullPath: string;
  isDir: boolean;
  size: number;
  compressedSize: number;
  modifiedAt: number;
  entry?: ArchiveEntry;
}[] {
  const entries = archive.archiveEntries ?? [];
  const prefix = subPath ? `${subPath.replace(/^\/+|\/+$/g, '')}/` : '';
  const dirs = new Map<string, { fullPath: string; modifiedAt: number; size: number; compressedSize: number }>();
  const files: {
    name: string;
    fullPath: string;
    isDir: boolean;
    size: number;
    compressedSize: number;
    modifiedAt: number;
    entry: ArchiveEntry;
  }[] = [];

  for (const raw of entries) {
    const safe = sanitizeArchivePath(raw.path);
    if (!safe) continue;
    if (prefix && !safe.startsWith(prefix)) continue;
    const remainder = prefix ? safe.slice(prefix.length) : safe;
    if (!remainder) continue;

    const slashIdx = remainder.indexOf('/');
    if (slashIdx !== -1 || raw.isDir) {
      const dirName = slashIdx !== -1 ? remainder.slice(0, slashIdx) : remainder;
      const fullPath = `${prefix}${dirName}`;
      const existing = dirs.get(dirName);
      if (existing) {
        existing.size += raw.size;
        existing.compressedSize += raw.compressedSize;
        existing.modifiedAt = Math.max(existing.modifiedAt, raw.modifiedAt);
      } else {
        dirs.set(dirName, {
          fullPath,
          size: raw.size,
          compressedSize: raw.compressedSize,
          modifiedAt: raw.modifiedAt,
        });
      }
    } else {
      files.push({
        name: remainder,
        fullPath: safe,
        isDir: false,
        size: raw.size,
        compressedSize: raw.compressedSize,
        modifiedAt: raw.modifiedAt,
        entry: raw,
      });
    }
  }

  const dirItems = Array.from(dirs.entries())
    .sort(([a], [b]) => a.localeCompare(b, undefined, { numeric: true }))
    .map(([name, info]) => ({
      name,
      fullPath: info.fullPath,
      isDir: true,
      size: info.size,
      compressedSize: info.compressedSize,
      modifiedAt: info.modifiedAt,
    }));

  files.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
  return [...dirItems, ...files];
}

export function createFolderNode(
  nodes: FsNode[],
  parentId: string,
  rawName: string,
  now = Date.now(),
  idGen: () => string = () => `node_${now}_${Math.random().toString(36).slice(2, 7)}`
): { nodes: FsNode[]; created?: FsNode; journal?: JournalEntry; error?: string } {
  const err = isValidNodeName(rawName);
  if (err) return { nodes, error: err };
  const name = rawName.trim();
  const sibling = nodes.find(
    (n) => n.parentId === parentId && n.backend !== 'trash' && n.name.toLowerCase() === name.toLowerCase()
  );
  if (sibling) return { nodes, error: `A file or folder named "${name}" already exists.` };
  const parent = nodes.find((n) => n.id === parentId);
  const created: FsNode = {
    id: idGen(),
    name,
    parentId,
    kind: 'dir',
    backend: parent?.backend === 'remote' ? 'remote' : 'local',
    remoteId: parent?.remoteId,
    size: 0,
    modifiedAt: now,
  };
  const journal: JournalEntry = {
    id: `j_${now}_${Math.random().toString(36).slice(2, 6)}`,
    label: `Created folder "${name}"`,
    timestamp: now,
    kind: 'mkdir',
    undoPatch: { addedIds: [created.id], removedNodes: [], updatedBefore: [] },
    redoPatch: { addedNodes: [created], removedIds: [], updatedAfter: [] },
  };
  return { nodes: [...nodes, created], created, journal };
}

export function renameSingleNode(
  nodes: FsNode[],
  nodeId: string,
  rawNewName: string,
  now = Date.now()
): { nodes: FsNode[]; journal?: JournalEntry; error?: string } {
  const err = isValidNodeName(rawNewName);
  if (err) return { nodes, error: err };
  const target = nodes.find((n) => n.id === nodeId);
  if (!target) return { nodes, error: 'Item no longer exists.' };
  const newName = rawNewName.trim();
  if (newName === target.name) return { nodes };

  const collision = nodes.find(
    (n) =>
      n.id !== nodeId &&
      n.parentId === target.parentId &&
      n.backend !== 'trash' &&
      n.name.toLowerCase() === newName.toLowerCase()
  );
  if (collision) return { nodes, error: `"${newName}" already exists in this folder.` };

  const updated: FsNode = { ...target, name: newName, modifiedAt: now };
  const journal: JournalEntry = {
    id: `j_${now}_${Math.random().toString(36).slice(2, 6)}`,
    label: `Renamed "${target.name}" to "${newName}"`,
    timestamp: now,
    kind: 'rename',
    undoPatch: { addedIds: [], removedNodes: [], updatedBefore: [target] },
    redoPatch: { addedNodes: [], removedIds: [], updatedAfter: [updated] },
  };
  return {
    nodes: nodes.map((n) => (n.id === nodeId ? updated : n)),
    journal,
  };
}

export function trashNodes(
  nodes: FsNode[],
  ids: string[],
  now = Date.now()
): { nodes: FsNode[]; trashedCount: number; journal?: JournalEntry } {
  const idSet = new Set(ids);
  const before: FsNode[] = [];
  const after: FsNode[] = [];
  const next = nodes.map((n) => {
    if (!idSet.has(n.id) || n.backend === 'trash' || n.id.startsWith('root:')) return n;
    before.push(n);
    const trashed: FsNode = {
      ...n,
      backend: 'trash',
      trashedFromParentId: n.parentId,
      trashedFromPath: n.parentId ? getDisplayPath(nodes, n.parentId) : 'Internal storage',
      trashedAt: now,
    };
    after.push(trashed);
    return trashed;
  });

  if (after.length === 0) return { nodes, trashedCount: 0 };

  const label =
    after.length === 1
      ? `Moved "${after[0].name}" to Trash`
      : `Moved ${after.length} items to Trash`;
  const journal: JournalEntry = {
    id: `j_${now}_${Math.random().toString(36).slice(2, 6)}`,
    label,
    timestamp: now,
    kind: 'trash',
    undoPatch: { addedIds: [], removedNodes: [], updatedBefore: before },
    redoPatch: { addedNodes: [], removedIds: [], updatedAfter: after },
  };
  return { nodes: next, trashedCount: after.length, journal };
}

export function restoreTrashedNodes(
  nodes: FsNode[],
  ids: string[],
  now = Date.now()
): { nodes: FsNode[]; restoredCount: number; journal?: JournalEntry } {
  const idSet = new Set(ids);
  const before: FsNode[] = [];
  const after: FsNode[] = [];
  const existingIds = new Set(nodes.map((n) => n.id));
  const siblingNamesByParent = new Map<string, Set<string>>();

  for (const n of nodes) {
    if (n.backend !== 'trash' && n.parentId) {
      const s = siblingNamesByParent.get(n.parentId) ?? new Set<string>();
      s.add(n.name);
      siblingNamesByParent.set(n.parentId, s);
    }
  }

  const next = nodes.map((n) => {
    if (!idSet.has(n.id) || n.backend !== 'trash') return n;
    before.push(n);
    const targetParentId =
      n.trashedFromParentId && existingIds.has(n.trashedFromParentId)
        ? n.trashedFromParentId
        : ROOT_INTERNAL_ID;
    const siblingNames = siblingNamesByParent.get(targetParentId) ?? new Set<string>();
    const restoredName = makeKeepBothName(siblingNames, n.name);
    siblingNames.add(restoredName);
    siblingNamesByParent.set(targetParentId, siblingNames);

    const restored: FsNode = {
      ...n,
      name: restoredName,
      backend: 'local',
      parentId: targetParentId,
      trashedFromParentId: undefined,
      trashedFromPath: undefined,
      trashedAt: undefined,
    };
    after.push(restored);
    return restored;
  });

  if (after.length === 0) return { nodes, restoredCount: 0 };
  const journal: JournalEntry = {
    id: `j_${now}_${Math.random().toString(36).slice(2, 6)}`,
    label: after.length === 1 ? `Restored "${after[0].name}"` : `Restored ${after.length} items`,
    timestamp: now,
    kind: 'restore',
    undoPatch: { addedIds: [], removedNodes: [], updatedBefore: before },
    redoPatch: { addedNodes: [], removedIds: [], updatedAfter: after },
  };
  return { nodes: next, restoredCount: after.length, journal };
}

export function deletePermanently(nodes: FsNode[], ids: string[]): FsNode[] {
  const toRemove = collectDescendantIds(nodes, ids);
  return nodes.filter((n) => !toRemove.has(n.id));
}

export function detectConflicts(
  nodes: FsNode[],
  sourceIds: string[],
  targetParentId: string,
  mode: 'copy' | 'move'
): PendingConflict[] {
  const conflicts: PendingConflict[] = [];
  const targetSiblings = nodes.filter(
    (n) => n.parentId === targetParentId && n.backend !== 'trash'
  );
  const byLowerName = new Map(targetSiblings.map((n) => [n.name.toLowerCase(), n]));

  for (const sid of sourceIds) {
    const src = nodes.find((n) => n.id === sid);
    if (!src) continue;
    if (mode === 'move' && src.parentId === targetParentId) continue;
    const existing = byLowerName.get(src.name.toLowerCase());
    if (existing && existing.id !== src.id) {
      conflicts.push({
        sourceNodeId: src.id,
        sourceName: src.name,
        sourceSize: src.size,
        sourceModifiedAt: src.modifiedAt,
        existingNodeId: existing.id,
        existingName: existing.name,
        existingSize: existing.size,
        existingModifiedAt: existing.modifiedAt,
        targetParentId,
        mode,
        remainingCount: 0,
      });
    }
  }
  return conflicts.map((c, idx) => ({
    ...c,
    remainingCount: Math.max(0, conflicts.length - idx - 1),
  }));
}

export function applyTransferWithPolicy(
  nodes: FsNode[],
  sourceIds: string[],
  targetParentId: string,
  mode: 'copy' | 'move',
  policies: Map<string, ConflictPolicy>,
  now = Date.now()
): { nodes: FsNode[]; appliedCount: number; skippedCount: number; bytesMoved: number; journal?: JournalEntry } {
  const targetParent = nodes.find((n) => n.id === targetParentId);
  if (!targetParent) return { nodes, appliedCount: 0, skippedCount: 0, bytesMoved: 0 };

  let working = [...nodes];
  const addedNodes: FsNode[] = [];
  const removedNodes: FsNode[] = [];
  const updatedBefore: FsNode[] = [];
  const updatedAfter: FsNode[] = [];
  let appliedCount = 0;
  let skippedCount = 0;
  let bytesMoved = 0;

  const cloneSubtree = (src: FsNode, newParentId: string, overrideName?: string): FsNode[] => {
    const newId = `node_${now}_${Math.random().toString(36).slice(2, 8)}`;
    const copy: FsNode = {
      ...src,
      id: newId,
      name: overrideName ?? src.name,
      parentId: newParentId,
      backend: targetParent.backend === 'remote' ? 'remote' : 'local',
      remoteId: targetParent.remoteId,
      modifiedAt: now,
    };
    const out: FsNode[] = [copy];
    const children = nodes.filter((n) => n.parentId === src.id && n.backend !== 'trash');
    for (const child of children) {
      out.push(...cloneSubtree(child, newId));
    }
    return out;
  };

  for (const sid of sourceIds) {
    const src = working.find((n) => n.id === sid);
    if (!src) continue;
    // Prevent moving/copying folder into itself or its descendant
    const forbidden = collectDescendantIds(working, [src.id]);
    if (forbidden.has(targetParentId)) {
      skippedCount += 1;
      continue;
    }
    if (mode === 'move' && src.parentId === targetParentId) {
      skippedCount += 1;
      continue;
    }

    const siblings = working.filter((n) => n.parentId === targetParentId && n.backend !== 'trash');
    const existing = siblings.find(
      (n) => n.id !== src.id && n.name.toLowerCase() === src.name.toLowerCase()
    );
    const policy = existing ? (policies.get(src.id) ?? 'keep_both') : undefined;

    if (existing && policy === 'skip') {
      skippedCount += 1;
      continue;
    }

    let finalName = src.name;
    if (existing && policy === 'keep_both') {
      finalName = makeKeepBothName(new Set(siblings.map((s) => s.name)), src.name);
    } else if (existing && policy === 'replace') {
      const toRemove = collectDescendantIds(working, [existing.id]);
      for (const rem of working) {
        if (toRemove.has(rem.id)) removedNodes.push(rem);
      }
      working = working.filter((n) => !toRemove.has(n.id));
    }

    if (mode === 'copy') {
      const clones = cloneSubtree(src, targetParentId, finalName);
      working.push(...clones);
      addedNodes.push(...clones);
      bytesMoved += src.size;
      appliedCount += 1;
    } else {
      updatedBefore.push(src);
      const moved: FsNode = {
        ...src,
        name: finalName,
        parentId: targetParentId,
        backend: targetParent.backend === 'remote' ? 'remote' : 'local',
        remoteId: targetParent.remoteId,
      };
      updatedAfter.push(moved);
      working = working.map((n) => (n.id === src.id ? moved : n));
      bytesMoved += src.size;
      appliedCount += 1;
    }
  }

  if (appliedCount === 0) {
    return { nodes: working, appliedCount, skippedCount, bytesMoved };
  }

  const verb = mode === 'copy' ? 'Copied' : 'Moved';
  const journal: JournalEntry = {
    id: `j_${now}_${Math.random().toString(36).slice(2, 6)}`,
    label: `${verb} ${appliedCount} item${appliedCount === 1 ? '' : 's'} to ${targetParent.name}`,
    timestamp: now,
    kind: mode,
    undoPatch: {
      addedIds: addedNodes.map((n) => n.id),
      removedNodes,
      updatedBefore,
    },
    redoPatch: {
      addedNodes,
      removedIds: removedNodes.map((n) => n.id),
      updatedAfter,
    },
  };

  return { nodes: working, appliedCount, skippedCount, bytesMoved, journal };
}

export function applyUndo(nodes: FsNode[], entry: JournalEntry): FsNode[] {
  const addedSet = new Set(entry.undoPatch.addedIds);
  const beforeMap = new Map(entry.undoPatch.updatedBefore.map((n) => [n.id, n]));
  const next = nodes
    .filter((n) => !addedSet.has(n.id))
    .map((n) => beforeMap.get(n.id) ?? n);
  const existingIds = new Set(next.map((n) => n.id));
  for (const restored of entry.undoPatch.removedNodes) {
    if (!existingIds.has(restored.id)) next.push(restored);
  }
  return next;
}

export function applyRedo(nodes: FsNode[], entry: JournalEntry): FsNode[] {
  const removedSet = new Set(entry.redoPatch.removedIds);
  const afterMap = new Map(entry.redoPatch.updatedAfter.map((n) => [n.id, n]));
  const next = nodes
    .filter((n) => !removedSet.has(n.id))
    .map((n) => afterMap.get(n.id) ?? n);
  const existingIds = new Set(next.map((n) => n.id));
  for (const added of entry.redoPatch.addedNodes) {
    if (!existingIds.has(added.id)) next.push(added);
  }
  return next;
}

export function createArchiveFromSelection(
  nodes: FsNode[],
  sourceIds: string[],
  targetParentId: string,
  archiveName: string,
  format: ArchiveFormat,
  now = Date.now()
): { nodes: FsNode[]; archive?: FsNode; error?: string } {
  const normalizedName = archiveName.trim().endsWith(`.${format}`)
    ? archiveName.trim()
    : `${archiveName.trim()}.${format}`;
  const err = isValidNodeName(normalizedName);
  if (err) return { nodes, error: err };

  const selected = nodes.filter((n) => sourceIds.includes(n.id));
  if (selected.length === 0) return { nodes, error: 'Select at least one item to compress.' };

  const entries: ArchiveEntry[] = [];
  let totalSize = 0;

  const pushNode = (node: FsNode, prefix: string) => {
    const safe = sanitizeArchivePath(prefix ? `${prefix}/${node.name}` : node.name);
    if (!safe) return;
    if (node.kind === 'dir') {
      entries.push({ path: `${safe}/`, isDir: true, size: 0, compressedSize: 0, modifiedAt: node.modifiedAt });
      const children = nodes.filter((c) => c.parentId === node.id && c.backend !== 'trash');
      for (const child of children) pushNode(child, safe);
    } else {
      const ratio = format === '7z' ? 0.52 : format === 'tar.gz' ? 0.6 : 0.68;
      entries.push({
        path: safe,
        isDir: false,
        size: node.size,
        compressedSize: Math.max(128, Math.round(node.size * ratio)),
        modifiedAt: node.modifiedAt,
        content: node.content,
        imageUrl: node.imageUrl,
      });
      totalSize += Math.max(128, Math.round(node.size * ratio));
    }
  };

  for (const item of selected) pushNode(item, '');

  const siblings = new Set(
    nodes.filter((n) => n.parentId === targetParentId && n.backend !== 'trash').map((n) => n.name)
  );
  const finalName = makeKeepBothName(siblings, normalizedName);
  const archive: FsNode = {
    id: `node_${now}_${Math.random().toString(36).slice(2, 7)}`,
    name: finalName,
    parentId: targetParentId,
    kind: 'archive',
    backend: 'local',
    size: totalSize,
    modifiedAt: now,
    archiveFormat: format,
    archiveEntries: entries,
    mime: format === 'zip' ? 'application/zip' : format === '7z' ? 'application/x-7z-compressed' : 'application/gzip',
  };
  return { nodes: [...nodes, archive], archive };
}

export function extractArchiveToFolder(
  nodes: FsNode[],
  archive: FsNode,
  targetParentId: string,
  now = Date.now()
): { nodes: FsNode[]; folder?: FsNode; extractedCount: number } {
  const baseName = archive.name.replace(/\.(zip|tar\.gz|tgz|7z|tar)$/i, '') || 'extracted';
  const siblings = new Set(
    nodes.filter((n) => n.parentId === targetParentId && n.backend !== 'trash').map((n) => n.name)
  );
  const folderName = makeKeepBothName(siblings, baseName);
  const folderId = `node_${now}_${Math.random().toString(36).slice(2, 7)}`;
  const folder: FsNode = {
    id: folderId,
    name: folderName,
    parentId: targetParentId,
    kind: 'dir',
    backend: 'local',
    size: 0,
    modifiedAt: now,
  };

  const created: FsNode[] = [folder];
  const dirIdByPath = new Map<string, string>([['', folderId]]);
  let extractedCount = 0;

  const ensureDir = (dirPath: string): string => {
    const existing = dirIdByPath.get(dirPath);
    if (existing) return existing;
    const parts = dirPath.split('/');
    const name = parts[parts.length - 1];
    const parentPath = parts.slice(0, -1).join('/');
    const parentId = ensureDir(parentPath);
    const id = `node_${now}_${Math.random().toString(36).slice(2, 8)}`;
    created.push({
      id,
      name,
      parentId,
      kind: 'dir',
      backend: 'local',
      size: 0,
      modifiedAt: now,
    });
    dirIdByPath.set(dirPath, id);
    return id;
  };

  for (const entry of archive.archiveEntries ?? []) {
    const safe = sanitizeArchivePath(entry.path);
    if (!safe) continue;
    if (entry.isDir) {
      ensureDir(safe);
    } else {
      const parts = safe.split('/');
      const fileName = parts[parts.length - 1];
      const parentPath = parts.slice(0, -1).join('/');
      const parentId = ensureDir(parentPath);
      created.push({
        id: `node_${now}_${Math.random().toString(36).slice(2, 8)}`,
        name: fileName,
        parentId,
        kind: isArchiveName(fileName) ? 'archive' : 'file',
        backend: 'local',
        size: entry.size,
        modifiedAt: entry.modifiedAt || now,
        content: entry.content,
        imageUrl: entry.imageUrl,
      });
      extractedCount += 1;
    }
  }

  return { nodes: [...nodes, ...created], folder, extractedCount };
}

/**
 * Generate a deterministic virtual entry for the 100k-row performance benchmark folder
 * without allocating 100,000 objects on the heap (mirrors rfa-core zero-heap-per-row philosophy).
 */
export function getSyntheticBenchEntry(index: number): {
  id: string;
  name: string;
  size: number;
  modifiedAt: number;
  kind: 'file' | 'dir';
} {
  const exts = ['jpg', 'pdf', 'txt', 'rs', 'log', 'csv'];
  const prefixes = ['chunk', 'frame', 'audit', 'trace', 'export', 'note'];
  const isDir = index % 250 === 0;
  const baseDate = Date.UTC(2026, 2, 14, 14, 22, 0);
  const padded = String(index).padStart(6, '0');
  if (isDir) {
    return {
      id: `bench:${index}`,
      name: `bucket_${padded}`,
      size: 0,
      modifiedAt: baseDate - index * 1000,
      kind: 'dir',
    };
  }
  const prefix = prefixes[index % prefixes.length];
  const ext = exts[(index * 7) % exts.length];
  return {
    id: `bench:${index}`,
    name: `${prefix}_${padded}.${ext}`,
    size: 4_096 + ((index * 7919) % 4_800_000),
    modifiedAt: baseDate - index * 1200,
    kind: 'file',
  };
}
