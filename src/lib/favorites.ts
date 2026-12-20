import type { FsNode } from './fsTypes';

export interface IncomingTransfer {
  id: string;
  senderName: string;
  senderDevice: string;
  fileName: string;
  sizeBytes: number;
  status: 'pending' | 'accepted' | 'declined' | 'done';
  progress: number;
  createdAt: number;
}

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

export function updateIncomingTransferStatus(
  transfers: IncomingTransfer[],
  id: string,
  action: 'accept' | 'decline'
): IncomingTransfer[] {
  return transfers.map((t) => {
    if (t.id !== id) return t;
    if (action === 'decline') return { ...t, status: 'declined', progress: 0 };
    return { ...t, status: 'accepted', progress: Math.max(t.progress, 25) };
  });
}

export const INITIAL_PINNED_IDS = ['dir:download', 'dir:documents', 'dir:camera'];

export const INITIAL_INCOMING_TRANSFERS: IncomingTransfer[] = [
  {
    id: 'in:1',
    senderName: 'Pixel 9 Pro',
    senderDevice: 'Android · Wi-Fi Direct',
    fileName: 'harbour_trip_photos.zip',
    sizeBytes: 18_420_000,
    status: 'pending',
    progress: 0,
    createdAt: Date.UTC(2026, 11, 14, 14, 18),
  },
  {
    id: 'in:2',
    senderName: 'Workstation',
    senderDevice: 'Linux · Local LAN',
    fileName: 'design_review_notes.pdf',
    sizeBytes: 2_310_000,
    status: 'pending',
    progress: 0,
    createdAt: Date.UTC(2026, 11, 14, 14, 12),
  },
];
