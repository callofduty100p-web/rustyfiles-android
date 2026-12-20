import {
  Archive,
  FileCode2,
  FileText,
  Film,
  Folder,
  Image as ImageIcon,
  Music,
  File as GenericFile,
} from 'lucide-react';
import { getFileCategory } from '../lib/fsOps';
import type { FsNode } from '../lib/fsTypes';

interface FileIconProps {
  node: Pick<FsNode, 'kind' | 'name'>;
  className?: string;
}

export function FileIcon({ node, className = 'w-5 h-5' }: FileIconProps) {
  const category = getFileCategory(node);
  switch (category) {
    case 'folder':
      return <Folder className={`${className} text-[var(--rf-accent-text)]`} strokeWidth={1.75} />;
    case 'archive':
      return <Archive className={`${className} text-[var(--rf-accent-text)]`} strokeWidth={1.75} />;
    case 'image':
      return <ImageIcon className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
    case 'code':
      return <FileCode2 className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
    case 'document':
      return <FileText className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
    case 'audio':
      return <Music className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
    case 'video':
      return <Film className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
    default:
      return <GenericFile className={`${className} text-[var(--rf-ink-muted)]`} strokeWidth={1.75} />;
  }
}

export function LogoMark({ className = 'w-6 h-6' }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" className={className} fill="none" aria-hidden="true">
      <path
        d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"
        stroke="var(--rf-accent)"
        strokeWidth="1.9"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path d="M3 9.5h18" stroke="var(--rf-accent)" strokeWidth="1.6" />
    </svg>
  );
}
