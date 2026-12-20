import assert from 'node:assert/strict';
import test from 'node:test';
import { BIG_FILE_THRESHOLDS, getBigFiles, summarizeBigFiles } from './bigFiles';
import type { FsNode } from './fsTypes';

const MB = 1024 * 1024;

const SAMPLE: FsNode[] = [
  { id: 'd1', name: 'Docs', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
  { id: 'f1', name: 'tiny.txt', parentId: 'd1', kind: 'file', backend: 'local', size: 1200, modifiedAt: 2 },
  { id: 'f2', name: 'video.mp4', parentId: 'd1', kind: 'file', backend: 'local', size: 42 * MB, modifiedAt: 3 },
  { id: 'a1', name: 'bundle.zip', parentId: 'd1', kind: 'archive', backend: 'local', size: 52 * MB, modifiedAt: 4 },
  { id: 'h1', name: '.hidden_big.bin', parentId: 'd1', kind: 'file', backend: 'local', hidden: true, size: 12 * MB, modifiedAt: 5 },
  { id: 't1', name: 'trashed.iso', parentId: 'd1', kind: 'file', backend: 'trash', size: 80 * MB, modifiedAt: 6 },
  { id: 'r1', name: 'remote.apk', parentId: null, kind: 'file', backend: 'remote', size: 60 * MB, modifiedAt: 7 },
];

test('getBigFiles sorts largest first and excludes dirs, remotes, trash, and hidden files', () => {
  const result = getBigFiles(SAMPLE, { minBytes: 1 * MB, showHidden: false });
  assert.deepEqual(result.map((n) => n.id), ['a1', 'f2']);

  const withHidden = getBigFiles(SAMPLE, { minBytes: 10 * MB, showHidden: true });
  assert.deepEqual(withHidden.map((n) => n.id), ['a1', 'f2', 'h1']);

  const over50 = BIG_FILE_THRESHOLDS.find((t) => t.id === '50mb')!;
  assert.deepEqual(
    getBigFiles(SAMPLE, { minBytes: over50.minBytes, showHidden: true }).map((n) => n.id),
    ['a1']
  );
});

test('summarizeBigFiles returns count, totalBytes, and largest item', () => {
  const files = getBigFiles(SAMPLE, { minBytes: 1 * MB, showHidden: false });
  const summary = summarizeBigFiles(files);
  assert.equal(summary.count, 2);
  assert.equal(summary.totalBytes, 94 * MB);
  assert.equal(summary.largest?.id, 'a1');

  const empty = summarizeBigFiles([]);
  assert.equal(empty.count, 0);
  assert.equal(empty.totalBytes, 0);
  assert.equal(empty.largest, null);
});
