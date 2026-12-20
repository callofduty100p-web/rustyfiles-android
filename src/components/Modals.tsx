import { useEffect, useMemo, useState } from 'react';
import { AlertTriangle, Check, ChevronRight, Folder, X } from 'lucide-react';
import {
  DEFAULT_BULK_RENAME,
  previewBulkRename,
  type BulkRenameOptions,
  type CaseTransform,
} from '../lib/bulkRename';
import { ROOT_INTERNAL_ID, collectDescendantIds, getDisplayPath } from '../lib/fsOps';
import type { ArchiveFormat, ConflictPolicy, FsNode, PendingConflict } from '../lib/fsTypes';
import { computePreviewDigest, formatBytes, formatDateTime } from '../lib/preview';

function ModalFrame({
  title,
  onClose,
  maxWidth = 'max-w-md',
  children,
}: {
  title: string;
  onClose: () => void;
  maxWidth?: string;
  children: React.ReactNode;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-[var(--rf-scrim)]"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div className="absolute inset-0" onClick={onClose} aria-hidden="true" />
      <div
        className={`relative z-10 w-full ${maxWidth} rounded-xl bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] border border-[var(--rf-outline)] shadow-2xl flex flex-col max-h-[88vh]`}
      >
        <div className="px-5 py-4 border-b border-[var(--rf-outline)] flex items-center justify-between gap-4 shrink-0">
          <h2 className="text-[16px] font-semibold">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={`Close ${title}`}
            className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <div className="p-5 overflow-y-auto">{children}</div>
      </div>
    </div>
  );
}

export function TextPromptModal({
  open,
  title,
  label,
  initialValue,
  confirmLabel,
  errorText,
  onClose,
  onSubmit,
}: {
  open: boolean;
  title: string;
  label: string;
  initialValue: string;
  confirmLabel: string;
  errorText?: string;
  onClose: () => void;
  onSubmit: (value: string) => void;
}) {
  const [value, setValue] = useState(initialValue);
  useEffect(() => {
    setValue(initialValue);
  }, [initialValue, open]);
  if (!open) return null;

  return (
    <ModalFrame title={title} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit(value);
        }}
        className="space-y-4"
      >
        <div>
          <label htmlFor="rf-prompt-input" className="block text-[13px] font-medium text-[var(--rf-ink-muted)] mb-1.5">
            {label}
          </label>
          <input
            id="rf-prompt-input"
            autoFocus
            value={value}
            onChange={(e) => setValue(e.target.value)}
            className="w-full h-10 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline-strong)] text-[14px] text-[var(--rf-ink)] focus:outline-none focus:border-[var(--rf-accent)]"
          />
          {errorText && (
            <p className="mt-1.5 text-[12px] text-[var(--rf-danger-text)]">{errorText}</p>
          )}
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="h-9 px-4 rounded-lg text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
          >
            {confirmLabel}
          </button>
        </div>
      </form>
    </ModalFrame>
  );
}

export function BulkRenameModal({
  open,
  targets,
  siblingNames,
  onClose,
  onApply,
}: {
  open: boolean;
  targets: FsNode[];
  siblingNames: Set<string>;
  onClose: () => void;
  onApply: (renames: { id: string; newName: string }[]) => void;
}) {
  const [opts, setOpts] = useState<BulkRenameOptions>(DEFAULT_BULK_RENAME);
  useEffect(() => {
    if (open) setOpts(DEFAULT_BULK_RENAME);
  }, [open]);

  const preview = useMemo(
    () => previewBulkRename(targets, opts, siblingNames),
    [targets, opts, siblingNames]
  );

  if (!open) return null;

  return (
    <ModalFrame title={`Bulk rename (${targets.length} items)`} onClose={onClose} maxWidth="max-w-2xl">
      <div className="space-y-5">
        <div className="grid sm:grid-cols-2 gap-3">
          <div>
            <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Find</label>
            <input
              value={opts.find}
              onChange={(e) => setOpts({ ...opts, find: e.target.value })}
              placeholder="Text or pattern"
              className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[13px]"
            />
          </div>
          <div>
            <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Replace with</label>
            <input
              value={opts.replace}
              onChange={(e) => setOpts({ ...opts, replace: e.target.value })}
              placeholder="Replacement"
              className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[13px]"
            />
          </div>
          <div>
            <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Prefix</label>
            <input
              value={opts.prefix}
              onChange={(e) => setOpts({ ...opts, prefix: e.target.value })}
              className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[13px]"
            />
          </div>
          <div>
            <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Suffix</label>
            <input
              value={opts.suffix}
              onChange={(e) => setOpts({ ...opts, suffix: e.target.value })}
              className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[13px]"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-4 text-[13px]">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={opts.useRegex}
              onChange={(e) => setOpts({ ...opts, useRegex: e.target.checked })}
            />
            <span>Regex</span>
          </label>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={opts.preserveExtension}
              onChange={(e) => setOpts({ ...opts, preserveExtension: e.target.checked })}
            />
            <span>Keep extensions</span>
          </label>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={opts.enableNumbering}
              onChange={(e) => setOpts({ ...opts, enableNumbering: e.target.checked })}
            />
            <span>Add numbering</span>
          </label>
          <select
            aria-label="Case transform"
            value={opts.caseTransform}
            onChange={(e) => setOpts({ ...opts, caseTransform: e.target.value as CaseTransform })}
            className="h-8 px-2.5 rounded-md bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[13px]"
          >
            <option value="none">Original case</option>
            <option value="lower">lowercase</option>
            <option value="upper">UPPERCASE</option>
            <option value="title">Title Case</option>
            <option value="kebab">kebab-case</option>
            <option value="snake">snake_case</option>
          </select>
        </div>

        {opts.enableNumbering && (
          <div className="flex flex-wrap items-center gap-3 text-[13px] p-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)]">
            <label className="flex items-center gap-1.5">
              <span className="text-[var(--rf-ink-muted)]">Start</span>
              <input
                type="number"
                min={0}
                value={opts.numberStart}
                onChange={(e) => setOpts({ ...opts, numberStart: Number(e.target.value) || 0 })}
                className="w-16 h-8 px-2 rounded bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] tabular-nums"
              />
            </label>
            <label className="flex items-center gap-1.5">
              <span className="text-[var(--rf-ink-muted)]">Digits</span>
              <input
                type="number"
                min={1}
                max={6}
                value={opts.numberPad}
                onChange={(e) => setOpts({ ...opts, numberPad: Number(e.target.value) || 1 })}
                className="w-14 h-8 px-2 rounded bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] tabular-nums"
              />
            </label>
            <select
              value={opts.numberPosition}
              onChange={(e) =>
                setOpts({ ...opts, numberPosition: e.target.value as 'prefix' | 'suffix' })
              }
              className="h-8 px-2 rounded bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)]"
            >
              <option value="suffix">At end</option>
              <option value="prefix">At start</option>
            </select>
          </div>
        )}

        {preview.regexError && (
          <p className="text-[12px] text-[var(--rf-danger-text)]">{preview.regexError}</p>
        )}

        <div className="border border-[var(--rf-outline)] rounded-lg overflow-hidden">
          <div className="px-3 py-2 bg-[var(--rf-surface)] border-b border-[var(--rf-outline)] text-[12px] font-medium text-[var(--rf-ink-muted)] flex justify-between">
            <span>Preview</span>
            <span className="tabular-nums">{preview.changeCount} changing</span>
          </div>
          <div className="max-h-[220px] overflow-y-auto divide-y divide-[var(--rf-outline)]/60">
            {preview.rows.map((row) => (
              <div key={row.id} className="px-3 py-2 text-[13px] flex flex-wrap items-center gap-2">
                <span className="font-mono text-[var(--rf-ink-muted)] truncate max-w-[44%]">
                  {row.oldName}
                </span>
                <ChevronRight className="w-3.5 h-3.5 text-[var(--rf-ink-subtle)] shrink-0" />
                <span
                  className={`font-mono truncate ${
                    row.error
                      ? 'text-[var(--rf-danger-text)]'
                      : row.changed
                      ? 'text-[var(--rf-accent-text)] font-medium'
                      : 'text-[var(--rf-ink-subtle)]'
                  }`}
                >
                  {row.newName}
                </span>
                {row.error && (
                  <span className="ml-auto text-[12px] text-[var(--rf-danger-text)]">{row.error}</span>
                )}
              </div>
            ))}
          </div>
        </div>

        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-9 px-4 rounded-lg text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={preview.hasErrors || preview.changeCount === 0}
            onClick={() =>
              onApply(preview.rows.filter((r) => r.changed).map((r) => ({ id: r.id, newName: r.newName })))
            }
            className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] disabled:opacity-40 cursor-pointer"
          >
            Rename {preview.changeCount} item{preview.changeCount === 1 ? '' : 's'}
          </button>
        </div>
      </div>
    </ModalFrame>
  );
}

export function ConflictModal({
  conflict,
  onResolve,
  onCancel,
}: {
  conflict: PendingConflict | null;
  onResolve: (policy: ConflictPolicy, applyToAll: boolean) => void;
  onCancel: () => void;
}) {
  const [policy, setPolicy] = useState<ConflictPolicy>('keep_both');
  const [applyAll, setApplyAll] = useState(false);

  useEffect(() => {
    setPolicy('keep_both');
    setApplyAll(false);
  }, [conflict?.sourceNodeId]);

  if (!conflict) return null;

  return (
    <ModalFrame title="File already exists" onClose={onCancel}>
      <div className="space-y-4">
        <div className="p-3.5 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline)] flex gap-3">
          <AlertTriangle className="w-5 h-5 text-[var(--rf-warning)] shrink-0 mt-0.5" />
          <div className="text-[13px] space-y-1 min-w-0">
            <p className="font-semibold text-[var(--rf-ink)] truncate">{conflict.sourceName}</p>
            <p className="text-[var(--rf-ink-muted)] tabular-nums">
              Existing · {formatBytes(conflict.existingSize)} · {formatDateTime(conflict.existingModifiedAt)}
            </p>
            <p className="text-[var(--rf-ink-muted)] tabular-nums">
              Incoming · {formatBytes(conflict.sourceSize)} · {formatDateTime(conflict.sourceModifiedAt)}
            </p>
          </div>
        </div>

        <div className="space-y-1">
          {(
            [
              { id: 'replace', label: 'Replace existing file' },
              { id: 'keep_both', label: 'Keep both (rename incoming with suffix)' },
              { id: 'skip', label: 'Skip this file' },
            ] as { id: ConflictPolicy; label: string }[]
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => setPolicy(opt.id)}
              className={`w-full min-h-[44px] px-3 rounded-lg flex items-center gap-3 text-[14px] text-left cursor-pointer ${
                policy === opt.id ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-medium' : 'hover:bg-[var(--rf-hover)]'
              }`}
            >
              <span
                className={`w-4 h-4 rounded-full border-2 flex items-center justify-center shrink-0 ${
                  policy === opt.id ? 'border-[var(--rf-accent)]' : 'border-[var(--rf-outline-strong)]'
                }`}
              >
                {policy === opt.id && <span className="w-2 h-2 rounded-full bg-[var(--rf-accent)]" />}
              </span>
              <span>{opt.label}</span>
            </button>
          ))}
        </div>

        {conflict.remainingCount > 0 && (
          <label className="flex items-center gap-2.5 text-[13px] cursor-pointer px-1">
            <input
              type="checkbox"
              checked={applyAll}
              onChange={(e) => setApplyAll(e.target.checked)}
            />
            <span>Apply to all {conflict.remainingCount} remaining conflicts</span>
          </label>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onCancel}
            className="h-9 px-4 rounded-lg text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => onResolve(policy, applyAll)}
            className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
          >
            Apply
          </button>
        </div>
      </div>
    </ModalFrame>
  );
}

export function FolderPickerModal({
  open,
  title,
  nodes,
  excludedIds,
  onClose,
  onPick,
}: {
  open: boolean;
  title: string;
  nodes: FsNode[];
  excludedIds: string[];
  onClose: () => void;
  onPick: (folderId: string) => void;
}) {
  const [selectedId, setSelectedId] = useState(ROOT_INTERNAL_ID);
  const forbidden = useMemo(() => collectDescendantIds(nodes, excludedIds), [nodes, excludedIds]);
  const folders = useMemo(
    () =>
      nodes
        .filter((n) => n.kind === 'dir' && n.backend === 'local' && !n.hidden && !forbidden.has(n.id))
        .sort((a, b) => getDisplayPath(nodes, a.id).localeCompare(getDisplayPath(nodes, b.id))),
    [nodes, forbidden]
  );

  useEffect(() => {
    if (open) setSelectedId(ROOT_INTERNAL_ID);
  }, [open]);

  if (!open) return null;

  return (
    <ModalFrame title={title} onClose={onClose}>
      <div className="space-y-4">
        <div className="border border-[var(--rf-outline)] rounded-lg divide-y divide-[var(--rf-outline)]/60 max-h-[280px] overflow-y-auto">
          {folders.map((folder) => {
            const active = selectedId === folder.id;
            return (
              <button
                key={folder.id}
                type="button"
                onClick={() => setSelectedId(folder.id)}
                className={`w-full px-3 py-2.5 flex items-center gap-2.5 text-left text-[13px] cursor-pointer ${
                  active ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-medium' : 'hover:bg-[var(--rf-hover)]'
                }`}
              >
                <Folder className="w-4 h-4 text-[var(--rf-accent-text)] shrink-0" />
                <span className="truncate flex-1">{getDisplayPath(nodes, folder.id)}</span>
                {active && <Check className="w-4 h-4 shrink-0" />}
              </button>
            );
          })}
        </div>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-9 px-4 rounded-lg text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => onPick(selectedId)}
            className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
          >
            Confirm destination
          </button>
        </div>
      </div>
    </ModalFrame>
  );
}

export function CompressModal({
  open,
  count,
  onClose,
  onCreate,
}: {
  open: boolean;
  count: number;
  onClose: () => void;
  onCreate: (name: string, format: ArchiveFormat) => void;
}) {
  const [name, setName] = useState('archive_bundle');
  const [format, setFormat] = useState<ArchiveFormat>('zip');

  useEffect(() => {
    if (open) {
      setName('archive_bundle');
      setFormat('zip');
    }
  }, [open]);

  if (!open) return null;

  return (
    <ModalFrame title={`Create archive (${count} item${count === 1 ? '' : 's'})`} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) onCreate(name.trim(), format);
        }}
        className="space-y-4"
      >
        <div>
          <label className="block text-[13px] font-medium text-[var(--rf-ink-muted)] mb-1.5">
            Archive name
          </label>
          <input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="w-full h-10 px-3 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline-strong)] text-[14px]"
          />
        </div>
        <div>
          <span className="block text-[13px] font-medium text-[var(--rf-ink-muted)] mb-1.5">
            Format
          </span>
          <div className="grid grid-cols-3 gap-2">
            {(['zip', 'tar.gz', '7z'] as ArchiveFormat[]).map((fmt) => (
              <button
                key={fmt}
                type="button"
                onClick={() => setFormat(fmt)}
                className={`h-9 rounded-lg border text-[13px] font-medium uppercase cursor-pointer ${
                  format === fmt
                    ? 'border-[var(--rf-accent)] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)]'
                    : 'border-[var(--rf-outline)] hover:bg-[var(--rf-hover)]'
                }`}
              >
                {fmt}
              </button>
            ))}
          </div>
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="h-9 px-4 rounded-lg text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
          >
            Create
          </button>
        </div>
      </form>
    </ModalFrame>
  );
}

export function PropertiesModal({
  node,
  path,
  onClose,
}: {
  node: FsNode | null;
  path: string;
  onClose: () => void;
}) {
  if (!node) return null;
  const digest = computePreviewDigest(`${node.id}:${node.name}:${node.size}`);
  return (
    <ModalFrame title="Properties" onClose={onClose}>
      <dl className="space-y-3.5 text-[14px]">
        <div>
          <dt className="text-[12px] text-[var(--rf-ink-subtle)]">Name</dt>
          <dd className="font-medium break-words mt-0.5">{node.name}</dd>
        </div>
        <div>
          <dt className="text-[12px] text-[var(--rf-ink-subtle)]">Location</dt>
          <dd className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5 break-words">{path}</dd>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <dt className="text-[12px] text-[var(--rf-ink-subtle)]">Size</dt>
            <dd className="font-mono text-[13px] tabular-nums mt-0.5">{formatBytes(node.size)}</dd>
          </div>
          <div>
            <dt className="text-[12px] text-[var(--rf-ink-subtle)]">Modified</dt>
            <dd className="text-[13px] tabular-nums mt-0.5">{formatDateTime(node.modifiedAt)}</dd>
          </div>
        </div>
        <div>
          <dt className="text-[12px] text-[var(--rf-ink-subtle)]">Preview digest</dt>
          <dd className="font-mono text-[12px] text-[var(--rf-ink-muted)] break-all mt-0.5">
            {digest}
          </dd>
        </div>
      </dl>
      <div className="flex justify-end mt-5">
        <button
          type="button"
          onClick={onClose}
          className="h-9 px-4 rounded-lg bg-[var(--rf-surface-sunken)] text-[13px] font-medium hover:bg-[var(--rf-pressed)] cursor-pointer"
        >
          Done
        </button>
      </div>
    </ModalFrame>
  );
}
