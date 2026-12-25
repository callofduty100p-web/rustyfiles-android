import test from 'node:test';
import assert from 'node:assert/strict';
import { computeStorageBreakdown } from './storageBreakdown';
import type { FsNode } from './fsTypes';

test('computeStorageBreakdown groups file types, excludes folders and remotes, and sorts descending', () => {
  const sample: FsNode[] = [
    { id: 'd1', name: 'Docs', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
    { id: 'a1', name: 'bundle.zip', parentId: 'd1', kind: 'archive', backend: 'local', size: 5000, modifiedAt: 1 },
    { id: 'i1', name: 'a.jpg', parentId: 'd1', kind: 'file', backend: 'local', size: 2000, modifiedAt: 1 },
    { id: 'i2', name: 'b.png', parentId: 'd1', kind: 'file', backend: 'local', size: 1000, modifiedAt: 1 },
    { id: 't1', name: 'old.pdf', parentId: 'd1', kind: 'file', backend: 'trash', size: 2000, modifiedAt: 1 },
    { id: 'r1', name: 'remote.apk', parentId: null, kind: 'file', backend: 'remote', size: 999999, modifiedAt: 1 },
  ];

  const summary = computeStorageBreakdown(sample);
  assert.equal(summary.totalBytes, 10000);
  assert.equal(summary.localBytes, 8000);
  assert.equal(summary.trashBytes, 2000);
  assert.equal(summary.totalFiles, 4);
  assert.deepEqual(
    summary.buckets.map((b) => [b.key, b.bytes, b.count, b.percent]),
    [
      ['archive', 5000, 1, 50],
      ['image', 3000, 2, 30],
      ['trash', 2000, 1, 20],
    ]
  );
});

test('computeStorageBreakdown returns empty summary when no local files exist', () => {
  const summary = computeStorageBreakdown([
    { id: 'root', name: 'Internal', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
  ]);
  assert.equal(summary.totalBytes, 0);
  assert.equal(summary.totalFiles, 0);
  assert.equal(summary.buckets.length, 0);
});
