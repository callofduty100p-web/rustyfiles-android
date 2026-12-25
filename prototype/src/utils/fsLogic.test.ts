import test from 'node:test';
import assert from 'node:assert/strict';
import {
  categorizeFile,
  computeStorageBreakdown,
  formatBytes,
  getBreadcrumbs,
  getDaysRemainingInTrash,
  makeUniqueName,
  moveOrCopyNodes,
  permanentlyDeleteNodes,
  restoreNodes,
  sortNodes,
  trashNodes,
  validateNodeName,
} from './fsLogic';
import type { FsNode } from '../types/fs';

const now = 1_700_000_000_000;

function sampleTree(): FsNode[] {
  return [
    {
      id: 'root',
      name: 'Internal Storage',
      parentId: null,
      type: 'folder',
      size: 0,
      category: 'folder',
      createdAt: now,
      modifiedAt: now,
    },
    {
      id: 'docs',
      name: 'Documents',
      parentId: 'root',
      type: 'folder',
      size: 0,
      category: 'folder',
      createdAt: now,
      modifiedAt: now,
    },
    {
      id: 'sys',
      name: 'Android',
      parentId: 'root',
      type: 'folder',
      size: 0,
      category: 'folder',
      protected: true,
      createdAt: now,
      modifiedAt: now,
    },
    {
      id: 'f1',
      name: 'note10.txt',
      parentId: 'docs',
      type: 'file',
      size: 1024,
      category: 'document',
      createdAt: now,
      modifiedAt: now - 5000,
    },
    {
      id: 'f2',
      name: 'note2.txt',
      parentId: 'docs',
      type: 'file',
      size: 2048,
      category: 'document',
      createdAt: now,
      modifiedAt: now - 1000,
    },
    {
      id: 'p1',
      name: 'shot.jpg',
      parentId: 'root',
      type: 'file',
      size: 5_000_000,
      category: 'image',
      createdAt: now,
      modifiedAt: now,
    },
  ];
}

test('natural sort puts note2.txt before note10.txt and keeps folders first', () => {
  const nodes = sampleTree();
  const subset = [nodes[3], nodes[4], nodes[1]]; // f1, f2, docs
  const sorted = sortNodes(subset, 'name', 'asc', true);
  assert.deepEqual(
    sorted.map((n) => n.name),
    ['Documents', 'note2.txt', 'note10.txt']
  );
});

test('formatBytes formats sizes cleanly', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(1024), '1.0 KB');
  assert.equal(formatBytes(15 * 1024 * 1024), '15.0 MB');
});

test('categorizeFile maps common Android extensions', () => {
  assert.equal(categorizeFile('photo.heic', 'file'), 'image');
  assert.equal(categorizeFile('backup.zip', 'file'), 'archive');
  assert.equal(categorizeFile('app-release.apk', 'file'), 'apk');
  assert.equal(categorizeFile('main.rs', 'file'), 'code');
  assert.equal(categorizeFile('clip.mp4', 'file'), 'video');
});

test('validateNodeName rejects empty, invalid characters, and duplicates', () => {
  const nodes = sampleTree();
  const docsChildren = nodes.filter((n) => n.parentId === 'docs');
  assert.ok(validateNodeName('   ', docsChildren));
  assert.ok(validateNodeName('bad/name', docsChildren));
  assert.ok(validateNodeName('NOTE2.TXT', docsChildren));
  assert.equal(validateNodeName('project_plan.md', docsChildren), null);
});

test('makeUniqueName appends numbered suffix on collision', () => {
  assert.equal(makeUniqueName('report.pdf', ['report.pdf', 'report (1).pdf']), 'report (2).pdf');
  assert.equal(makeUniqueName('Photos', ['photos']), 'Photos (1)');
});

test('trashNodes respects protected folders and restoreNodes recovers original parent', () => {
  const nodes = sampleTree();
  const trashed = trashNodes(nodes, ['docs', 'sys'], now);
  assert.equal(trashed.find((n) => n.id === 'sys')?.trashedAt, undefined);
  assert.equal(trashed.find((n) => n.id === 'docs')?.trashedAt, now);
  assert.equal(trashed.find((n) => n.id === 'f1')?.trashedAt, now);

  assert.equal(getDaysRemainingInTrash(now, now + 4 * 86_400_000), 26);

  const restored = restoreNodes(trashed, ['docs']);
  assert.equal(restored.find((n) => n.id === 'docs')?.trashedAt, undefined);
  assert.equal(restored.find((n) => n.id === 'f1')?.parentId, 'docs');

  const purged = permanentlyDeleteNodes(trashed, ['docs']);
  assert.equal(purged.find((n) => n.id === 'docs'), undefined);
  assert.equal(purged.find((n) => n.id === 'f1'), undefined);
});

test('moveOrCopyNodes blocks moving folder into descendant and handles copy renaming', () => {
  const nodes = sampleTree();
  const badMove = moveOrCopyNodes(nodes, ['docs'], 'docs', 'move', now);
  assert.ok(badMove.error);

  const copyRes = moveOrCopyNodes(nodes, ['f2'], 'docs', 'copy', now, () => 'copied_id');
  assert.equal(copyRes.error, undefined);
  const copied = copyRes.nodes.find((n) => n.id === 'copied_id');
  assert.equal(copied?.name, 'note2 (1).txt');
  assert.equal(copied?.parentId, 'docs');
});

test('computeStorageBreakdown calculates category totals and largest files', () => {
  const nodes = sampleTree();
  const stats = computeStorageBreakdown(nodes, 100_000_000);
  assert.equal(stats.usedBytes, 5_003_072);
  assert.equal(stats.largestFiles[0]?.id, 'p1');
  assert.equal(getBreadcrumbs(nodes, 'docs').map((n) => n.name).join(' / '), 'Internal Storage / Documents');
});
