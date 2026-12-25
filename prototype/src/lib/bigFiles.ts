import type { FsNode } from './fsTypes';

export type SizeThresholdId = 'all' | '1mb' | '5mb' | '10mb' | '50mb';

export interface SizeThresholdOption {
  id: SizeThresholdId;
  label: string;
  minBytes: number;
}

const MB = 1024 * 1024;

export const BIG_FILE_THRESHOLDS: SizeThresholdOption[] = [
  { id: 'all', label: 'All', minBytes: 0 },
  { id: '1mb', label: '> 1 MB', minBytes: 1 * MB },
  { id: '5mb', label: '> 5 MB', minBytes: 5 * MB },
  { id: '10mb', label: '> 10 MB', minBytes: 10 * MB },
  { id: '50mb', label: '> 50 MB', minBytes: 50 * MB },
];

export interface BigFilesSummary {
  count: number;
  totalBytes: number;
  largest: FsNode | null;
}

export function getBigFiles(
  nodes: FsNode[],
  options: { minBytes: number; showHidden: boolean; includeTrash?: boolean }
): FsNode[] {
  const { minBytes, showHidden, includeTrash = false } = options;
  return nodes
    .filter((n) => {
      if (n.kind === 'dir') return false;
      if (n.backend === 'remote') return false;
      if (!includeTrash && n.backend === 'trash') return false;
      if (!showHidden && n.hidden) return false;
      return n.size >= minBytes;
    })
    .sort((a, b) => {
      if (b.size !== a.size) return b.size - a.size;
      return a.name.localeCompare(b.name, undefined, { numeric: true });
    });
}

export function summarizeBigFiles(files: FsNode[]): BigFilesSummary {
  if (files.length === 0) {
    return { count: 0, totalBytes: 0, largest: null };
  }
  const totalBytes = files.reduce((sum, file) => sum + file.size, 0);
  const largest = files.reduce((best, file) => (file.size > best.size ? file : best), files[0]);
  return { count: files.length, totalBytes, largest };
}
