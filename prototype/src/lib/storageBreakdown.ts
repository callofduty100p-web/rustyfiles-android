import { getFileCategory } from './fsOps';
import type { FileCategory, FsNode } from './fsTypes';

export type StorageBucketKey = Exclude<FileCategory, 'folder'> | 'trash';

export interface StorageBucket {
  key: StorageBucketKey;
  label: string;
  bytes: number;
  count: number;
  percent: number;
  color: string;
}

export interface StorageBreakdownSummary {
  totalBytes: number;
  totalFiles: number;
  localBytes: number;
  trashBytes: number;
  buckets: StorageBucket[];
}

const BUCKET_META: Record<StorageBucketKey, { label: string; color: string }> = {
  archive: { label: 'Archives', color: '#FF9800' },
  video: { label: 'Video', color: '#9C27B0' },
  audio: { label: 'Audio', color: '#00C853' },
  image: { label: 'Images', color: '#FB8C00' },
  document: { label: 'Documents', color: '#5E6E82' },
  code: { label: 'Code', color: '#7E57C2' },
  other: { label: 'Other', color: '#8E8A94' },
  trash: { label: 'Trash', color: '#D32F2F' },
};

/**
 * Aggregate real virtual filesystem bytes by file type (plus Trash separately).
 * Excludes folders (size 0 containers) and remote hosts so local storage math stays honest.
 */
export function computeStorageBreakdown(nodes: FsNode[]): StorageBreakdownSummary {
  const totals = new Map<StorageBucketKey, { bytes: number; count: number }>();
  let localBytes = 0;
  let trashBytes = 0;
  let totalFiles = 0;

  for (const node of nodes) {
    if (node.kind === 'dir') continue;
    if (node.backend === 'remote') continue;

    const bytes = Math.max(0, node.size);
    const key: StorageBucketKey =
      node.backend === 'trash' ? 'trash' : (getFileCategory(node) as Exclude<FileCategory, 'folder'>);

    const prev = totals.get(key) ?? { bytes: 0, count: 0 };
    totals.set(key, { bytes: prev.bytes + bytes, count: prev.count + 1 });

    if (node.backend === 'trash') trashBytes += bytes;
    else localBytes += bytes;
    totalFiles += 1;
  }

  const totalBytes = localBytes + trashBytes;
  const buckets: StorageBucket[] = Array.from(totals.entries())
    .map(([key, val]) => ({
      key,
      label: BUCKET_META[key].label,
      bytes: val.bytes,
      count: val.count,
      percent: totalBytes > 0 ? Math.round((val.bytes / totalBytes) * 1000) / 10 : 0,
      color: BUCKET_META[key].color,
    }))
    .filter((b) => b.bytes > 0 || b.count > 0)
    .sort((a, b) => b.bytes - a.bytes || a.label.localeCompare(b.label));

  return {
    totalBytes,
    totalFiles,
    localBytes,
    trashBytes,
    buckets,
  };
}
