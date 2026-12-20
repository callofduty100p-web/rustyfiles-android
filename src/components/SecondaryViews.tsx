import { useMemo, useState } from 'react';
import {
  Archive,
  ChevronRight,
  Clock,
  HardDrive,
  Pause,
  Play,
  Plus,
  Radio,
  Redo2,
  RotateCcw,
  Search,
  Send,
  Server,
  ShieldCheck,
  Trash2,
  Undo2,
  X,
} from 'lucide-react';
import { BENCH_100K_ID, ROOT_INTERNAL_ID, getDisplayPath } from '../lib/fsOps';
import type {
  AppRoute,
  AppSettings,
  FerryPeer,
  FerryVisibility,
  FsNode,
  JobEntry,
  JournalEntry,
  RemoteConnection,
  SortField,
  ThemeMode,
} from '../lib/fsTypes';
import { formatBytes, formatDateTime, formatShortDate } from '../lib/preview';
import { buildNameIndex, queryNameIndex, type SearchFilter } from '../lib/search';
import { FileIcon } from './FileIcon';

export function HomeView({
  nodes,
  trashCount,
  settings,
  onNavigate,
  onOpenPreview,
}: {
  nodes: FsNode[];
  trashCount: number;
  settings: AppSettings;
  onNavigate: (route: AppRoute, locationId?: string) => void;
  onOpenPreview: (node: FsNode) => void;
}) {
  const recentFiles = useMemo(
    () =>
      nodes
        .filter((n) => n.backend === 'local' && n.kind === 'file' && !n.hidden)
        .sort((a, b) => b.modifiedAt - a.modifiedAt)
        .slice(0, 6),
    [nodes]
  );

  const archiveCount = useMemo(
    () => nodes.filter((n) => n.kind === 'archive' && n.backend !== 'trash').length,
    [nodes]
  );

  const rowCls =
    'w-full px-4 min-h-[60px] flex items-center gap-4 hover:bg-[var(--rf-hover)] transition-colors text-left cursor-pointer';

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-8 space-y-8">
        <div>
          <h1 className="text-[24px] font-semibold tracking-tight text-[var(--rf-ink)]">
            RustyFiles
          </h1>
          <p className="text-[14px] text-[var(--rf-ink-muted)] mt-1">
            Storage, places, archives, and transfers designed to stay responsive.
          </p>
        </div>

        {/* Storage */}
        <section aria-labelledby="home-storage">
          <h2 id="home-storage" className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1 pb-2">
            Storage
          </h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)] overflow-hidden">
            <button type="button" onClick={() => onNavigate('browser', ROOT_INTERNAL_ID)} className={rowCls}>
              <HardDrive className="w-5 h-5 text-[var(--rf-accent-text)] shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">Internal storage</div>
                <div className="text-[13px] text-[var(--rf-ink-muted)]">Phone storage · 41.2 GB free of 128 GB</div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
            <button type="button" onClick={() => onNavigate('browser', BENCH_100K_ID)} className={rowCls}>
              <Clock className="w-5 h-5 text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">100k synthetic benchmark</div>
                <div className="text-[13px] text-[var(--rf-ink-muted)]">Virtualized listing with zero heap object per row</div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
            <div className="w-full px-4 min-h-[56px] flex items-center gap-4 text-[var(--rf-disabled-content)]">
              <HardDrive className="w-5 h-5 shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">SD card</div>
                <div className="text-[13px]">Not inserted</div>
              </div>
            </div>
          </div>
        </section>

        {/* Places */}
        <section aria-labelledby="home-places">
          <h2 id="home-places" className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1 pb-2">
            Places
          </h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)] overflow-hidden">
            <button type="button" onClick={() => onNavigate('archives')} className={rowCls}>
              <Archive className="w-5 h-5 text-[var(--rf-accent-text)] shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">Archives</div>
                <div className="text-[13px] text-[var(--rf-ink-muted)]">
                  {archiveCount} archives · Open ZIP, TAR.GZ and 7z as folders
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
            <button type="button" onClick={() => onNavigate('trash')} className={rowCls}>
              <Trash2 className="w-5 h-5 text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">Trash</div>
                <div className="text-[13px] text-[var(--rf-ink-muted)] tabular-nums">
                  {trashCount} item{trashCount === 1 ? '' : 's'} · Kept for {settings.trashRetentionDays} days
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
            <button type="button" onClick={() => onNavigate('ferry')} className={rowCls}>
              <Radio className="w-5 h-5 text-[var(--rf-accent-text)] shrink-0" strokeWidth={1.75} />
              <div className="flex-1 min-w-0">
                <div className="text-[15px] font-medium">Ferry</div>
                <div className="text-[13px] text-[var(--rf-ink-muted)]">
                  {settings.ferryVisibility === 'off' ? 'Off' : 'Ready'} · Send files nearby
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
            {settings.remoteEnabled && (
              <button type="button" onClick={() => onNavigate('remote')} className={rowCls}>
                <Server className="w-5 h-5 text-[var(--rf-accent-text)] shrink-0" strokeWidth={1.75} />
                <div className="flex-1 min-w-0">
                  <div className="text-[15px] font-medium">Remote locations</div>
                  <div className="text-[13px] text-[var(--rf-ink-muted)]">SFTP and FTP hosts (Keystore-backed)</div>
                </div>
                <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
              </button>
            )}
          </div>
        </section>

        {/* Recent thumbnails */}
        <section aria-labelledby="home-recent">
          <div className="flex items-center justify-between px-1 pb-2">
            <h2 id="home-recent" className="text-[13px] font-medium text-[var(--rf-ink-subtle)]">
              Recent files
            </h2>
            <button
              type="button"
              onClick={() => onNavigate('recent')}
              className="text-[13px] font-medium text-[var(--rf-accent-text)] hover:underline cursor-pointer"
            >
              View all
            </button>
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
            {recentFiles.map((file) => (
              <button
                key={file.id}
                type="button"
                onClick={() => onOpenPreview(file)}
                className="rounded-lg overflow-hidden border border-[var(--rf-outline)] bg-[var(--rf-surface)] hover:border-[var(--rf-outline-strong)] text-left cursor-pointer"
              >
                <div className="aspect-[4/3] bg-[var(--rf-surface-sunken)] flex items-center justify-center overflow-hidden">
                  {settings.thumbnailsEnabled && file.imageUrl ? (
                    <img
                      src={file.imageUrl}
                      alt={file.name}
                      referrerPolicy="no-referrer"
                      className="w-full h-full object-cover"
                    />
                  ) : (
                    <FileIcon node={file} className="w-7 h-7" />
                  )}
                </div>
                <div className="p-2.5">
                  <div className="text-[13px] font-medium truncate">{file.name}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
                    {formatBytes(file.size)} · {formatShortDate(file.modifiedAt)}
                  </div>
                </div>
              </button>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}

export function SearchView({
  nodes,
  showHidden,
  onJumpToFolder,
  onOpenPreview,
}: {
  nodes: FsNode[];
  showHidden: boolean;
  onJumpToFolder: (nodeId: string, archiveSubPath?: string) => void;
  onOpenPreview: (node: FsNode) => void;
}) {
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<SearchFilter>('all');
  const index = useMemo(() => buildNameIndex(nodes, showHidden), [nodes, showHidden]);
  const results = useMemo(() => queryNameIndex(index, query, filter), [index, query, filter]);

  const filters: { id: SearchFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'folder', label: 'Folders' },
    { id: 'image', label: 'Images' },
    { id: 'document', label: 'Documents' },
    { id: 'code', label: 'Code' },
    { id: 'archive', label: 'Archives' },
  ];

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-5">
        <div>
          <h1 className="text-[20px] font-semibold">Search name index</h1>
          <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
            Instant lookup across {index.length} indexed items. Supports wildcards like *.pdf or *.rs.
          </p>
        </div>

        <div className="relative">
          <Search className="w-4 h-4 text-[var(--rf-ink-subtle)] absolute left-3.5 top-1/2 -translate-y-1/2" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search files and folders..."
            aria-label="Search files and folders"
            className="w-full h-11 pl-10 pr-10 rounded-lg bg-[var(--rf-surface)] border border-[var(--rf-outline-strong)] text-[14px] focus:outline-none focus:border-[var(--rf-accent)]"
          />
          {query && (
            <button
              type="button"
              aria-label="Clear search"
              onClick={() => setQuery('')}
              className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] absolute right-1.5 top-1/2 -translate-y-1/2 cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>

        <div className="flex items-center gap-1 p-1 bg-[var(--rf-surface-sunken)] rounded-lg overflow-x-auto">
          {filters.map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => setFilter(f.id)}
              className={`px-3 h-8 rounded-md text-[13px] font-medium whitespace-nowrap cursor-pointer transition-colors ${
                filter === f.id
                  ? 'bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] shadow-sm'
                  : 'text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)]'
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>

        <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
          {results.length === 0 ? (
            <div className="p-10 text-center">
              <p className="text-[14px] font-medium">No matching items</p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                Try a shorter query or switch the category filter above.
              </p>
            </div>
          ) : (
            results.map((entry) => (
              <button
                key={entry.node.id}
                type="button"
                onClick={() => {
                  if (entry.node.kind === 'dir' || entry.node.kind === 'archive') {
                    onJumpToFolder(entry.node.id, '');
                  } else {
                    onOpenPreview(entry.node);
                  }
                }}
                className="w-full px-4 py-3 flex items-center gap-3 hover:bg-[var(--rf-hover)] text-left cursor-pointer"
              >
                <FileIcon node={entry.node} className="w-5 h-5 shrink-0" />
                <div className="flex-1 min-w-0">
                  <div className="text-[14px] font-medium truncate">{entry.node.name}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] truncate">{entry.parentPath}</div>
                </div>
                <span className="text-[12px] font-mono tabular-nums text-[var(--rf-ink-subtle)] shrink-0">
                  {entry.node.kind === 'dir' ? 'Folder' : formatBytes(entry.node.size)}
                </span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

export function TrashView({
  nodes,
  retentionDays,
  onRestore,
  onRestoreAll,
  onEmptyTrash,
}: {
  nodes: FsNode[];
  retentionDays: number;
  onRestore: (ids: string[]) => void;
  onRestoreAll: () => void;
  onEmptyTrash: () => void;
}) {
  const [confirmEmpty, setConfirmEmpty] = useState(false);
  const trashed = useMemo(
    () =>
      nodes
        .filter((n) => n.backend === 'trash')
        .sort((a, b) => (b.trashedAt ?? 0) - (a.trashedAt ?? 0)),
    [nodes]
  );

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-[20px] font-semibold">Trash</h1>
            <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
              {trashed.length} item{trashed.length === 1 ? '' : 's'} · Permanently removed after {retentionDays} days
            </p>
          </div>
          {trashed.length > 0 && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onRestoreAll}
                className="h-9 px-3 rounded-lg border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[13px] font-medium cursor-pointer"
              >
                Restore all
              </button>
              <button
                type="button"
                onClick={() => setConfirmEmpty(true)}
                className="h-9 px-3 rounded-lg bg-[var(--rf-danger-subtle)] text-[var(--rf-danger-text)] hover:opacity-90 text-[13px] font-semibold cursor-pointer"
              >
                Empty trash
              </button>
            </div>
          )}
        </div>

        {confirmEmpty && (
          <div className="p-4 rounded-xl bg-[var(--rf-danger-subtle)] text-[var(--rf-on-danger-subtle)] flex flex-wrap items-center justify-between gap-3">
            <span className="text-[13px] font-medium">
              Permanently delete all {trashed.length} items? This cannot be undone.
            </span>
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() => setConfirmEmpty(false)}
                className="h-8 px-3 rounded-md bg-white/60 text-[12px] font-medium cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  onEmptyTrash();
                  setConfirmEmpty(false);
                }}
                className="h-8 px-3 rounded-md bg-[var(--rf-danger)] text-[var(--rf-on-danger)] text-[12px] font-semibold cursor-pointer"
              >
                Delete permanently
              </button>
            </div>
          </div>
        )}

        <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
          {trashed.length === 0 ? (
            <div className="p-10 text-center">
              <Trash2 className="w-7 h-7 text-[var(--rf-ink-subtle)] mx-auto mb-2.5" />
              <p className="text-[14px] font-medium">Trash is empty</p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                Deleted files stay here so you can restore them anytime.
              </p>
            </div>
          ) : (
            trashed.map((item) => (
              <div key={item.id} className="px-4 py-3 flex items-center gap-3">
                <FileIcon node={item} className="w-5 h-5 shrink-0" />
                <div className="flex-1 min-w-0">
                  <div className="text-[14px] font-medium truncate">{item.name}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                    From {item.trashedFromPath ?? 'Internal storage'} · {formatBytes(item.size)}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onRestore([item.id])}
                  className="h-8 px-3 rounded-md border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer shrink-0"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  <span>Restore</span>
                </button>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

export function OperationsView({
  jobs,
  undoStack,
  redoStack,
  onTogglePauseJob,
  onCancelJob,
  onUndo,
  onRedo,
}: {
  jobs: JobEntry[];
  undoStack: JournalEntry[];
  redoStack: JournalEntry[];
  onTogglePauseJob: (id: string) => void;
  onCancelJob: (id: string) => void;
  onUndo: () => void;
  onRedo: () => void;
}) {
  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-[20px] font-semibold">Operations & journal</h1>
            <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5">
              Active file jobs and persisted undo/redo history.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={undoStack.length === 0}
              onClick={onUndo}
              className="h-9 px-3 rounded-lg border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] disabled:opacity-40 text-[13px] font-medium flex items-center gap-1.5 cursor-pointer disabled:cursor-not-allowed"
            >
              <Undo2 className="w-4 h-4" />
              <span>Undo</span>
            </button>
            <button
              type="button"
              disabled={redoStack.length === 0}
              onClick={onRedo}
              className="h-9 px-3 rounded-lg border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] disabled:opacity-40 text-[13px] font-medium flex items-center gap-1.5 cursor-pointer disabled:cursor-not-allowed"
            >
              <Redo2 className="w-4 h-4" />
              <span>Redo</span>
            </button>
          </div>
        </div>

        <section className="space-y-2">
          <h2 className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1">Queue</h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
            {jobs.length === 0 ? (
              <div className="p-8 text-center text-[13px] text-[var(--rf-ink-muted)]">
                No recent file operations yet. Copy, move, extract, or send files to track progress here.
              </div>
            ) : (
              jobs.map((job) => (
                <div key={job.id} className="p-4 space-y-2.5">
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-[14px] font-medium truncate">{job.label}</div>
                      <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums mt-0.5">
                        {job.detail} · <span className="capitalize">{job.status}</span>
                      </div>
                    </div>
                    {(job.status === 'running' || job.status === 'paused') && (
                      <div className="flex items-center gap-1 shrink-0">
                        <button
                          type="button"
                          onClick={() => onTogglePauseJob(job.id)}
                          aria-label={job.status === 'paused' ? 'Resume job' : 'Pause job'}
                          className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] cursor-pointer"
                        >
                          {job.status === 'paused' ? <Play className="w-4 h-4" /> : <Pause className="w-4 h-4" />}
                        </button>
                        <button
                          type="button"
                          onClick={() => onCancelJob(job.id)}
                          aria-label="Cancel job"
                          className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-danger-subtle)] text-[var(--rf-danger-text)] cursor-pointer"
                        >
                          <X className="w-4 h-4" />
                        </button>
                      </div>
                    )}
                  </div>
                  <div className="h-1.5 rounded-full bg-[var(--rf-surface-sunken)] overflow-hidden">
                    <div
                      className={`h-full transition-all duration-200 ${
                        job.status === 'cancelled'
                          ? 'bg-[var(--rf-danger)]'
                          : job.status === 'done'
                          ? 'bg-[var(--rf-success)]'
                          : 'bg-[var(--rf-accent)]'
                      }`}
                      style={{ width: `${job.progress}%` }}
                    />
                  </div>
                </div>
              ))
            )}
          </div>
        </section>

        <section className="space-y-2">
          <h2 className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1">
            Undo journal ({undoStack.length})
          </h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
            {undoStack.length === 0 ? (
              <div className="p-8 text-center text-[13px] text-[var(--rf-ink-muted)]">
                Journal is empty. Rename, create, move, or trash items to build undo history.
              </div>
            ) : (
              [...undoStack].reverse().map((entry) => (
                <div key={entry.id} className="px-4 py-3 flex items-center justify-between gap-3 text-[13px]">
                  <span className="font-medium truncate">{entry.label}</span>
                  <span className="text-[12px] text-[var(--rf-ink-subtle)] tabular-nums shrink-0">
                    {formatDateTime(entry.timestamp)}
                  </span>
                </div>
              ))
            )}
          </div>
        </section>
      </div>
    </div>
  );
}

export function FerryView({
  visibility,
  peers,
  queuedFiles,
  onVisibilityChange,
  onSendToPeer,
  onClearQueue,
}: {
  visibility: FerryVisibility;
  peers: FerryPeer[];
  queuedFiles: FsNode[];
  onVisibilityChange: (v: FerryVisibility) => void;
  onSendToPeer: (peer: FerryPeer) => void;
  onClearQueue: () => void;
}) {
  const [selectedPeer, setSelectedPeer] = useState<FerryPeer | null>(null);
  const visiblePeers =
    visibility === 'off'
      ? []
      : visibility === 'trusted'
      ? peers.filter((p) => p.trusted)
      : peers;

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-6">
        <div>
          <h1 className="text-[20px] font-semibold">Ferry</h1>
          <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5">
            Send files directly to nearby devices over your local network.
          </p>
        </div>

        <div className="flex items-center gap-1 p-1 bg-[var(--rf-surface-sunken)] rounded-lg w-fit">
          {(
            [
              { id: 'off', label: 'Off' },
              { id: 'trusted', label: 'Trusted only' },
              { id: 'everyone', label: 'Everyone nearby' },
            ] as { id: FerryVisibility; label: string }[]
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => onVisibilityChange(opt.id)}
              className={`px-3 h-8 rounded-md text-[13px] font-medium cursor-pointer whitespace-nowrap ${
                visibility === opt.id
                  ? 'bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] shadow-sm'
                  : 'text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)]'
              }`}
            >
              {opt.label}
            </button>
          ))}
        </div>

        {queuedFiles.length > 0 && (
          <div className="p-4 rounded-xl bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-between gap-3">
            <div className="text-[13px] font-medium">
              {queuedFiles.length} item{queuedFiles.length === 1 ? '' : 's'} ready to send. Pick a nearby device below.
            </div>
            <button
              type="button"
              onClick={onClearQueue}
              className="text-[12px] font-semibold hover:underline cursor-pointer shrink-0"
            >
              Clear
            </button>
          </div>
        )}

        <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
          {visiblePeers.length === 0 ? (
            <div className="p-10 text-center">
              <Radio className="w-7 h-7 text-[var(--rf-ink-subtle)] mx-auto mb-2.5" />
              <p className="text-[14px] font-medium">
                {visibility === 'off' ? 'Ferry is turned off' : 'Listening for nearby devices'}
              </p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                {visibility === 'off'
                  ? 'Switch visibility to Trusted only or Everyone nearby to discover peers.'
                  : 'Keep both devices on the same Wi-Fi network.'}
              </p>
            </div>
          ) : (
            visiblePeers.map((peer) => (
              <div key={peer.id} className="px-4 py-3.5 flex items-center justify-between gap-3">
                <div className="min-w-0">
                  <div className="text-[14px] font-medium">{peer.name}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)]">
                    {peer.device} · {peer.distanceLabel} · {peer.trusted ? 'Trusted' : 'Unpaired'}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => setSelectedPeer(peer)}
                  className="h-9 px-3.5 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] flex items-center gap-1.5 cursor-pointer shrink-0"
                >
                  <Send className="w-3.5 h-3.5" />
                  <span>{queuedFiles.length > 0 ? 'Send' : 'Pair'}</span>
                </button>
              </div>
            ))
          )}
        </div>

        {selectedPeer && (
          <div className="p-5 rounded-xl bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] space-y-3">
            <div className="flex items-center justify-between">
              <h2 className="text-[15px] font-semibold">Confirm PIN for {selectedPeer.name}</h2>
              <button
                type="button"
                onClick={() => setSelectedPeer(null)}
                className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <p className="text-[28px] font-mono font-semibold tracking-widest tabular-nums text-[var(--rf-accent-text)]">
              {selectedPeer.pairingPin}
            </p>
            <p className="text-[13px] text-[var(--rf-ink-muted)]">
              Verify this code matches the receiving device before starting transfer.
            </p>
            <button
              type="button"
              onClick={() => {
                onSendToPeer(selectedPeer);
                setSelectedPeer(null);
              }}
              className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
            >
              {queuedFiles.length > 0
                ? `Send ${queuedFiles.length} item${queuedFiles.length === 1 ? '' : 's'}`
                : 'Confirm pairing'}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export function RemoteView({
  connections,
  onAddConnection,
  onBrowseConnection,
}: {
  connections: RemoteConnection[];
  onAddConnection: (conn: { label: string; protocol: 'sftp' | 'ftp'; host: string; port: number; username: string; authMethod: 'key' | 'password' }) => void;
  onBrowseConnection: (rootNodeId: string) => void;
}) {
  const [adding, setAdding] = useState(false);
  const [label, setLabel] = useState('');
  const [protocol, setProtocol] = useState<'sftp' | 'ftp'>('sftp');
  const [host, setHost] = useState('');
  const [port, setPort] = useState('22');
  const [username, setUsername] = useState('');
  const [authMethod, setAuthMethod] = useState<'key' | 'password'>('key');
  const [error, setError] = useState('');

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const parsedPort = Number(port);
    if (!label.trim() || !host.trim() || !username.trim()) {
      setError('Label, host, and username are required.');
      return;
    }
    if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
      setError('Port must be a number between 1 and 65535.');
      return;
    }
    setError('');
    onAddConnection({
      label: label.trim(),
      protocol,
      host: host.trim(),
      port: parsedPort,
      username: username.trim(),
      authMethod,
    });
    setLabel('');
    setHost('');
    setUsername('');
    setAdding(false);
  };

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-5">
        <div className="flex items-center justify-between gap-3">
          <div>
            <h1 className="text-[20px] font-semibold">Remote locations</h1>
            <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5">
              SFTP and FTP connections backed by the platform Keystore. No plaintext secrets are logged or persisted.
            </p>
          </div>
          <button
            type="button"
            onClick={() => setAdding((a) => !a)}
            className="h-9 px-3.5 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold flex items-center gap-1.5 cursor-pointer shrink-0"
          >
            <Plus className="w-4 h-4" />
            <span>Add host</span>
          </button>
        </div>

        {adding && (
          <form
            onSubmit={submit}
            className="p-5 rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] space-y-4"
          >
            <div className="grid sm:grid-cols-2 gap-3">
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Label</label>
                <input
                  value={label}
                  onChange={(e) => setLabel(e.target.value)}
                  placeholder="Home server"
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
                />
              </div>
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Protocol</label>
                <select
                  value={protocol}
                  onChange={(e) => {
                    const p = e.target.value as 'sftp' | 'ftp';
                    setProtocol(p);
                    setPort(p === 'sftp' ? '22' : '21');
                  }}
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
                >
                  <option value="sftp">SFTP (SSH)</option>
                  <option value="ftp">FTP</option>
                </select>
              </div>
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Host</label>
                <input
                  value={host}
                  onChange={(e) => setHost(e.target.value)}
                  placeholder="files.example.local"
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px] font-mono"
                />
              </div>
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Port</label>
                <input
                  value={port}
                  onChange={(e) => setPort(e.target.value)}
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px] font-mono tabular-nums"
                />
              </div>
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Username</label>
                <input
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  placeholder="deploy"
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
                />
              </div>
              <div>
                <label className="block text-[12px] font-medium text-[var(--rf-ink-muted)] mb-1">Auth method</label>
                <select
                  value={authMethod}
                  onChange={(e) => setAuthMethod(e.target.value as 'key' | 'password')}
                  className="w-full h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
                >
                  <option value="key">SSH Key (Keystore)</option>
                  <option value="password">Password (Keystore)</option>
                </select>
              </div>
            </div>
            {error && <p className="text-[12px] text-[var(--rf-danger-text)]">{error}</p>}
            <div className="flex items-center justify-between gap-3">
              <span className="flex items-center gap-1.5 text-[12px] text-[var(--rf-ink-muted)]">
                <ShieldCheck className="w-4 h-4 text-[var(--rf-success-text)]" />
                Credentials stay in Keystore memory only
              </span>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setAdding(false)}
                  className="h-9 px-3 rounded-lg text-[13px] hover:bg-[var(--rf-hover)] cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold cursor-pointer"
                >
                  Save host
                </button>
              </div>
            </div>
          </form>
        )}

        <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
          {connections.map((conn) => (
            <div key={conn.id} className="px-4 py-3.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                <Server className="w-5 h-5 text-[var(--rf-accent-text)] shrink-0" />
                <div className="min-w-0">
                  <div className="text-[14px] font-medium truncate">{conn.label}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] font-mono truncate">
                    {conn.protocol.toUpperCase()} · {conn.username}@{conn.host}:{conn.port}
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onBrowseConnection(conn.rootNodeId)}
                className="h-8 px-3 rounded-md border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[13px] font-medium cursor-pointer shrink-0"
              >
                Browse
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export function SettingsView({
  settings,
  indexedCount,
  onUpdate,
  onTrimCache,
}: {
  settings: AppSettings;
  indexedCount: number;
  onUpdate: (patch: Partial<AppSettings>) => void;
  onTrimCache: () => void;
}) {
  const Toggle = ({
    checked,
    label,
    onChange,
  }: {
    checked: boolean;
    label: string;
    onChange: (next: boolean) => void;
  }) => (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={`w-[44px] h-[26px] rounded-full p-0.5 transition-colors cursor-pointer shrink-0 ${
        checked ? 'bg-[var(--rf-accent)]' : 'bg-[var(--rf-outline-strong)]'
      }`}
    >
      <span
        className={`block w-[22px] h-[22px] rounded-full bg-white transition-transform ${
          checked ? 'translate-x-[18px]' : 'translate-x-0'
        }`}
      />
    </button>
  );

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-2xl mx-auto px-4 sm:px-8 py-6 space-y-6">
        <h1 className="text-[20px] font-semibold">Settings</h1>

        <section className="space-y-1.5">
          <h2 className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1">Appearance</h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60">
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Theme</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">Warm parchment light or obsidian dark</div>
              </div>
              <select
                aria-label="Theme"
                value={settings.theme}
                onChange={(e) => onUpdate({ theme: e.target.value as ThemeMode })}
                className="h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
              >
                <option value="light">Light</option>
                <option value="dark">Dark</option>
                <option value="system">System</option>
              </select>
            </div>
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">List density</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">Compact shows more rows per screen</div>
              </div>
              <select
                aria-label="List density"
                value={settings.density}
                onChange={(e) => onUpdate({ density: e.target.value as 'standard' | 'compact' })}
                className="h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
              >
                <option value="standard">Standard</option>
                <option value="compact">Compact</option>
              </select>
            </div>
          </div>
        </section>

        <section className="space-y-1.5">
          <h2 className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1">Browsing</h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60">
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div className="text-[14px] font-medium">Default sort</div>
              <select
                aria-label="Default sort"
                value={settings.defaultSort}
                onChange={(e) => onUpdate({ defaultSort: e.target.value as SortField })}
                className="h-9 px-3 rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
              >
                <option value="name">Name</option>
                <option value="size">Size</option>
                <option value="modifiedAt">Modified</option>
                <option value="type">Type</option>
              </select>
            </div>
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Show hidden files</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">Display dotfiles such as .cache</div>
              </div>
              <Toggle
                checked={settings.showHidden}
                label="Show hidden files"
                onChange={(showHidden) => onUpdate({ showHidden })}
              />
            </div>
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Thumbnails</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">Load image previews in list and grid views</div>
              </div>
              <Toggle
                checked={settings.thumbnailsEnabled}
                label="Thumbnails"
                onChange={(thumbnailsEnabled) => onUpdate({ thumbnailsEnabled })}
              />
            </div>
          </div>
        </section>

        <section className="space-y-1.5">
          <h2 className="text-[13px] font-medium text-[var(--rf-ink-subtle)] px-1">Memory & features</h2>
          <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60">
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Thumbnail cache</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
                  {settings.cacheUsedMb} MB used of {settings.cacheBudgetMb} MB budget · {indexedCount} indexed names
                </div>
              </div>
              <button
                type="button"
                onClick={onTrimCache}
                className="h-8 px-3 rounded-md border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[12px] font-medium cursor-pointer"
              >
                Trim cache
              </button>
            </div>
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Network locations (SFTP / FTP)</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">
                  Optional feature module (rfa-net)
                </div>
              </div>
              <Toggle
                checked={settings.remoteEnabled}
                label="Enable network locations"
                onChange={(remoteEnabled) => onUpdate({ remoteEnabled })}
              />
            </div>
          </div>
        </section>

        <section className="px-1 text-[12px] text-[var(--rf-ink-subtle)]">
          RustyFiles · Warm parchment & obsidian design tokens ported from design/tokens.json · MIT License
        </section>
      </div>
    </div>
  );
}

export function SimpleCollectionView({
  title,
  subtitle,
  nodes,
  allNodes,
  emptyTitle,
  onOpen,
  onPreview,
}: {
  title: string;
  subtitle: string;
  nodes: FsNode[];
  allNodes: FsNode[];
  emptyTitle: string;
  onOpen: (node: FsNode) => void;
  onPreview: (node: FsNode) => void;
}) {
  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-4 sm:px-8 py-6 space-y-5">
        <div>
          <h1 className="text-[20px] font-semibold">{title}</h1>
          <p className="text-[13px] text-[var(--rf-ink-muted)] mt-0.5">{subtitle}</p>
        </div>
        <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
          {nodes.length === 0 ? (
            <div className="p-10 text-center text-[14px] text-[var(--rf-ink-muted)]">{emptyTitle}</div>
          ) : (
            nodes.map((node) => (
              <div key={node.id} className="px-4 py-3 flex items-center gap-3 hover:bg-[var(--rf-hover)]">
                <button
                  type="button"
                  onClick={() => (node.kind === 'archive' ? onOpen(node) : onPreview(node))}
                  className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                >
                  <FileIcon node={node} className="w-5 h-5 shrink-0" />
                  <div className="min-w-0 flex-1">
                    <div className="text-[14px] font-medium truncate">{node.name}</div>
                    <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                      {node.parentId ? getDisplayPath(allNodes, node.parentId) : 'Internal storage'} ·{' '}
                      {formatBytes(node.size)}
                    </div>
                  </div>
                </button>
                <span className="text-[12px] text-[var(--rf-ink-subtle)] tabular-nums shrink-0">
                  {formatShortDate(node.modifiedAt)}
                </span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
