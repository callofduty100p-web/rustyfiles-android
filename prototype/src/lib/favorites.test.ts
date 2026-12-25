import test from 'node:test';
import assert from 'node:assert/strict';
import {
  getFavoriteNodes,
  toggleFavoriteId,
  updateIncomingTransferStatus,
  type IncomingTransfer,
} from './favorites';
import type { FsNode } from './fsTypes';

test('toggleFavoriteId adds and removes cleanly', () => {
  const added = toggleFavoriteId(['a'], 'b');
  assert.deepEqual(added, ['a', 'b']);
  const removed = toggleFavoriteId(added, 'a');
  assert.deepEqual(removed, ['b']);
});

test('getFavoriteNodes excludes trashed items and sorts folders first', () => {
  const nodes: FsNode[] = [
    { id: 'f1', name: 'notes.txt', parentId: null, kind: 'file', backend: 'local', size: 10, modifiedAt: 1 },
    { id: 'd1', name: 'Camera', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
    { id: 't1', name: 'old.zip', parentId: null, kind: 'archive', backend: 'trash', size: 50, modifiedAt: 1 },
  ];
  const favs = getFavoriteNodes(nodes, ['f1', 'd1', 't1']);
  assert.deepEqual(favs.map((f) => f.id), ['d1', 'f1']);
});

test('updateIncomingTransferStatus handles accept and decline', () => {
  const base: IncomingTransfer[] = [
    { id: '1', senderName: 'A', senderDevice: 'LAN', fileName: 'x.zip', sizeBytes: 100, status: 'pending', progress: 0, createdAt: 1 },
    { id: '2', senderName: 'B', senderDevice: 'LAN', fileName: 'y.pdf', sizeBytes: 200, status: 'pending', progress: 0, createdAt: 1 },
  ];
  const afterAccept = updateIncomingTransferStatus(base, '1', 'accept');
  assert.equal(afterAccept[0].status, 'accepted');
  assert.equal(afterAccept[0].progress, 25);
  const afterDecline = updateIncomingTransferStatus(afterAccept, '2', 'decline');
  assert.equal(afterDecline[1].status, 'declined');
});
