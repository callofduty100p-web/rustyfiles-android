import assert from 'node:assert/strict';
import test from 'node:test';
import { formatFullDate, formatShortDateDayMonth, getFileChipMeta, getSlashPath } from './fileChips';
import type { FsNode } from './fsTypes';

test('getFileChipMeta returns expected 3-letter chips and type labels', () => {
  assert.equal(getFileChipMeta('Q3-report.pdf').label, 'PDF');
  assert.equal(getFileChipMeta('Q3-report.pdf').typeLabel, 'PDF document');
  assert.equal(getFileChipMeta('site-plan.zip', 'archive').label, 'ZIP');
  assert.equal(getFileChipMeta('budget.xlsx').label, 'XLS');
  assert.equal(getFileChipMeta('team-photo.jpg').label, 'JPG');
  assert.equal(getFileChipMeta('notes.txt').label, 'TXT');
  assert.equal(getFileChipMeta('backup.tar.gz', 'archive').label, 'TGZ');
});

test('getSlashPath builds clean slash paths omitting root:internal', () => {
  const nodes: FsNode[] = [
    { id: 'root:internal', name: 'Internal storage', parentId: null, kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
    { id: 'dir:docs', name: 'Documents', parentId: 'root:internal', kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
    { id: 'dir:reports', name: 'Reports', parentId: 'dir:docs', kind: 'dir', backend: 'local', size: 0, modifiedAt: 1 },
  ];
  assert.equal(getSlashPath(nodes, 'root:internal'), '/');
  assert.equal(getSlashPath(nodes, 'dir:docs'), '/Documents');
  assert.equal(getSlashPath(nodes, 'dir:reports'), '/Documents/Reports');
});

test('date helpers format short and full UTC dates consistently', () => {
  const ts = Date.UTC(2026, 11, 12, 10, 0);
  assert.equal(formatShortDateDayMonth(ts), '12 Dec');
  assert.equal(formatFullDate(ts), '12 Dec 2026');
});
