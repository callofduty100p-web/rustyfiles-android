import type {
  CategoryStat,
  FileCategory,
  FsNode,
  SortDirection,
  SortField,
  StorageBreakdown,
} from '../types/fs';

export const ROOT_ID = 'root';
export const TOTAL_DEVICE_CAPACITY = 128 * 1024 * 1024 * 1024; // 128 GB
export const SYSTEM_OS_BYTES = 18.4 * 1024 * 1024 * 1024; // 18.4 GB Android OS baseline
export const TRASH_RETENTION_DAYS = 30;
export const MS_PER_DAY = 24 * 60 * 60 * 1000;

const naturalCollator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: 'base',
});

export function detectExtension(name: string): string {
  if (name.startsWith('.') && name.indexOf('.', 1) === -1) return '';
  const idx = name.lastIndexOf('.');
  if (idx <= 0 || idx === name.length - 1) return '';
  return name.slice(idx + 1).toLowerCase();
}

export function categorizeFile(name: string, type: 'folder' | 'file'): FileCategory {
  if (type === 'folder') return 'folder';
  const ext = detectExtension(name);
  if (['jpg', 'jpeg', 'png', 'webp', 'gif', 'svg', 'heic', 'avif'].includes(ext)) return 'image';
  if (['mp4', 'mkv', 'mov', 'webm', 'avi'].includes(ext)) return 'video';
  if (['mp3', 'flac', 'wav', 'm4a', 'ogg', 'aac'].includes(ext)) return 'audio';
  if (['zip', 'tar', 'gz', '7z', 'rar', 'bz2'].includes(ext)) return 'archive';
  if (ext === 'apk' || ext === 'aab') return 'apk';
  if (
    ['rs', 'ts', 'tsx', 'js', 'jsx', 'kt', 'java', 'py', 'json', 'toml', 'yaml', 'yml', 'xml', 'html', 'css', 'sh', 'sql'].includes(
      ext
    )
  ) {
    return 'code';
  }
  if (['pdf', 'doc', 'docx', 'txt', 'md', 'csv', 'xls', 'xlsx', 'ppt', 'pptx', 'rtf'].includes(ext)) {
    return 'document';
  }
  return 'other';
}

export function formatBytes(bytes: number, decimals = 1): string {
  if (bytes <= 0 || !Number.isFinite(bytes)) return '0 B';
  const k = 1024;
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(k)), units.length - 1);
  const value = bytes / Math.pow(k, i);
  if (i === 0) return `${Math.round(value)} B`;
  return `${value.toFixed(value >= 100 ? 0 : decimals)} ${units[i]}`;
}

export function formatRelativeDate(timestamp: number, now = Date.now()): string {
  const diffMs = now - timestamp;
  const diffMin = Math.floor(diffMs / 60000);
  if (diffMin < 1) return 'Just now';
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  const diffDays = Math.floor(diffHr / 24);
  if (diffDays === 1) return 'Yesterday';
  if (diffDays < 7) return `${diffDays}d ago`;
  const d = new Date(timestamp);
  return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: diffDays > 300 ? 'numeric' : undefined });
}

export function formatDuration(seconds?: number): string {
  if (!seconds || seconds <= 0) return '0:00';
  const mins = Math.floor(seconds / 60);
  const secs = Math.floor(seconds % 60);
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

export function getDaysRemainingInTrash(trashedAt?: number, now = Date.now()): number {
  if (!trashedAt) return TRASH_RETENTION_DAYS;
  const elapsedDays = Math.floor((now - trashedAt) / MS_PER_DAY);
  return Math.max(0, TRASH_RETENTION_DAYS - elapsedDays);
}

export function validateNodeName(
  rawName: string,
  siblings: FsNode[],
  excludeId?: string
): string | null {
  const name = rawName.trim();
  if (!name) return 'Enter a name.';
  if (name === '.' || name === '..') return 'That name is reserved.';
  if (/[\\/:*?"<>|]/.test(name)) return 'Avoid characters: \\ / : * ? " < > |';
  if (name.length > 120) return 'Keep names under 120 characters.';
  const conflict = siblings.some(
    (s) => s.id !== excludeId && !s.trashedAt && s.name.toLowerCase() === name.toLowerCase()
  );
  if (conflict) return `"${name}" already exists in this folder.`;
  return null;
}

export function makeUniqueName(desired: string, existingNames: string[]): string {
  const lowerSet = new Set(existingNames.map((n) => n.toLowerCase()));
  if (!lowerSet.has(desired.toLowerCase())) return desired;

  const ext = detectExtension(desired);
  const base = ext ? desired.slice(0, -(ext.length + 1)) : desired;
  let counter = 1;
  while (counter < 999) {
    const candidate = ext ? `${base} (${counter}).${ext}` : `${base} (${counter})`;
    if (!lowerSet.has(candidate.toLowerCase())) return candidate;
    counter += 1;
  }
  return `${base}-${Date.now()}`;
}

export function getBreadcrumbs(nodes: FsNode[], folderId: string): FsNode[] {
  const map = new Map(nodes.map((n) => [n.id, n]));
  const chain: FsNode[] = [];
  let cursor: FsNode | undefined = map.get(folderId);
  let guard = 0;
  while (cursor && guard < 32) {
    chain.unshift(cursor);
    cursor = cursor.parentId ? map.get(cursor.parentId) : undefined;
    guard += 1;
  }
  return chain;
}

export function getNodePath(nodes: FsNode[], nodeId: string): string {
  const chain = getBreadcrumbs(nodes, nodeId);
  if (chain.length === 0) return '/Internal Storage';
  return '/' + chain.map((n) => n.name).join('/');
}

export function getDescendantIds(nodes: FsNode[], rootId: string): Set<string> {
  const childrenByParent = new Map<string, FsNode[]>();
  for (const n of nodes) {
    if (!n.parentId) continue;
    const list = childrenByParent.get(n.parentId);
    if (list) list.push(n);
    else childrenByParent.set(n.parentId, [n]);
  }
  const visited = new Set<string>();
  const stack = [rootId];
  while (stack.length > 0) {
    const current = stack.pop()!;
    const kids = childrenByParent.get(current) ?? [];
    for (const kid of kids) {
      if (!visited.has(kid.id)) {
        visited.add(kid.id);
        if (kid.type === 'folder') stack.push(kid.id);
      }
    }
  }
  return visited;
}

export function computeFolderMetrics(
  nodes: FsNode[],
  folderId: string
): { bytes: number; itemCount: number } {
  const descendants = getDescendantIds(nodes, folderId);
  let bytes = 0;
  let itemCount = 0;
  for (const n of nodes) {
    if (n.trashedAt) continue;
    if (n.parentId === folderId) itemCount += 1;
    if (descendants.has(n.id) && n.type === 'file') {
      bytes += n.size;
    }
  }
  return { bytes, itemCount };
}

export function sortNodes(
  items: FsNode[],
  field: SortField,
  direction: SortDirection,
  naturalSort = true,
  folderSizeMap?: Map<string, number>
): FsNode[] {
  const dir = direction === 'asc' ? 1 : -1;
  return [...items].sort((a, b) => {
    // Folders always stay above files
    if (a.type !== b.type) {
      return a.type === 'folder' ? -1 : 1;
    }
    let cmp = 0;
    if (field === 'name') {
      cmp = naturalSort
        ? naturalCollator.compare(a.name, b.name)
        : a.name.toLowerCase().localeCompare(b.name.toLowerCase());
    } else if (field === 'size') {
      const sizeA = a.type === 'folder' ? folderSizeMap?.get(a.id) ?? 0 : a.size;
      const sizeB = b.type === 'folder' ? folderSizeMap?.get(b.id) ?? 0 : b.size;
      cmp = sizeA - sizeB;
    } else if (field === 'modifiedAt') {
      cmp = a.modifiedAt - b.modifiedAt;
    } else if (field === 'category') {
      cmp = a.category.localeCompare(b.category) || naturalCollator.compare(a.name, b.name);
    }
    if (cmp === 0) {
      cmp = naturalCollator.compare(a.name, b.name);
    }
    return cmp * dir;
  });
}

export function isInsideProtectedFolder(nodes: FsNode[], targetId: string): boolean {
  const map = new Map(nodes.map((n) => [n.id, n]));
  let cursor = map.get(targetId);
  let guard = 0;
  while (cursor && guard < 32) {
    if (cursor.protected) return true;
    cursor = cursor.parentId ? map.get(cursor.parentId) : undefined;
    guard += 1;
  }
  return false;
}

export function listVisibleChildren(
  nodes: FsNode[],
  folderId: string,
  options: {
    showHidden: boolean;
    searchQuery: string;
    categoryFilter?: FileCategory | 'all';
    sortField: SortField;
    sortDirection: SortDirection;
    naturalSort: boolean;
  }
): FsNode[] {
  const q = options.searchQuery.trim().toLowerCase();
  const folderSizeMap = new Map<string, number>();

  let candidates: FsNode[];
  if (q) {
    const scope = getDescendantIds(nodes, folderId);
    candidates = nodes.filter(
      (n) => !n.trashedAt && scope.has(n.id) && n.name.toLowerCase().includes(q)
    );
  } else {
    candidates = nodes.filter((n) => !n.trashedAt && n.parentId === folderId);
  }

  if (!options.showHidden) {
    candidates = candidates.filter((n) => !n.hidden && !n.name.startsWith('.'));
  }

  if (options.categoryFilter && options.categoryFilter !== 'all') {
    candidates = candidates.filter(
      (n) => n.category === options.categoryFilter || (n.type === 'folder' && !q && options.categoryFilter === 'folder')
    );
  }

  if (options.sortField === 'size') {
    for (const c of candidates) {
      if (c.type === 'folder') {
        folderSizeMap.set(c.id, computeFolderMetrics(nodes, c.id).bytes);
      }
    }
  }

  return sortNodes(candidates, options.sortField, options.sortDirection, options.naturalSort, folderSizeMap);
}

const CATEGORY_META: Array<{
  category: Exclude<FileCategory, 'folder'>;
  label: string;
  color: string;
}> = [
  { category: 'image', label: 'Images', color: '#d05324' },
  { category: 'video', label: 'Videos', color: '#2563eb' },
  { category: 'audio', label: 'Audio', color: '#0d9488' },
  { category: 'document', label: 'Documents', color: '#d97706' },
  { category: 'archive', label: 'Archives', color: '#64748b' },
  { category: 'apk', label: 'App packages', color: '#16a34a' },
  { category: 'code', label: 'Source & text', color: '#4f46e5' },
  { category: 'other', label: 'Other files', color: '#94a3b8' },
];

export function computeStorageBreakdown(
  nodes: FsNode[],
  totalCapacityBytes = TOTAL_DEVICE_CAPACITY
): StorageBreakdown {
  const buckets = new Map<Exclude<FileCategory, 'folder'>, { bytes: number; count: number }>();
  for (const meta of CATEGORY_META) {
    buckets.set(meta.category, { bytes: 0, count: 0 });
  }

  let fileUsedBytes = 0;
  let trashBytes = 0;
  const activeFiles: FsNode[] = [];

  for (const n of nodes) {
    if (n.type !== 'file') continue;
    if (n.trashedAt) {
      trashBytes += n.size;
      continue;
    }
    fileUsedBytes += n.size;
    activeFiles.push(n);
    const key = n.category === 'folder' ? 'other' : n.category;
    const prev = buckets.get(key) ?? { bytes: 0, count: 0 };
    buckets.set(key, { bytes: prev.bytes + n.size, count: prev.count + 1 });
  }

  const categories: CategoryStat[] = CATEGORY_META.map((meta) => ({
    ...meta,
    bytes: buckets.get(meta.category)?.bytes ?? 0,
    count: buckets.get(meta.category)?.count ?? 0,
  })).sort((a, b) => b.bytes - a.bytes);

  const usedBytes = fileUsedBytes + trashBytes;
  const freeBytes = Math.max(0, totalCapacityBytes - usedBytes);
  const largestFiles = [...activeFiles].sort((a, b) => b.size - a.size).slice(0, 8);

  return {
    totalCapacityBytes,
    usedBytes,
    trashBytes,
    freeBytes,
    categories,
    largestFiles,
  };
}

export function trashNodes(nodes: FsNode[], ids: string[], now = Date.now()): FsNode[] {
  const idSet = new Set(ids);
  const toTrash = new Set<string>();

  for (const id of idSet) {
    const node = nodes.find((n) => n.id === id);
    if (!node || node.id === ROOT_ID || node.protected || node.trashedAt) continue;
    toTrash.add(id);
    if (node.type === 'folder') {
      for (const desc of getDescendantIds(nodes, id)) {
        toTrash.add(desc);
      }
    }
  }

  return nodes.map((n) => {
    if (!toTrash.has(n.id)) return n;
    // Only top-level selected items keep direct originalParentId for restore; children follow
    return {
      ...n,
      trashedAt: now,
      originalParentId: idSet.has(n.id) ? n.parentId : n.originalParentId ?? n.parentId,
    };
  });
}

export function restoreNodes(nodes: FsNode[], ids: string[]): FsNode[] {
  const idSet = new Set(ids);
  const toRestore = new Set<string>();

  for (const id of idSet) {
    const node = nodes.find((n) => n.id === id);
    if (!node || !node.trashedAt) continue;
    toRestore.add(id);
    if (node.type === 'folder') {
      for (const desc of getDescendantIds(nodes, id)) {
        toRestore.add(desc);
      }
    }
  }

  const activeFolderIds = new Set(
    nodes.filter((n) => n.type === 'folder' && (!n.trashedAt || toRestore.has(n.id))).map((n) => n.id)
  );

  return nodes.map((n) => {
    if (!toRestore.has(n.id)) return n;
    const candidateParent = n.originalParentId ?? n.parentId ?? ROOT_ID;
    const safeParent = activeFolderIds.has(candidateParent) ? candidateParent : ROOT_ID;
    return {
      ...n,
      parentId: idSet.has(n.id) ? safeParent : n.parentId,
      trashedAt: undefined,
      originalParentId: undefined,
    };
  });
}

export function permanentlyDeleteNodes(nodes: FsNode[], ids: string[]): FsNode[] {
  const toRemove = new Set<string>();
  for (const id of ids) {
    const node = nodes.find((n) => n.id === id);
    if (!node || node.id === ROOT_ID) continue;
    toRemove.add(id);
    if (node.type === 'folder') {
      for (const desc of getDescendantIds(nodes, id)) {
        toRemove.add(desc);
      }
    }
  }
  return nodes.filter((n) => !toRemove.has(n.id));
}

export function moveOrCopyNodes(
  nodes: FsNode[],
  ids: string[],
  destinationFolderId: string,
  mode: 'move' | 'copy',
  now = Date.now(),
  idGenerator: () => string = () => `node_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`
): { nodes: FsNode[]; error?: string } {
  const dest = nodes.find((n) => n.id === destinationFolderId && n.type === 'folder' && !n.trashedAt);
  if (!dest) return { nodes, error: 'Destination folder not found.' };
  if (isInsideProtectedFolder(nodes, destinationFolderId)) {
    return { nodes, error: 'Cannot write into a protected system folder.' };
  }

  const destSiblingNames = nodes
    .filter((n) => n.parentId === destinationFolderId && !n.trashedAt)
    .map((n) => n.name);

  if (mode === 'move') {
    for (const id of ids) {
      const node = nodes.find((n) => n.id === id);
      if (!node || node.id === ROOT_ID) continue;
      if (node.id === destinationFolderId) {
        return { nodes, error: 'Cannot move a folder into itself.' };
      }
      if (node.type === 'folder' && getDescendantIds(nodes, id).has(destinationFolderId)) {
        return { nodes, error: 'Cannot move a folder into its own subfolder.' };
      }
      if (node.protected) {
        return { nodes, error: 'Protected system folders cannot be moved.' };
      }
    }

    const usedNames = [...destSiblingNames];
    const updated = nodes.map((n) => {
      if (!ids.includes(n.id) || n.parentId === destinationFolderId) return n;
      const nextName = makeUniqueName(n.name, usedNames);
      usedNames.push(nextName);
      return {
        ...n,
        name: nextName,
        parentId: destinationFolderId,
        modifiedAt: now,
      };
    });
    return { nodes: updated };
  }

  // Copy mode (deep-clone folders and their descendants)
  const newNodes: FsNode[] = [];
  const usedNames = [...destSiblingNames];

  const cloneRecursive = (source: FsNode, newParentId: string, renameUnique: boolean) => {
    const newId = idGenerator();
    const name = renameUnique ? makeUniqueName(source.name, usedNames) : source.name;
    if (renameUnique) usedNames.push(name);
    newNodes.push({
      ...source,
      id: newId,
      name,
      parentId: newParentId,
      createdAt: now,
      modifiedAt: now,
      protected: false,
      trashedAt: undefined,
      originalParentId: undefined,
    });
    if (source.type === 'folder') {
      const children = nodes.filter((n) => n.parentId === source.id && !n.trashedAt);
      for (const child of children) {
        cloneRecursive(child, newId, false);
      }
    }
  };

  for (const id of ids) {
    const node = nodes.find((n) => n.id === id && !n.trashedAt);
    if (!node || node.id === ROOT_ID) continue;
    if (node.type === 'folder' && getDescendantIds(nodes, id).has(destinationFolderId)) {
      return { nodes, error: 'Cannot copy a folder into its own subfolder.' };
    }
    cloneRecursive(node, destinationFolderId, true);
  }

  return { nodes: [...nodes, ...newNodes] };
}

export function isTextEditable(node: FsNode): boolean {
  if (node.type !== 'file') return false;
  if (typeof node.content === 'string') return true;
  const ext = node.extension ?? detectExtension(node.name);
  return ['txt', 'md', 'json', 'csv', 'toml', 'yaml', 'yml', 'rs', 'kt', 'ts', 'tsx', 'js', 'css', 'html', 'sh', 'log', 'xml'].includes(
    ext
  );
}

export function computeSimpleChecksum(input: string): string {
  let hash = 2166136261;
  for (let i = 0; i < input.length; i += 1) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(16).padStart(8, '0');
}
