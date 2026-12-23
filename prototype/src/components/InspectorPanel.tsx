import { useEffect, useState } from 'react';
import { Folder } from 'lucide-react';
import {
  computeSha256Hex,
  formatFullDate,
  getFileChipMeta,
  getSlashPath,
} from '../lib/fileChips';
import { countDirectChildren } from '../lib/fsOps';
import type { FsNode } from '../lib/fsTypes';
import { formatBytes } from '../lib/preview';
import { FileTypeChip } from './FileIcon';

interface InspectorPanelProps {
  node: FsNode | null;
  allNodes: FsNode[];
  showHidden: boolean;
  onOpen: (node: FsNode) => void;
  onSend: (node: FsNode) => void;
}

export function InspectorPanel({
  node,
  allNodes,
  showHidden,
  onOpen,
  onSend,
}: InspectorPanelProps) {
  const [checksum, setChecksum] = useState<string | null>(null);
  const [computing, setComputing] = useState(false);

  useEffect(() => {
    setChecksum(null);
    setComputing(false);
  }, [node?.id]);

  if (!node) {
    return (
      <aside
        aria-label="File inspector"
        className="hidden lg:flex flex-col w-[260px] shrink-0 h-full bg-[var(--rf-surface)] border-l border-[var(--rf-outline)] p-5 items-center justify-center text-center"
      >
        <p className="text-[13px] font-medium text-[var(--rf-ink)]">No item selected</p>
        <p className="text-[12px] text-[var(--rf-ink-muted)] mt-1">
          Select a file or folder to inspect details and compute checksums.
        </p>
      </aside>
    );
  }

  const isDir = node.kind === 'dir';
  const meta = getFileChipMeta(node.name, node.kind);
  const locationPath = getSlashPath(allNodes, node.parentId);
  const childCount = isDir ? countDirectChildren(allNodes, node.id, showHidden) : 0;

  const handleChecksum = async () => {
    setComputing(true);
    try {
      const payload = `${node.name}:${node.size}:${node.modifiedAt}:${node.content ?? ''}`;
      const hex = await computeSha256Hex(payload);
      setChecksum(hex);
    } finally {
      setComputing(false);
    }
  };

  return (
    <aside
      aria-label="File inspector"
      className="hidden lg:flex flex-col w-[260px] shrink-0 h-full bg-[var(--rf-surface)] border-l border-[var(--rf-outline)] overflow-y-auto"
    >
      <div className="p-4 space-y-4">
        {/* Preview tile */}
        <div className="w-full aspect-[4/3] rounded-[12px] bg-[var(--rf-bg)] border border-[var(--rf-outline)] flex items-center justify-center overflow-hidden">
          {node.imageUrl ? (
            <img
              src={node.imageUrl}
              alt={node.name}
              referrerPolicy="no-referrer"
              className="w-full h-full object-cover"
            />
          ) : isDir ? (
            <Folder className="w-12 h-12 text-[var(--m3-secondary)]" strokeWidth={1.6} />
          ) : (
            <FileTypeChip node={node} size="lg" />
          )}
        </div>

        {/* Name & summary */}
        <div className="space-y-0.5 min-w-0">
          <h2 className="text-[15px] font-semibold text-[var(--rf-ink)] break-words leading-snug">
            {node.name}
          </h2>
          <p className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
            {isDir
              ? `Folder · ${childCount} item${childCount === 1 ? '' : 's'}`
              : `${meta.typeLabel} · ${formatBytes(node.size)}`}
          </p>
        </div>

        {/* Primary Open + Secondary Send */}
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={() => onOpen(node)}
            className="h-9 px-3 rounded-[8px] bg-[var(--rf-accent)] hover:bg-[var(--rf-accent-pressed)] text-[var(--rf-on-accent)] text-[13px] font-medium cursor-pointer transition-colors"
          >
            Open
          </button>
          <button
            type="button"
            onClick={() => onSend(node)}
            className="h-9 px-3 rounded-[8px] bg-[var(--rf-surface)] border border-[var(--rf-outline-strong)] hover:bg-[var(--rf-hover)] text-[var(--rf-ink)] text-[13px] font-medium cursor-pointer transition-colors"
          >
            Send
          </button>
        </div>

        {/* Properties */}
        <div className="pt-2 border-t border-[var(--rf-divider)] space-y-2.5">
          <h3 className="text-[11px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)]">
            Properties
          </h3>
          <dl className="space-y-2 text-[12px]">
            <div className="grid grid-cols-[72px_1fr] gap-2 items-start">
              <dt className="text-[var(--rf-ink-muted)]">Location</dt>
              <dd className="text-[var(--rf-ink)] break-all">{locationPath}</dd>
            </div>
            <div className="grid grid-cols-[72px_1fr] gap-2 items-start">
              <dt className="text-[var(--rf-ink-muted)]">Modified</dt>
              <dd className="text-[var(--rf-ink)] tabular-nums">{formatFullDate(node.modifiedAt)}</dd>
            </div>
            <div className="grid grid-cols-[72px_1fr] gap-2 items-start">
              <dt className="text-[var(--rf-ink-muted)]">Size</dt>
              <dd className="text-[var(--rf-ink)] tabular-nums">
                {isDir ? `${childCount} item${childCount === 1 ? '' : 's'}` : formatBytes(node.size)}
              </dd>
            </div>
            {!isDir && (
              <div className="grid grid-cols-[72px_1fr] gap-2 items-start">
                <dt className="text-[var(--rf-ink-muted)]">SHA-256</dt>
                <dd className="min-w-0">
                  {checksum ? (
                    <span className="font-mono text-[11px] text-[var(--rf-ink)] break-all select-all">
                      {checksum.slice(0, 24)}…
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={handleChecksum}
                      disabled={computing}
                      className="text-[12px] font-medium text-[var(--rf-ink)] hover:text-[var(--rf-accent-text)] underline-offset-2 hover:underline cursor-pointer disabled:opacity-50"
                    >
                      {computing ? 'Computing…' : 'Compute checksum'}
                    </button>
                  )}
                </dd>
              </div>
            )}
          </dl>
        </div>
      </div>
    </aside>
  );
}
