export type FileCategory =
  | 'folder'
  | 'image'
  | 'video'
  | 'audio'
  | 'document'
  | 'archive'
  | 'apk'
  | 'code'
  | 'other';

export interface ArchiveEntry {
  name: string;
  size: number;
  compressedSize: number;
  isDir: boolean;
}

export interface FsNode {
  id: string;
  name: string;
  parentId: string | null;
  type: 'folder' | 'file';
  size: number; // Bytes for files; computed dynamically for folders
  mimeType?: string;
  extension?: string;
  category: FileCategory;
  createdAt: number;
  modifiedAt: number;
  starred?: boolean;
  hidden?: boolean;
  protected?: boolean;
  thumbnailUrl?: string;
  content?: string;
  archiveEntries?: ArchiveEntry[];
  trashedAt?: number;
  originalParentId?: string | null;
  checksum?: string;
  durationSec?: number;
  dimensions?: string;
}

export type SortField = 'name' | 'size' | 'modifiedAt' | 'category';
export type SortDirection = 'asc' | 'desc';
export type ViewMode = 'list' | 'grid';
export type AppTab = 'files' | 'recents' | 'storage' | 'trash';

export interface ClipboardState {
  mode: 'copy' | 'move';
  ids: string[];
}

export interface CategoryStat {
  category: Exclude<FileCategory, 'folder'>;
  label: string;
  bytes: number;
  count: number;
  color: string;
}

export interface StorageBreakdown {
  totalCapacityBytes: number;
  usedBytes: number;
  trashBytes: number;
  freeBytes: number;
  categories: CategoryStat[];
  largestFiles: FsNode[];
}

export interface AppSettings {
  theme: 'light' | 'dark';
  showHidden: boolean;
  defaultView: ViewMode;
  dualPane: boolean;
  naturalSort: boolean;
}

export interface ToastMessage {
  id: string;
  text: string;
  undoLabel?: string;
  onUndo?: () => void;
  tone?: 'neutral' | 'error';
}
