import test from 'node:test';
import assert from 'node:assert/strict';
import {
  applyRedo,
  applyTransferWithPolicy,
  applyUndo,
  BENCH_100K_COUNT,
  createArchiveFromSelection,
  createFolderNode,
  detectConflicts,
  extractArchiveToFolder,
  getSyntheticBenchEntry,
  listArchiveSubdir,
  listChildren,
  makeKeepBothName,
  renameSingleNode,
  restoreTrashedNodes,
  sanitizeArchivePath,
  trashNodes,
} from './fsOps';
import { DEFAULT_BULK_RENAME, previewBulkRename } from './bulkRename';
import { buildNameIndex, queryNameIndex } from './search';
import { computePreviewDigest, formatBytes, formatHexDump, tokenizeCodeLine } from './preview';
import type { FsNode } from './fsTypes';

const makeFixture = (): FsNode[] => [
  { id: 'root:internal', name: 'Internal storage', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1000 },
  { id: 'd1', name: 'Download', parentId: 'root:internal', kind: 'dir', backend: 'local', size: 0, modifiedAt: 1000 },
  { id: 'd2', name: 'Docs', parentId: 'root:internal', kind: 'dir', backend: 'local', size: 0, modifiedAt: 1000 },
  { id: 'f1', name: 'report.pdf', parentId: 'd1', kind: 'file', backend: 'local', size: 1200, modifiedAt: 2000, content: 'hello' },
  { id: 'f2', name: 'report.pdf', parentId: 'd2', kind: 'file', backend: 'local', size: 900, modifiedAt: 1500, content: 'old' },
  { id: 'f3', name: '.hidden', parentId: 'd1', kind: 'file', backend: 'local', hidden: true, size: 12, modifiedAt: 500 },
];

test('sanitizeArchivePath prevents zip-slip traversal', () => {
  assert.equal(sanitizeArchivePath('../../etc/passwd'), null);
  assert.equal(sanitizeArchivePath('/abs/path/file.txt'), 'abs/path/file.txt');
  assert.equal(sanitizeArchivePath('folder\\nested\\img.jpg'), 'folder/nested/img.jpg');
  assert.equal(sanitizeArchivePath('a/../b.txt'), null);
});

test('makeKeepBothName generates collision-free suffixes', () => {
  const existing = new Set(['invoice.pdf', 'invoice (2).pdf']);
  assert.equal(makeKeepBothName(existing, 'invoice.pdf'), 'invoice (3).pdf');
  assert.equal(makeKeepBothName(existing, 'other.pdf'), 'other.pdf');
});

test('listChildren respects hidden toggle and sorts folders before files', () => {
  const nodes = makeFixture();
  assert.equal(listChildren(nodes, 'd1', { showHidden: false }).length, 1);
  assert.equal(listChildren(nodes, 'd1', { showHidden: true }).length, 2);
  const rootChildren = listChildren(nodes, 'root:internal');
  assert.deepEqual(rootChildren.map((c) => c.name), ['Docs', 'Download']);
});

test('mkdir, rename, trash, restore, and undo/redo journal stay consistent', () => {
  const base = makeFixture();
  const mk = createFolderNode(base, 'd1', 'Invoices', 5000, () => 'd_new');
  assert.equal(mk.error, undefined);
  assert.ok(mk.created && mk.journal);
  const undoneMk = applyUndo(mk.nodes, mk.journal!);
  assert.equal(undoneMk.some((n) => n.id === 'd_new'), false);
  const redoneMk = applyRedo(undoneMk, mk.journal!);
  assert.equal(redoneMk.some((n) => n.id === 'd_new'), true);

  const rn = renameSingleNode(redoneMk, 'f1', 'report-final.pdf', 6000);
  assert.equal(rn.error, undefined);
  assert.equal(rn.nodes.find((n) => n.id === 'f1')?.name, 'report-final.pdf');

  const tr = trashNodes(rn.nodes, ['f1'], 7000);
  assert.equal(tr.trashedCount, 1);
  assert.equal(tr.nodes.find((n) => n.id === 'f1')?.backend, 'trash');

  const res = restoreTrashedNodes(tr.nodes, ['f1'], 8000);
  assert.equal(res.restoredCount, 1);
  assert.equal(res.nodes.find((n) => n.id === 'f1')?.backend, 'local');
});

test('conflict detection and keep_both / replace / skip policies', () => {
  const nodes = makeFixture();
  const conflicts = detectConflicts(nodes, ['f1'], 'd2', 'copy');
  assert.equal(conflicts.length, 1);
  assert.equal(conflicts[0].existingName, 'report.pdf');

  const keepBoth = applyTransferWithPolicy(
    nodes,
    ['f1'],
    'd2',
    'copy',
    new Map([['f1', 'keep_both']]),
    9000
  );
  assert.equal(keepBoth.appliedCount, 1);
  assert.ok(keepBoth.nodes.some((n) => n.parentId === 'd2' && n.name === 'report (2).pdf'));

  const skip = applyTransferWithPolicy(
    nodes,
    ['f1'],
    'd2',
    'copy',
    new Map([['f1', 'skip']]),
    9001
  );
  assert.equal(skip.appliedCount, 0);
  assert.equal(skip.skippedCount, 1);
});

test('archive create, virtual subdir browse, and extract work cleanly', () => {
  const nodes = makeFixture();
  const created = createArchiveFromSelection(nodes, ['f1'], 'd1', 'bundle', 'zip', 9000);
  assert.ok(created.archive);
  const listed = listArchiveSubdir(created.archive!, '');
  assert.equal(listed.length, 1);
  assert.equal(listed[0].name, 'report.pdf');
  const extracted = extractArchiveToFolder(created.nodes, created.archive!, 'd2', 9100);
  assert.equal(extracted.extractedCount, 1);
  assert.ok(extracted.folder);
});

test('bulk rename preserves extensions, applies numbering, and flags collisions', () => {
  const targets = [
    { id: '1', name: 'Photo A.jpg', kind: 'file' as const },
    { id: '2', name: 'Photo B.jpg', kind: 'file' as const },
  ];
  const res = previewBulkRename(targets, {
    ...DEFAULT_BULK_RENAME,
    find: 'Photo ',
    replace: 'trip_',
    caseTransform: 'lower',
    enableNumbering: true,
    numberStart: 1,
    numberPad: 2,
  });
  assert.equal(res.hasErrors, false);
  assert.deepEqual(res.rows.map((r) => r.newName), ['trip_a_01.jpg', 'trip_b_02.jpg']);

  const badRegex = previewBulkRename(targets, { ...DEFAULT_BULK_RENAME, find: '[unclosed', useRegex: true });
  assert.ok(badRegex.regexError);
  assert.equal(badRegex.hasErrors, true);
});

test('name index search handles substring, wildcard, and category filter', () => {
  const nodes = makeFixture();
  const idx = buildNameIndex(nodes, false);
  assert.equal(queryNameIndex(idx, 'rep', 'document').length, 2);
  assert.equal(queryNameIndex(idx, '*.pdf', 'all').length, 2);
  assert.equal(queryNameIndex(idx, 'hidden', 'all').length, 0);
});

test('synthetic 100k benchmark entries are deterministic and O(1)', () => {
  assert.equal(BENCH_100K_COUNT, 100_000);
  const first = getSyntheticBenchEntry(0);
  const last = getSyntheticBenchEntry(99_999);
  assert.equal(first.kind, 'dir');
  assert.equal(last.kind, 'file');
  assert.deepEqual(getSyntheticBenchEntry(42), getSyntheticBenchEntry(42));
});

test('preview helpers format bytes, hex rows, digests, and tokens', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(1536), '1.5 KB');
  assert.equal(formatHexDump('ABC').length, 1);
  assert.equal(computePreviewDigest('abc').length, 32);
  const tokens = tokenizeCodeLine('pub struct BackendId(pub u16); // id');
  assert.ok(tokens.some((t) => t.kind === 'keyword' && t.text === 'pub'));
  assert.ok(tokens.some((t) => t.kind === 'comment'));
});
