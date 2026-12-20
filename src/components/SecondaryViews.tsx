import { useEffect, useMemo, useState } from 'react';
import {
  Archive,
  ArrowUpDown,
  Check,
  ChevronRight,
  Database,
  FileText,
  Folder,
  Image as ImageIcon,
  LayoutGrid,
  Music,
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
  Smartphone,
  Star,
  Trash2,
  Undo2,
  Video,
  X,
} from 'lucide-react';
import { BIG_FILE_THRESHOLDS, getBigFiles, summarizeBigFiles, type SizeThresholdId } from '../lib/bigFiles';
import { getFavoriteNodes, type IncomingTransfer } from '../lib/favorites';
import { formatShortDateDayMonth } from '../lib/fileChips';
import { ROOT_INTERNAL_ID, getDisplayPath } from '../lib/fsOps';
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
} from '../lib/fsTypes';
import { formatBytes, formatDateTime, formatShortDate } from '../lib/preview';
import { buildNameIndex, queryNameIndex, type SearchFilter } from '../lib/search';
import { FileIcon } from './FileIcon';
import { StorageBreakdownChart } from './StorageBreakdownChart';

const HOME_CATEGORIES: {
  id: string;
  label: string;
  tileClass: string;
  iconClass: string;
  dot?: boolean;
  target: { route: AppRoute; locationId?: string };
}[] = [
  {
    id: 'images',
    label: 'Images',
    tileClass: 'bg-[#00C853]/14 border-[#00C853]/28 group-hover:bg-[#00C853]/22',
    iconClass: 'text-[#69F0AE]',
    dot: true,
    target: { route: 'browser', locationId: 'dir:camera' },
  },
  {
    id: 'videos',
    label: 'Videos',
    tileClass: 'bg-[#9C27B0]/18 border-[#CE93D8]/28 group-hover:bg-[#9C27B0]/26',
    iconClass: 'text-[#CE93D8]',
    target: { route: 'browser', locationId: 'dir:pictures' },
  },
  {
    id: 'docs',
    label: 'Docs',
    tileClass: 'bg-[#FF9800]/15 border-[#FF9800]/30 group-hover:bg-[#FF9800]/22',
    iconClass: 'text-[#FFB74D]',
    dot: true,
    target: { route: 'browser', locationId: 'dir:documents' },
  },
  {
    id: 'music',
    label: 'Music',
    tileClass: 'bg-[#00C853]/14 border-[#00C853]/28 group-hover:bg-[#00C853]/22',
    iconClass: 'text-[#69F0AE]',
    target: { route: 'browser', locationId: 'dir:music' },
  },
  {
    id: 'apks',
    label: 'APKs',
    tileClass: 'bg-[var(--rf-surface)] border-[var(--rf-outline)] group-hover:bg-[var(--rf-surface-raised)]',
    iconClass: 'text-[var(--rf-ink)]',
    target: { route: 'search' },
  },
  {
    id: 'downloads',
    label: 'Bluetooth & downloads',
    tileClass: 'bg-[#9C27B0]/18 border-[#CE93D8]/28 group-hover:bg-[#9C27B0]/26',
    iconClass: 'text-[#CE93D8]',
    target: { route: 'browser', locationId: 'dir:download' },
  },
  {
    id: 'archives',
    label: 'Archives',
    tileClass: 'bg-[#FF9800]/15 border-[#FF9800]/30 group-hover:bg-[#FF9800]/22',
    iconClass: 'text-[#FFB74D]',
    target: { route: 'archives' },
  },
  {
    id: 'more',
    label: 'More',
    tileClass: 'bg-[var(--rf-surface)] border-[var(--rf-outline)] group-hover:bg-[var(--rf-surface-raised)]',
    iconClass: 'text-[var(--rf-ink-muted)]',
    target: { route: 'browser', locationId: ROOT_INTERNAL_ID },
  },
];

function CategoryGlyph({ id, className }: { id: string; className: string }) {
  const cls = `w-5 h-5 ${className}`;
  switch (id) {
    case 'images':
      return <ImageIcon className={cls} strokeWidth={1.8} />;
    case 'videos':
      return <Video className={cls} strokeWidth={1.8} />;
    case 'docs':
      return <FileText className={cls} strokeWidth={1.8} />;
    case 'music':
      return <Music className={cls} strokeWidth={1.8} />;
    case 'apks':
      return <Smartphone className={cls} strokeWidth={1.8} />;
    case 'downloads':
      return <ArrowUpDown className={cls} strokeWidth={1.8} />;
    case 'archives':
      return <Archive className={cls} strokeWidth={1.8} />;
    default:
      return <LayoutGrid className={cls} strokeWidth={1.8} />;
  }
}

export function HomeView({
  nodes,
  trashCount,
  activeJobsCount,
  settings,
  onNavigate,
  onOpenPreview,
}: {
  nodes: FsNode[];
  pinnedIds?: string[];
  trashCount: number;
  activeJobsCount: number;
  settings: AppSettings;
  onNavigate: (route: AppRoute, locationId?: string) => void;
  onOpenFolder?: (nodeId: string) => void;
  onOpenPreview: (node: FsNode) => void;
  onToggleFavorite?: (id: string) => void;
}) {
  const recentFiles = useMemo(
    () =>
      nodes
        .filter((n) => n.backend === 'local' && n.kind === 'file' && !n.hidden)
        .sort((a, b) => b.modifiedAt - a.modifiedAt)
        .slice(0, 4),
    [nodes]
  );

  const archiveCount = useMemo(
    () => nodes.filter((n) => n.kind === 'archive' && n.backend !== 'trash').length,
    [nodes]
  );

  const [isDesktop, setIsDesktop] = useState(() =>
    typeof window !== 'undefined' ? window.matchMedia('(min-width: 768px)').matches : true
  );
  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(min-width: 768px)');
    const onChange = (e: MediaQueryListEvent) => setIsDesktop(e.matches);
    setIsDesktop(mq.matches);
    mq.addEventListener?.('change', onChange);
    return () => mq.removeEventListener?.('change', onChange);
  }, []);

  const bigFilesSummary = useMemo(
    () => summarizeBigFiles(getBigFiles(nodes, { minBytes: 1024 * 1024, showHidden: settings.showHidden })),
    [nodes, settings.showHidden]
  );

  const toolRowCls =
    'w-full px-3.5 min-h-[60px] flex items-center gap-3 hover:bg-[var(--rf-hover)] transition-colors text-left cursor-pointer';

  const formatRecentDate = (ts: number) => {
    const now = Date.UTC(2026, 11, 20);
    return ts >= now ? 'Today' : formatShortDateDayMonth(ts);
  };

  return (
    <div className="flex-1 overflow-y-auto pb-20 md:pb-8 bg-[var(--rf-bg)]">
      <div className="max-w-xl md:max-w-3xl mx-auto px-4 sm:px-6 pt-5 pb-6 space-y-6">
        {/* Title "Files" (permanent dark mode, no theme toggle) */}
        <h1 className="text-[24px] leading-[30px] font-semibold tracking-tight text-[var(--rf-ink)]">
          Files
        </h1>

        {/* Search field */}
        <button
          type="button"
          onClick={() => onNavigate('search')}
          className="w-full h-11 px-3.5 rounded-[10px] bg-[var(--rf-surface)] border border-[var(--rf-outline)] hover:border-[var(--rf-outline-strong)] flex items-center gap-2.5 text-[14px] text-[var(--rf-ink-muted)] cursor-pointer transition-colors"
        >
          <Search className="w-[18px] h-[18px] shrink-0" strokeWidth={1.8} />
          <span className="truncate">Search files and folders</span>
        </button>

        {/* Storage card with segmented bar (68% filled) */}
        <section aria-labelledby="home-storage">
          <div className="rf-card p-4 space-y-3">
            <button
              type="button"
              onClick={() => onNavigate('browser', ROOT_INTERNAL_ID)}
              className="w-full text-left space-y-2.5 cursor-pointer"
            >
              <div className="flex items-baseline justify-between gap-2">
                <h2 id="home-storage" className="text-[15px] font-semibold text-[var(--rf-ink)]">
                  Internal storage
                </h2>
                <span className="text-[13px] text-[var(--rf-ink-muted)] tabular-nums">
                  41.2 GB free
                </span>
              </div>

              {/* Segmented usage bar */}
              <div className="h-2.5 w-full rounded-full bg-[var(--rf-surface-sunken)] overflow-hidden flex gap-[2px]">
                <div className="h-full bg-[#12996A]" style={{ width: '28%' }} />
                <div className="h-full bg-[#D9603F]" style={{ width: '18%' }} />
                <div className="h-full bg-[#8A55D0]" style={{ width: '13%' }} />
                <div className="h-full bg-[#5B6472]" style={{ width: '9%' }} />
              </div>

              <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
                86.8 GB used of 128 GB
              </div>

              <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[12px] text-[var(--rf-ink-muted)] pt-0.5">
                <span className="inline-flex items-center gap-1.5">
                  <span className="w-2 h-2 rounded-full bg-[#12996A]" />
                  Images
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <span className="w-2 h-2 rounded-full bg-[#D9603F]" />
                  Videos
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <span className="w-2 h-2 rounded-full bg-[#8A55D0]" />
                  Docs
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <span className="w-2 h-2 rounded-full bg-[#5B6472]" />
                  Other
                </span>
              </div>
            </button>
          </div>
        </section>

        {/* Pinned 4 x 2 category shortcuts */}
        <section aria-labelledby="home-pinned" className="space-y-3">
          <div className="flex items-center justify-between px-0.5">
            <h2
              id="home-pinned"
              className="text-[12px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)]"
            >
              Pinned
            </h2>
            <button
              type="button"
              onClick={() => onNavigate('favorites')}
              className="text-[13px] font-medium text-[var(--rf-accent-text)] hover:underline cursor-pointer"
            >
              Manage
            </button>
          </div>

          <div className="grid grid-cols-4 gap-y-4 gap-x-2">
            {HOME_CATEGORIES.map((cat) => (
              <button
                key={cat.id}
                type="button"
                onClick={() => onNavigate(cat.target.route, cat.target.locationId)}
                className="flex flex-col items-center gap-1.5 text-center cursor-pointer group"
              >
                <span
                  className={`relative w-12 h-12 rounded-[12px] border flex items-center justify-center transition-all group-active:scale-95 ${cat.tileClass}`}
                >
                  <CategoryGlyph id={cat.id} className={cat.iconClass} />
                  {cat.dot && (
                    <span
                      aria-label="New items"
                      className="absolute -top-1 -right-1 w-2.5 h-2.5 rounded-full bg-[var(--rf-accent)] ring-2 ring-[var(--rf-bg)]"
                    />
                  )}
                </span>
                <span className="text-[12px] leading-tight text-[var(--rf-ink-muted)] group-hover:text-[var(--rf-ink)] max-w-[76px] transition-colors">
                  {cat.label}
                </span>
              </button>
            ))}
          </div>
        </section>

        {/* Tools 4-row card */}
        <section aria-labelledby="home-tools" className="space-y-2.5">
          <h2
            id="home-tools"
            className="text-[12px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)] px-0.5"
          >
            Tools
          </h2>
          <div className="rf-card divide-y divide-[var(--rf-divider)] overflow-hidden">
            <button type="button" onClick={() => onNavigate('large')} className={toolRowCls}>
              <span className="w-8 h-8 rounded-[8px] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-center shrink-0">
                <Database className="w-[18px] h-[18px]" strokeWidth={1.8} />
              </span>
              <div className="flex-1 min-w-0">
                <div className="text-[14px] font-medium text-[var(--rf-ink)]">Large files</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                  {bigFilesSummary.count > 0
                    ? `Over 1 MB, largest first · ${bigFilesSummary.count} items`
                    : 'Over 1 MB, largest first'}
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>

            <button type="button" onClick={() => onNavigate('archives')} className={toolRowCls}>
              <span className="w-8 h-8 rounded-[8px] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-center shrink-0">
                <Archive className="w-[18px] h-[18px]" strokeWidth={1.8} />
              </span>
              <div className="flex-1 min-w-0">
                <div className="text-[14px] font-medium text-[var(--rf-ink)]">Archives</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)] truncate">
                  ZIP, TAR.GZ, 7z ({archiveCount})
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>

            <button type="button" onClick={() => onNavigate('operations')} className={toolRowCls}>
              <span className="w-8 h-8 rounded-[8px] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-center shrink-0">
                <Undo2 className="w-[18px] h-[18px]" strokeWidth={1.8} />
              </span>
              <div className="flex-1 min-w-0">
                <div className="text-[14px] font-medium text-[var(--rf-ink)]">Operations and undo</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                  {activeJobsCount > 0 ? `${activeJobsCount} active job${activeJobsCount === 1 ? '' : 's'}` : 'Job queue and journal'}
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>

            <button type="button" onClick={() => onNavigate('trash')} className={toolRowCls}>
              <span className="w-8 h-8 rounded-[8px] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-center shrink-0">
                <Trash2 className="w-[18px] h-[18px]" strokeWidth={1.8} />
              </span>
              <div className="flex-1 min-w-0">
                <div className="text-[14px] font-medium text-[var(--rf-ink)]">Trash</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                  Restore or empty ({trashCount})
                </div>
              </div>
              <ChevronRight className="w-4 h-4 text-[var(--rf-ink-subtle)]" />
            </button>
          </div>
        </section>

        {/* Recent files */}
        <section aria-labelledby="home-recent" className="space-y-2.5">
          <div className="flex items-center justify-between px-0.5">
            <h2
              id="home-recent"
              className="text-[12px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)]"
            >
              Recent
            </h2>
            <button
              type="button"
              onClick={() => onNavigate('recent')}
              className="text-[13px] font-medium text-[var(--rf-accent-text)] hover:underline cursor-pointer"
            >
              View all
            </button>
          </div>
          <div className="rf-card divide-y divide-[var(--rf-divider)] overflow-hidden">
            {recentFiles.map((file) => (
              <button
                key={file.id}
                type="button"
                onClick={() => onOpenPreview(file)}
                className="w-full px-3.5 min-h-[60px] flex items-center gap-3 hover:bg-[var(--rf-hover)] text-left cursor-pointer transition-colors"
              >
                <FileIcon node={file} size="md" />
                <div className="min-w-0 flex-1">
                  <div className="text-[14px] font-medium text-[var(--rf-ink)] truncate">
                    {file.name}
                  </div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums mt-0.5">
                    {formatRecentDate(file.modifiedAt)} · {formatBytes(file.size)}
                  </div>
                </div>
              </button>
            ))}
          </div>
        </section>

        {/* Full storage breakdown bar chart (Recharts) on desktop/tablet */}
        {isDesktop && (
          <section>
            <StorageBreakdownChart nodes={nodes} />
          </section>
        )}
      </div>
    </div>
  );
}

export function FavoritesView({
  nodes,
  pinnedIds,
  showHidden,
  onOpenFolder,
  onOpenPreview,
  onToggleFavorite,
}: {
  nodes: FsNode[];
  pinnedIds: string[];
  showHidden: boolean;
  onOpenFolder: (nodeId: string) => void;
  onOpenPreview: (node: FsNode) => void;
  onToggleFavorite: (id: string) => void;
}) {
  const favorites = useMemo(() => getFavoriteNodes(nodes, pinnedIds), [nodes, pinnedIds]);
  const allFolders = useMemo(
    () =>
      nodes
        .filter((n) => n.kind === 'dir' && n.backend === 'local' && !n.id.startsWith('root:') && (showHidden || !n.hidden))
        .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true })),
    [nodes, showHidden]
  );

  return (
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
      <div className="max-w-3xl mx-auto px-4 sm:px-6 py-6 space-y-6">
        <div>
          <h1 className="text-[24px] font-bold tracking-tight">Pinned</h1>
          <p className="text-[14px] text-[var(--rf-ink-muted)] mt-0.5">
            Pin folders and files for one-tap access from Files and the sidebar.
          </p>
        </div>

        <section className="space-y-2">
          <h2 className="text-[13px] font-bold text-[var(--rf-ink-muted)] px-1">
            Pinned ({favorites.length})
          </h2>
          <div className="rounded-[12px] bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/70 overflow-hidden">
            {favorites.length === 0 ? (
              <div className="p-8 text-center text-[14px] text-[var(--rf-ink-muted)]">
                Nothing pinned yet. Tap the star beside any folder below.
              </div>
            ) : (
              favorites.map((item) => (
                <div key={item.id} className="px-4 min-h-[56px] py-2 flex items-center gap-3 hover:bg-[var(--rf-hover)]">
                  <button
                    type="button"
                    onClick={() =>
                      item.kind === 'dir' || item.kind === 'archive'
                        ? onOpenFolder(item.id)
                        : onOpenPreview(item)
                    }
                    className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                  >
                    <FileIcon node={item} className="w-5 h-5 shrink-0" />
                    <div className="min-w-0 flex-1">
                      <div className="text-[15px] font-medium truncate">{item.name}</div>
                      <div className="text-[12px] text-[var(--rf-ink-muted)] truncate">
                        {item.parentId ? getDisplayPath(nodes, item.parentId) : 'Internal storage'}
                      </div>
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleFavorite(item.id)}
                    aria-label={`Remove ${item.name} from favorites`}
                    className="w-10 h-10 rounded-full flex items-center justify-center hover:bg-[var(--rf-pressed)] text-[var(--rf-accent-text)] cursor-pointer shrink-0"
                  >
                    <Star className="w-5 h-5 fill-current" />
                  </button>
                </div>
              ))
            )}
          </div>
        </section>

        <section className="space-y-2">
          <h2 className="text-[13px] font-bold text-[var(--rf-ink-muted)] px-1">All folders</h2>
          <div className="rounded-[12px] bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/70 overflow-hidden">
            {allFolders.map((folder) => {
              const pinned = pinnedIds.includes(folder.id);
              return (
                <div key={folder.id} className="px-4 min-h-[52px] py-1.5 flex items-center gap-3 hover:bg-[var(--rf-hover)]">
                  <button
                    type="button"
                    onClick={() => onOpenFolder(folder.id)}
                    className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                  >
                    <FileIcon node={folder} className="w-5 h-5 shrink-0" />
                    <span className="text-[14px] font-medium truncate">{getDisplayPath(nodes, folder.id)}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleFavorite(folder.id)}
                    aria-label={pinned ? `Unpin ${folder.name}` : `Pin ${folder.name}`}
                    className={`w-10 h-10 rounded-full flex items-center justify-center hover:bg-[var(--rf-pressed)] cursor-pointer shrink-0 ${
                      pinned ? 'text-[var(--rf-accent-text)]' : 'text-[var(--rf-ink-subtle)]'
                    }`}
                  >
                    <Star className={`w-4 h-4 ${pinned ? 'fill-current' : ''}`} />
                  </button>
                </div>
              );
            })}
          </div>
        </section>
      </div>
    </div>
  );
}

export function BigFilesView({
  nodes,
  showHidden,
  onPreview,
  onTrash,
}: {
  nodes: FsNode[];
  showHidden: boolean;
  onPreview: (node: FsNode) => void;
  onTrash: (node: FsNode) => void;
}) {
  const [thresholdId, setThresholdId] = useState<SizeThresholdId>('1mb');
  const activeThreshold = BIG_FILE_THRESHOLDS.find((t) => t.id === thresholdId) ?? BIG_FILE_THRESHOLDS[1];

  const files = useMemo(
    () => getBigFiles(nodes, { minBytes: activeThreshold.minBytes, showHidden }),
    [nodes, activeThreshold.minBytes, showHidden]
  );
  const summary = useMemo(() => summarizeBigFiles(files), [files]);
  const maxBytes = summary.largest?.size ?? 1;

  return (
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
      <div className="max-w-3xl mx-auto px-4 sm:px-6 py-6 space-y-5">
        <div>
          <h1 className="text-[24px] font-semibold tracking-tight">Large files</h1>
          <p className="text-[14px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
            {summary.count === 0
              ? `No local files match ${activeThreshold.label}.`
              : `${summary.count} file${summary.count === 1 ? '' : 's'} · ${formatBytes(summary.totalBytes)} total · sorted largest first`}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Minimum file size filter">
          {BIG_FILE_THRESHOLDS.map((opt) => {
            const active = opt.id === thresholdId;
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => setThresholdId(opt.id)}
                className={`h-9 px-3.5 rounded-[8px] text-[13px] font-medium whitespace-nowrap cursor-pointer transition-colors shrink-0 ${
                  active
                    ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-semibold'
                    : 'bg-[var(--rf-surface)] border border-[var(--rf-outline)] text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)] hover:text-[var(--rf-ink)]'
                }`}
              >
                {opt.label}
              </button>
            );
          })}
        </div>

        <div className="rf-card divide-y divide-[var(--rf-divider)] overflow-hidden">
          {files.length === 0 ? (
            <div className="p-10 text-center">
              <Database className="w-7 h-7 text-[var(--rf-ink-subtle)] mx-auto mb-2.5" />
              <p className="text-[14px] font-medium">No files over this threshold</p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                Try choosing a smaller size filter above to see more files.
              </p>
            </div>
          ) : (
            files.map((file) => {
              const pct = Math.max(4, Math.round((file.size / maxBytes) * 100));
              return (
                <div key={file.id} className="px-4 py-3 flex items-center gap-3 hover:bg-[var(--rf-hover)]">
                  <button
                    type="button"
                    onClick={() => onPreview(file)}
                    className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                  >
                    <FileIcon node={file} className="w-5 h-5 shrink-0" />
                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="flex items-baseline justify-between gap-2">
                        <span className="text-[14px] font-medium truncate">{file.name}</span>
                        <span className="text-[13px] font-mono font-semibold tabular-nums text-[var(--rf-ink)] shrink-0">
                          {formatBytes(file.size)}
                        </span>
                      </div>
                      <div className="text-[12px] text-[var(--rf-ink-muted)] truncate">
                        {file.parentId ? getDisplayPath(nodes, file.parentId) : 'Internal storage'}
                      </div>
                      <div className="h-1.5 w-full rounded-full bg-[var(--rf-surface-sunken)] overflow-hidden">
                        <div
                          className="h-full rounded-full bg-[var(--rf-accent)]"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={() => onTrash(file)}
                    aria-label={`Move ${file.name} to Trash`}
                    className="w-10 h-10 rounded-full flex items-center justify-center hover:bg-[var(--rf-danger-subtle)] text-[var(--rf-ink-muted)] hover:text-[var(--rf-danger-text)] cursor-pointer shrink-0"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              );
            })
          )}
        </div>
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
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

        <div className="flex flex-wrap items-center gap-1 p-1 bg-[var(--rf-surface-sunken)] rounded-lg">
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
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
  incomingTransfers,
  queuedFiles,
  onVisibilityChange,
  onSendToPeer,
  onRespondTransfer,
  onClearQueue,
}: {
  visibility: FerryVisibility;
  peers: FerryPeer[];
  incomingTransfers: IncomingTransfer[];
  queuedFiles: FsNode[];
  onVisibilityChange: (v: FerryVisibility) => void;
  onSendToPeer: (peer: FerryPeer) => void;
  onRespondTransfer: (id: string, action: 'accept' | 'decline') => void;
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
      <div className="max-w-3xl mx-auto px-4 sm:px-6 py-6 space-y-6">
        <div>
          <h1 className="text-[24px] font-bold tracking-tight">Transfers</h1>
          <p className="text-[14px] text-[var(--rf-ink-muted)] mt-0.5">
            Direct nearby file sharing (Ferry) with peer verification.
          </p>
        </div>

        {/* Incoming transfer requests with green M3 progress bars */}
        <section className="space-y-2.5" aria-labelledby="transfers-incoming">
          <h2 id="transfers-incoming" className="text-[13px] font-bold text-[var(--rf-ink-muted)] px-1">
            Incoming & active
          </h2>
          <div className="rounded-[12px] bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/70 overflow-hidden">
            {incomingTransfers.length === 0 ? (
              <div className="p-6 text-center text-[13px] text-[var(--rf-ink-muted)]">
                No incoming transfers right now.
              </div>
            ) : (
              incomingTransfers.map((tr) => (
                <div key={tr.id} className="p-4 space-y-3">
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium truncate">{tr.fileName}</div>
                      <div className="text-[12px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
                        From {tr.senderName} · {tr.senderDevice} · {formatBytes(tr.sizeBytes)}
                      </div>
                    </div>
                    {tr.status === 'pending' ? (
                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          type="button"
                          onClick={() => onRespondTransfer(tr.id, 'decline')}
                          className="h-9 px-3.5 rounded-[10px] border border-[var(--rf-outline-strong)] text-[13px] font-medium hover:bg-[var(--rf-hover)] cursor-pointer"
                        >
                          Decline
                        </button>
                        <button
                          type="button"
                          onClick={() => onRespondTransfer(tr.id, 'accept')}
                          className="h-9 px-3.5 rounded-[10px] bg-[var(--m3-tertiary)] text-[var(--m3-on-tertiary)] text-[13px] font-bold hover:opacity-90 flex items-center gap-1.5 cursor-pointer"
                        >
                          <Check className="w-4 h-4" />
                          <span>Accept</span>
                        </button>
                      </div>
                    ) : (
                      <span
                        className={`text-[12px] font-bold capitalize ${
                          tr.status === 'declined'
                            ? 'text-[var(--rf-danger-text)]'
                            : 'text-[var(--rf-success-text)]'
                        }`}
                      >
                        {tr.status === 'done'
                          ? 'Completed'
                          : tr.status === 'accepted'
                          ? `Receiving ${tr.progress}%`
                          : 'Declined'}
                      </span>
                    )}
                  </div>
                  {(tr.status === 'accepted' || tr.status === 'done') && (
                    <div className="h-2 w-full rounded-full bg-[var(--m3-tertiary-container)] overflow-hidden">
                      <div
                        className="h-full bg-[var(--m3-tertiary)] rounded-full transition-all duration-300"
                        style={{ width: `${tr.progress}%` }}
                      />
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        </section>

        <section className="space-y-2.5" aria-labelledby="transfers-peers">
          <div className="flex flex-wrap items-center justify-between gap-2 px-1">
            <h2 id="transfers-peers" className="text-[13px] font-bold text-[var(--rf-ink-muted)]">
              Nearby devices
            </h2>
            <div className="flex items-center gap-1 p-1 bg-[var(--rf-surface-sunken)] rounded-[10px]">
              {(
                [
                  { id: 'off', label: 'Off' },
                  { id: 'trusted', label: 'Trusted' },
                  { id: 'everyone', label: 'Everyone' },
                ] as { id: FerryVisibility; label: string }[]
              ).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => onVisibilityChange(opt.id)}
                  className={`px-3 h-8 rounded-[8px] text-[12px] font-medium cursor-pointer whitespace-nowrap ${
                    visibility === opt.id
                      ? 'bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] shadow-sm'
                      : 'text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)]'
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {queuedFiles.length > 0 && (
            <div className="p-4 rounded-[12px] bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] flex items-center justify-between gap-3">
              <div className="text-[13px] font-medium">
                {queuedFiles.length} item{queuedFiles.length === 1 ? '' : 's'} ready to send. Pick a nearby device below.
              </div>
              <button
                type="button"
                onClick={onClearQueue}
                className="text-[12px] font-bold hover:underline cursor-pointer shrink-0"
              >
                Clear
              </button>
            </div>
          )}

          <div className="rounded-[12px] bg-[var(--rf-surface)] border border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60 overflow-hidden">
            {visiblePeers.length === 0 ? (
              <div className="p-10 text-center">
                <Radio className="w-7 h-7 text-[var(--rf-ink-subtle)] mx-auto mb-2.5" />
                <p className="text-[14px] font-medium">
                  {visibility === 'off' ? 'Ferry discovery is off' : 'Listening for nearby devices'}
                </p>
                <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                  {visibility === 'off'
                    ? 'Switch visibility to Trusted or Everyone to discover peers.'
                    : 'Keep both devices on the same Wi-Fi network.'}
                </p>
              </div>
            ) : (
              visiblePeers.map((peer) => (
                <div key={peer.id} className="px-4 py-3.5 flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <div className="text-[15px] font-medium">{peer.name}</div>
                    <div className="text-[12px] text-[var(--rf-ink-muted)]">
                      {peer.device} · {peer.distanceLabel} · {peer.trusted ? 'Trusted' : 'Unpaired'}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => setSelectedPeer(peer)}
                    className="h-10 px-4 rounded-[12px] bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-bold hover:bg-[var(--rf-accent-pressed)] flex items-center gap-1.5 cursor-pointer shrink-0"
                  >
                    <Send className="w-3.5 h-3.5" />
                    <span>{queuedFiles.length > 0 ? 'Send' : 'Pair'}</span>
                  </button>
                </div>
              ))
            )}
          </div>
        </section>

        {selectedPeer && (
          <div className="p-5 rounded-[16px] bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] space-y-3 shadow-md">
            <div className="flex items-center justify-between">
              <h2 className="text-[15px] font-bold">Confirm PIN for {selectedPeer.name}</h2>
              <button
                type="button"
                onClick={() => setSelectedPeer(null)}
                aria-label="Close PIN dialog"
                className="w-9 h-9 flex items-center justify-center rounded-full hover:bg-[var(--rf-hover)] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <p className="text-[28px] font-mono font-bold tracking-widest tabular-nums text-[var(--rf-accent-text)]">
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
              className="h-10 px-4 rounded-[12px] bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-bold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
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
  nodes,
  settings,
  indexedCount,
  onUpdate,
  onTrimCache,
  onFindBigFiles,
}: {
  nodes: FsNode[];
  settings: AppSettings;
  indexedCount: number;
  onUpdate: (patch: Partial<AppSettings>) => void;
  onTrimCache: () => void;
  onFindBigFiles: () => void;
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
      <div className="max-w-2xl mx-auto px-4 sm:px-8 py-6 space-y-6">
        <h1 className="text-[24px] font-semibold tracking-tight">Settings</h1>

        <section className="space-y-1.5">
          <h2 className="text-[12px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)] px-1">
            Appearance
          </h2>
          <div className="rf-card divide-y divide-[var(--rf-divider)] overflow-hidden">
            <div className="px-4 py-3.5 flex items-center justify-between gap-4">
              <div>
                <div className="text-[14px] font-medium">Dynamic color</div>
                <div className="text-[12px] text-[var(--rf-ink-muted)]">Subtle warm tonal shift across dark surfaces</div>
              </div>
              <Toggle
                checked={Boolean(settings.dynamicColor)}
                label="Dynamic color"
                onChange={(dynamicColor) => onUpdate({ dynamicColor })}
              />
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
                className="h-9 px-3 rounded-[8px] bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] text-[13px]"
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

        <section className="space-y-1.5" aria-labelledby="settings-storage-breakdown">
          <div className="flex items-center justify-between px-1">
            <h2 id="settings-storage-breakdown" className="text-[13px] font-bold text-[var(--rf-ink-muted)]">
              Storage breakdown
            </h2>
            <button
              type="button"
              onClick={onFindBigFiles}
              className="text-[13px] font-medium text-[var(--rf-accent-text)] hover:underline cursor-pointer"
            >
              Find large files
            </button>
          </div>
          <StorageBreakdownChart nodes={nodes} />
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
          RustyFiles · Material 3 design tokens (Orange #FF9800, Purple #9C27B0, Green #00C853) · MIT License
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
    <div className="flex-1 overflow-y-auto pb-24 md:pb-8">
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
