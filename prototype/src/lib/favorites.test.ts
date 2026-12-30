import test from 'node:test';
import assert from 'node:assert/strict';
import {
  getFavoriteNodes,
  toggleFavoriteId,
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
