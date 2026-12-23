import { Folder } from 'lucide-react';
import { getFileChipMeta } from '../lib/fileChips';
import type { FsNode } from '../lib/fsTypes';

interface FileIconProps {
  node: Pick<FsNode, 'kind' | 'name'>;
  className?: string;
  /** Compact chip size for tight 40px tablet table rows */
  size?: 'sm' | 'md' | 'lg';
}

export function FileTypeChip({
  node,
  size = 'md',
}: {
  node: Pick<FsNode, 'kind' | 'name'>;
  size?: 'sm' | 'md' | 'lg';
}) {
  const meta = getFileChipMeta(node.name, node.kind);
  const boxCls =
    size === 'sm'
      ? 'w-7 h-7 rounded-[6px] text-[9px] tracking-[0.02em]'
      : size === 'lg'
      ? 'w-12 h-12 rounded-[10px] text-[13px] tracking-[0.02em]'
      : 'w-9 h-9 rounded-[8px] text-[10px] tracking-[0.02em]';

  return (
    <span
      aria-hidden="true"
      className={`${boxCls} inline-flex items-center justify-center font-semibold select-none shrink-0`}
      style={{ backgroundColor: meta.bgVar, color: meta.fgVar }}
    >
      {meta.label}
    </span>
  );
}

export function FileIcon({ node, className, size = 'md' }: FileIconProps) {
  if (node.kind === 'dir') {
    const iconCls = className ?? (size === 'sm' ? 'w-5 h-5' : size === 'lg' ? 'w-10 h-10' : 'w-6 h-6');
    return <Folder className={`${iconCls} text-[var(--m3-secondary)] shrink-0`} strokeWidth={1.8} />;
  }
  return <FileTypeChip node={node} size={size} />;
}

export function LogoMark({ className = 'w-6 h-6' }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" className={className} fill="none" aria-hidden="true">
      <path
        d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"
        fill="var(--rf-accent-subtle)"
        stroke="var(--rf-accent)"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
