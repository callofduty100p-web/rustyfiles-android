/**
 * Core types mirroring rustyfiles-android/crates/rfa-api contracts.
 */

export type BackendKind = 'local' | 'archive' | 'trash' | 'remote';

export type NodeKind = 'dir' | 'file' | 'archive';

export type ArchiveFormat = 'zip' | 'tar.gz' | '7z';

export type FileCategory =
  | 'folder'
  | 'image'
  | 'document'
  | 'code'
  | 'archive'
  | 'audio'
  | 'video'
  | 'other';

export interface ArchiveEntry {
  /** Normalized slash-separated path inside the archive (never starts with / or ..) */
  path: string;
  isDir: boolean;
  size: number;
  compressedSize: number;
  modifiedAt: number;
  content?: string;
  imageUrl?: string;
}

export interface FsNode {
  id: string;
  name: string;
  parentId: string | null;
  kind: NodeKind;
  backend: BackendKind;
  size: number;
  modifiedAt: number;
  hidden?: boolean;
  mime?: string;
  /** Optional text payload for quick preview (WP-11) */
  content?: string;
  /** Optional generated image URL for thumbnails & zoom/pan preview */
  imageUrl?: string;
  /** Optional media dimensions / duration metadata */
  dimensions?: { width: number; height: number };
  durationSec?: number;
  /** Optional archive metadata & entries (WP-5) */
  archiveFormat?: ArchiveFormat;
  archiveEntries?: ArchiveEntry[];
  /** Optional metadata when sitting in Trash (WP-4) */
  trashedFromParentId?: string | null;
  trashedFromPath?: string;
  trashedAt?: number;
  /** Remote connection id when backend === 'remote' (WP-13) */
  remoteId?: string;
}

export type SortField = 'name' | 'size' | 'modifiedAt' | 'type';
export type SortDir = 'asc' | 'desc';
export type ViewMode = 'list' | 'grid';
export type Density = 'standard' | 'compact';
export type ThemeMode = 'system' | 'light' | 'dark';

export type ConflictPolicy = 'replace' | 'keep_both' | 'skip';

export interface PendingConflict {
  sourceNodeId: string;
  sourceName: string;
  sourceSize: number;
  sourceModifiedAt: number;
  existingNodeId: string;
  existingName: string;
  existingSize: number;
  existingModifiedAt: number;
  targetParentId: string;
  mode: 'copy' | 'move';
  remainingCount: number;
}

export type JobKind = 'copy' | 'move' | 'trash' | 'restore' | 'delete' | 'rename' | 'extract' | 'compress' | 'ferry';
export type JobStatus = 'queued' | 'running' | 'paused' | 'done' | 'cancelled' | 'error';

export interface JobEntry {
  id: string;
  kind: JobKind;
  label: string;
  detail: string;
  status: JobStatus;
  progress: number; // 0..100
  bytesDone: number;
  bytesTotal: number;
  itemCount: number;
  createdAt: number;
  errorMessage?: string;
}

export interface JournalEntry {
  id: string;
  label: string;
  timestamp: number;
  kind: 'rename' | 'bulk_rename' | 'trash' | 'restore' | 'mkdir' | 'move' | 'copy';
  /** Snapshot of affected node records before and after for exact Undo/Redo */
  undoPatch: {
    addedIds: string[];
    removedNodes: FsNode[];
    updatedBefore: FsNode[];
  };
  redoPatch: {
    addedNodes: FsNode[];
    removedIds: string[];
    updatedAfter: FsNode[];
  };
}

export interface PaneState {
  /** Current directory node id, or special virtual id like 'virtual:bench-100k' */
  locationId: string;
  /** Non-empty when browsing inside an archive (WP-5) */
  archiveSubPath: string;
  history: { locationId: string; archiveSubPath: string }[];
  historyIndex: number;
  selectedIds: string[];
}

export interface TabState {
  id: string;
  label: string;
  locationId: string;
  archiveSubPath: string;
}

export type FerryVisibility = 'off' | 'trusted' | 'everyone';

export interface FerryPeer {
  id: string;
  name: string;
  device: string;
  trusted: boolean;
  pairingPin: string;
  distanceLabel: string;
}

export interface RemoteConnection {
  id: string;
  label: string;
  protocol: 'sftp' | 'ftp';
  host: string;
  port: number;
  username: string;
  /** Never stores plaintext passwords — only records that Keystore holds a token */
  authMethod: 'key' | 'password';
  credentialStoredInKeystore: boolean;
  connected: boolean;
  rootNodeId: string;
  lastConnectedAt?: number;
}

export interface AppSettings {
  theme: ThemeMode;
  defaultSort: SortField;
  defaultSortDir: SortDir;
  showHidden: boolean;
  thumbnailsEnabled: boolean;
  density: Density;
  nameIndexEnabled: boolean;
  cacheBudgetMb: number;
  cacheUsedMb: number;
  ferryVisibility: FerryVisibility;
  trashRetentionDays: number;
  remoteEnabled: boolean;
  dynamicColor?: boolean;
}

export type AppRoute =
  | 'home'
  | 'favorites'
  | 'browser'
  | 'trash'
  | 'recent'
  | 'archives'
  | 'large'
  | 'search'
  | 'operations'
  | 'ferry'
  | 'remote'
  | 'settings';
