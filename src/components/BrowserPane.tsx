import { useMemo, useRef, useState } from 'react';
import {
  Archive,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  ChevronRight,
  Columns2,
  Copy,
  Edit3,
  Eye,
  FolderInput,
  FolderPlus,
  LayoutGrid,
  List,
  PackagePlus,
  Radio,
  Trash2,
  X,
} from 'lucide-react';
import {
  BENCH_100K_COUNT,
  BENCH_100K_ID,
  countDirectChildren,
  getBreadcrumbs,
  getSyntheticBenchEntry,
  listArchiveSubdir,
  listChildren,
} from '../lib/fsOps';
import type {
  ArchiveEntry,
  Density,
  FsNode,
  PaneState,
  SortDir,
  SortField,
  TabState,
  ViewMode,
} from '../lib/fsTypes';
import { formatBytes, formatShortDate } from '../lib/preview';
import { FileIcon } from './FileIcon';

interface BrowserPaneProps {
  paneId: 'primary' | 'secondary';
  pane: PaneState;
  isActivePane: boolean;
  showDualToggle?: boolean;
  dualPaneEnabled?: boolean;
  tabs?: TabState[];
  activeTabId?: string;
  nodes: FsNode[];
  viewMode: ViewMode;
  density: Density;
  sortField: SortField;
  sortDir: SortDir;
  showHidden: boolean;
  thumbnailsEnabled: boolean;
  onFocusPane: () => void;
  onToggleDualPane?: () => void;
  onSelectTab?: (tabId: string) => void;
  onCloseTab?: (tabId: string) => void;
  onAddTab?: () => void;
  onNavigate: (locationId: string, archiveSubPath?: string) => void;
  onBack: () => void;
  onForward: () => void;
  onToggleView: (mode: ViewMode) => void;
  onSortChange: (field: SortField) => void;
  onSelectionChange: (ids: string[]) => void;
  onOpenPreview: (node: FsNode) => void;
  onNewFolder: () => void;
  onRename: (node: FsNode) => void;
  onBulkRename: (nodes: FsNode[]) => void;
  onCopySelected: (nodes: FsNode[]) => void;
  onMoveSelected: (nodes: FsNode[]) => void;
  onTrashSelected: (nodes: FsNode[]) => void;
  onCompressSelected: (nodes: FsNode[]) => void;
  onSendFerry: (nodes: FsNode[]) => void;
  onExtractArchive: (archive: FsNode) => void;
  onOpenProperties: (node: FsNode) => void;
}

export function BrowserPane({
  paneId,
  pane,
  isActivePane,
  showDualToggle,
  dualPaneEnabled,
  tabs,
  activeTabId,
  nodes,
  viewMode,
  density,
  sortField,
  sortDir,
  showHidden,
  thumbnailsEnabled,
  onFocusPane,
  onToggleDualPane,
  onSelectTab,
  onCloseTab,
  onAddTab,
  onNavigate,
  onBack,
  onForward,
  onToggleView,
  onSortChange,
  onSelectionChange,
  onOpenPreview,
  onNewFolder,
  onRename,
  onBulkRename,
  onCopySelected,
  onMoveSelected,
  onTrashSelected,
  onCompressSelected,
  onSendFerry,
  onExtractArchive,
  onOpenProperties,
}: BrowserPaneProps) {
  const isBench = pane.locationId === BENCH_100K_ID;
  const currentNode = useMemo(
    () => (isBench ? undefined : nodes.find((n) => n.id === pane.locationId)),
    [nodes, pane.locationId, isBench]
  );
  const isInsideArchive = currentNode?.kind === 'archive';
  const breadcrumbs = useMemo(
    () => (isBench ? [] : getBreadcrumbs(nodes, pane.locationId)),
    [nodes, pane.locationId, isBench]
  );
  const archiveParts = useMemo(
    () => (pane.archiveSubPath ? pane.archiveSubPath.split('/').filter(Boolean) : []),
    [pane.archiveSubPath]
  );

  const items = useMemo(
    () =>
      isBench || isInsideArchive
        ? []
        : listChildren(nodes, pane.locationId, { showHidden, sortField, sortDir }),
    [nodes, pane.locationId, showHidden, sortField, sortDir, isBench, isInsideArchive]
  );

  const archiveListing = useMemo(
    () => (isInsideArchive && currentNode ? listArchiveSubdir(currentNode, pane.archiveSubPath) : []),
    [isInsideArchive, currentNode, pane.archiveSubPath]
  );

  const selectedSet = useMemo(() => new Set(pane.selectedIds), [pane.selectedIds]);
  const selectedNodes = useMemo(
    () => items.filter((n) => selectedSet.has(n.id)),
    [items, selectedSet]
  );

  // Virtualized scroll window for 100k synthetic benchmark
  const scrollRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const rowHeight = density === 'compact' ? 44 : 52;
  const viewportHeight = 620;
  const overscan = 8;
  const startIndex = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan);
  const endIndex = Math.min(
    BENCH_100K_COUNT,
    Math.ceil((scrollTop + viewportHeight) / rowHeight) + overscan
  );

  const toggleSelect = (id: string) => {
    const next = new Set(pane.selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    onSelectionChange(Array.from(next));
  };

  const handleOpenArchiveEntry = (
    name: string,
    fullPath: string,
    isDir: boolean,
    entry?: ArchiveEntry
  ) => {
    if (!currentNode) return;
    if (isDir) {
      onNavigate(currentNode.id, fullPath);
      return;
    }
    const virtualFile: FsNode = {
      id: `archive:${currentNode.id}:${fullPath}`,
      name,
      parentId: currentNode.id,
      kind: 'file',
      backend: 'archive',
      size: entry?.size ?? 0,
      modifiedAt: entry?.modifiedAt ?? currentNode.modifiedAt,
      content: entry?.content,
      imageUrl: entry?.imageUrl,
    };
    onOpenPreview(virtualFile);
  };

  const rowPadClass = density === 'compact' ? 'min-h-[44px] py-1.5' : 'min-h-[54px] py-2';
  const canGoBack = pane.historyIndex > 0;
  const canGoForward = pane.historyIndex < pane.history.length - 1;

  return (
    <section
      onClick={onFocusPane}
      aria-label={paneId === 'primary' ? 'Primary file pane' : 'Secondary file pane'}
      className={`flex flex-col min-w-0 flex-1 h-full bg-[var(--rf-bg)] ${
        dualPaneEnabled && isActivePane
          ? 'ring-2 ring-inset ring-[var(--rf-accent)]/40'
          : ''
      }`}
    >
      {/* Tab strip (primary pane) or matching header strip (secondary pane) */}
      {tabs && tabs.length > 0 ? (
        <div className="h-[42px] px-2 flex items-center gap-1 bg-[var(--rf-surface-sunken)] border-b border-[var(--rf-outline)] overflow-x-auto shrink-0">
          {tabs.map((tab) => {
            const active = tab.id === activeTabId;
            return (
              <div
                key={tab.id}
                className={`group flex items-center gap-2 pl-3 pr-1.5 h-[32px] min-w-[120px] max-w-[196px] rounded-t-md text-[13px] transition-colors shrink-0 border-b-2 ${
                  active
                    ? 'bg-[var(--rf-surface)] text-[var(--rf-ink)] font-medium border-[var(--rf-accent)]'
                    : 'text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)] border-transparent'
                }`}
              >
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelectTab?.(tab.id);
                  }}
                  className="flex-1 text-left truncate cursor-pointer"
                >
                  {tab.label}
                </button>
                {tabs.length > 1 && (
                  <button
                    type="button"
                    aria-label={`Close tab ${tab.label}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onCloseTab?.(tab.id);
                    }}
                    className="w-5 h-5 flex items-center justify-center rounded hover:bg-[var(--rf-pressed)] text-[var(--rf-ink-subtle)] cursor-pointer shrink-0"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            );
          })}
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onAddTab?.();
            }}
            aria-label="Open new tab"
            className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)] cursor-pointer shrink-0"
          >
            +
          </button>
        </div>
      ) : (
        <div className="h-[42px] px-3 flex items-center justify-between gap-2 bg-[var(--rf-surface-sunken)] border-b border-[var(--rf-outline)] shrink-0">
          <span className="text-[13px] font-medium text-[var(--rf-ink-muted)]">
            Second pane · {currentNode?.name ?? 'Folder'}
          </span>
          {onToggleDualPane && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onToggleDualPane();
              }}
              aria-label="Close split pane"
              className="w-7 h-7 flex items-center justify-center rounded-md hover:bg-[var(--rf-pressed)] text-[var(--rf-ink-subtle)] cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      )}

      {/* Selection action bar OR standard toolbar */}
      {selectedNodes.length > 0 ? (
        <div className="h-[54px] px-3 sm:px-4 flex items-center justify-between gap-3 bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] border-b border-[var(--rf-outline)] shrink-0 overflow-x-auto">
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => onSelectionChange([])}
              aria-label="Clear selection"
              className="w-9 h-9 flex items-center justify-center rounded-lg hover:bg-[var(--rf-pressed)] cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
            <span className="text-[14px] font-semibold tabular-nums whitespace-nowrap">
              {selectedNodes.length} selected
            </span>
          </div>

          <div className="flex items-center gap-1 shrink-0">
            <button
              type="button"
              onClick={() => onCopySelected(selectedNodes)}
              className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
            >
              <Copy className="w-4 h-4" />
              <span className="hidden sm:inline">Copy</span>
            </button>
            <button
              type="button"
              onClick={() => onMoveSelected(selectedNodes)}
              className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
            >
              <FolderInput className="w-4 h-4" />
              <span className="hidden sm:inline">Move</span>
            </button>
            {selectedNodes.length === 1 ? (
              <button
                type="button"
                onClick={() => onRename(selectedNodes[0])}
                className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
              >
                <Edit3 className="w-4 h-4" />
                <span className="hidden sm:inline">Rename</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => onBulkRename(selectedNodes)}
                className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
              >
                <Edit3 className="w-4 h-4" />
                <span className="hidden sm:inline">Bulk rename</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => onCompressSelected(selectedNodes)}
              className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
            >
              <PackagePlus className="w-4 h-4" />
              <span className="hidden md:inline">Compress</span>
            </button>
            <button
              type="button"
              onClick={() => onSendFerry(selectedNodes)}
              className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-pressed)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
            >
              <Radio className="w-4 h-4" />
              <span className="hidden md:inline">Ferry</span>
            </button>
            <button
              type="button"
              onClick={() => onTrashSelected(selectedNodes)}
              aria-label="Move selected to Trash"
              className="h-9 px-2.5 rounded-lg hover:bg-[var(--rf-danger-subtle)] text-[var(--rf-danger-text)] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
            >
              <Trash2 className="w-4 h-4" />
              <span className="hidden sm:inline">Trash</span>
            </button>
          </div>
        </div>
      ) : (
        <div className="h-[52px] px-3 sm:px-4 flex items-center justify-between gap-2 bg-[var(--rf-surface)] border-b border-[var(--rf-outline)] shrink-0">
          {/* History + Breadcrumbs */}
          <div className="flex items-center gap-1 min-w-0 flex-1">
            <button
              type="button"
              onClick={onBack}
              disabled={!canGoBack}
              aria-label="Navigate back"
              className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] disabled:opacity-35 cursor-pointer disabled:cursor-not-allowed shrink-0"
            >
              <ArrowLeft className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={onForward}
              disabled={!canGoForward}
              aria-label="Navigate forward"
              className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-hover)] disabled:opacity-35 cursor-pointer disabled:cursor-not-allowed shrink-0"
            >
              <ArrowRight className="w-4 h-4" />
            </button>

            <nav aria-label="Breadcrumb" className="flex items-center gap-1 min-w-0 overflow-x-auto pl-1">
              {isBench ? (
                <span className="text-[14px] font-semibold text-[var(--rf-ink)] whitespace-nowrap">
                  100k synthetic benchmark
                </span>
              ) : (
                <>
                  {breadcrumbs.map((crumb, idx) => {
                    const isLast = idx === breadcrumbs.length - 1 && archiveParts.length === 0;
                    return (
                      <div key={crumb.id} className="flex items-center gap-1 shrink-0">
                        {idx > 0 && (
                          <ChevronRight className="w-3.5 h-3.5 text-[var(--rf-ink-subtle)]" />
                        )}
                        <button
                          type="button"
                          onClick={() => onNavigate(crumb.id, '')}
                          className={`px-1.5 py-1 rounded text-[14px] whitespace-nowrap cursor-pointer hover:bg-[var(--rf-hover)] ${
                            isLast
                              ? 'font-semibold text-[var(--rf-ink)]'
                              : 'text-[var(--rf-ink-muted)]'
                          }`}
                        >
                          {crumb.name}
                        </button>
                      </div>
                    );
                  })}
                  {archiveParts.map((part, idx) => {
                    const sub = archiveParts.slice(0, idx + 1).join('/');
                    const isLast = idx === archiveParts.length - 1;
                    return (
                      <div key={sub} className="flex items-center gap-1 shrink-0">
                        <ChevronRight className="w-3.5 h-3.5 text-[var(--rf-ink-subtle)]" />
                        <button
                          type="button"
                          onClick={() => currentNode && onNavigate(currentNode.id, sub)}
                          className={`px-1.5 py-1 rounded text-[14px] whitespace-nowrap cursor-pointer hover:bg-[var(--rf-hover)] ${
                            isLast
                              ? 'font-semibold text-[var(--rf-ink)]'
                              : 'text-[var(--rf-ink-muted)]'
                          }`}
                        >
                          {part}
                        </button>
                      </div>
                    );
                  })}
                </>
              )}
            </nav>
          </div>

          {/* Right actions */}
          <div className="flex items-center gap-1.5 shrink-0">
            {!isBench && !isInsideArchive && (
              <>
                <button
                  type="button"
                  onClick={onNewFolder}
                  aria-label="New folder"
                  className="h-8 px-2.5 rounded-md border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[13px] font-medium text-[var(--rf-ink)] flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
                >
                  <FolderPlus className="w-4 h-4 text-[var(--rf-accent-text)]" />
                  <span className="hidden xl:inline">New folder</span>
                </button>
                <div className="flex items-center bg-[var(--rf-surface-sunken)] rounded-md p-0.5">
                  <button
                    type="button"
                    aria-label="List view"
                    onClick={() => onToggleView('list')}
                    className={`w-7 h-7 flex items-center justify-center rounded cursor-pointer ${
                      viewMode === 'list'
                        ? 'bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] shadow-sm'
                        : 'text-[var(--rf-ink-muted)]'
                    }`}
                  >
                    <List className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    aria-label="Grid view"
                    onClick={() => onToggleView('grid')}
                    className={`w-7 h-7 flex items-center justify-center rounded cursor-pointer ${
                      viewMode === 'grid'
                        ? 'bg-[var(--rf-surface-raised)] text-[var(--rf-ink)] shadow-sm'
                        : 'text-[var(--rf-ink-muted)]'
                    }`}
                  >
                    <LayoutGrid className="w-4 h-4" />
                  </button>
                </div>
              </>
            )}

            {showDualToggle && onToggleDualPane && (
              <button
                type="button"
                onClick={onToggleDualPane}
                aria-label="Toggle dual pane"
                className={`hidden md:flex h-8 px-2 rounded-md items-center gap-1.5 text-[13px] font-medium cursor-pointer whitespace-nowrap ${
                  dualPaneEnabled
                    ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)]'
                    : 'hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)]'
                }`}
              >
                <Columns2 className="w-4 h-4" />
                <span className="hidden xl:inline">Split</span>
              </button>
            )}
          </div>
        </div>
      )}

      {/* Archive banner (WP-5) */}
      {isInsideArchive && currentNode && (
        <div className="px-4 py-2.5 bg-[var(--rf-accent-subtle)]/65 border-b border-[var(--rf-outline)] flex flex-wrap items-center justify-between gap-2 text-[13px] shrink-0">
          <div className="flex items-center gap-2 text-[var(--rf-on-accent-subtle)]">
            <Archive className="w-4 h-4 shrink-0" />
            <span>
              Browsing archive read-only · {currentNode.archiveEntries?.length ?? 0} entries ·{' '}
              {(currentNode.archiveFormat ?? 'zip').toUpperCase()}
            </span>
          </div>
          <button
            type="button"
            onClick={() => onExtractArchive(currentNode)}
            className="h-8 px-3 rounded-md bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[12px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer whitespace-nowrap"
          >
            Extract here
          </button>
        </div>
      )}

      {/* 100k Virtualized Benchmark Folder */}
      {isBench ? (
        <div className="flex-1 flex flex-col min-h-0">
          <div className="px-4 py-2.5 border-b border-[var(--rf-outline)] bg-[var(--rf-surface)] flex flex-wrap items-center justify-between gap-2 text-[13px] text-[var(--rf-ink-muted)]">
            <span>
              Showing {BENCH_100K_COUNT.toLocaleString()} virtual entries · Only{' '}
              <span className="tabular-nums font-medium text-[var(--rf-ink)]">
                {endIndex - startIndex}
              </span>{' '}
              rows mounted in DOM
            </span>
            <span className="font-mono text-[12px] tabular-nums">
              Rows {startIndex.toLocaleString()}–{endIndex.toLocaleString()}
            </span>
          </div>
          <div
            ref={scrollRef}
            onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
            className="flex-1 overflow-y-auto relative"
          >
            <div style={{ height: BENCH_100K_COUNT * rowHeight, position: 'relative' }}>
              {Array.from({ length: endIndex - startIndex }, (_, offset) => {
                const idx = startIndex + offset;
                const entry = getSyntheticBenchEntry(idx);
                return (
                  <div
                    key={entry.id}
                    style={{
                      position: 'absolute',
                      top: idx * rowHeight,
                      left: 0,
                      right: 0,
                      height: rowHeight,
                    }}
                    className="px-4 flex items-center gap-3 border-b border-[var(--rf-outline)]/60 hover:bg-[var(--rf-hover)]"
                  >
                    <FileIcon node={{ kind: entry.kind, name: entry.name }} className="w-[18px] h-[18px] shrink-0" />
                    <span className="flex-1 text-[14px] truncate font-medium">{entry.name}</span>
                    <span className="text-[12px] text-[var(--rf-ink-subtle)] tabular-nums font-mono w-[82px] text-right shrink-0">
                      {entry.kind === 'dir' ? 'Folder' : formatBytes(entry.size)}
                    </span>
                    <span className="hidden sm:inline text-[12px] text-[var(--rf-ink-subtle)] tabular-nums w-[96px] text-right shrink-0">
                      {formatShortDate(entry.modifiedAt)}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      ) : isInsideArchive ? (
        <div className="flex-1 overflow-y-auto">
          {archiveListing.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center p-8 text-center">
              <Archive className="w-8 h-8 text-[var(--rf-ink-subtle)] mb-3" />
              <p className="text-[15px] font-medium">This archive folder is empty</p>
            </div>
          ) : (
            <div className="divide-y divide-[var(--rf-outline)]/60">
              {archiveListing.map((entry) => (
                <button
                  key={entry.fullPath}
                  type="button"
                  onClick={() =>
                    handleOpenArchiveEntry(entry.name, entry.fullPath, entry.isDir, entry.entry)
                  }
                  className={`w-full px-4 ${rowPadClass} flex items-center gap-3 hover:bg-[var(--rf-hover)] text-left cursor-pointer`}
                >
                  <FileIcon
                    node={{ kind: entry.isDir ? 'dir' : 'file', name: entry.name }}
                    className="w-5 h-5 shrink-0"
                  />
                  <div className="flex-1 min-w-0">
                    <div className="text-[14px] font-medium truncate">{entry.name}</div>
                    <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
                      {entry.isDir ? 'Folder inside archive' : `${formatBytes(entry.size)} uncompressed · ${formatBytes(entry.compressedSize)} packed`}
                    </div>
                  </div>
                  <span className="hidden sm:inline text-[12px] text-[var(--rf-ink-subtle)] tabular-nums shrink-0">
                    {formatShortDate(entry.modifiedAt)}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto flex flex-col">
          {/* Column headers (List view) */}
          {viewMode === 'list' && items.length > 0 && (
            <div className="h-[34px] px-4 flex items-center gap-3 border-b border-[var(--rf-outline)] bg-[var(--rf-surface)] text-[12px] font-medium text-[var(--rf-ink-subtle)] shrink-0 sticky top-0 z-10">
              <button
                type="button"
                aria-label="Select all items"
                onClick={() =>
                  onSelectionChange(
                    selectedNodes.length === items.length ? [] : items.map((i) => i.id)
                  )
                }
                className={`w-4 h-4 rounded border flex items-center justify-center cursor-pointer shrink-0 ${
                  selectedNodes.length === items.length && items.length > 0
                    ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                    : 'border-[var(--rf-outline-strong)]'
                }`}
              >
                {selectedNodes.length === items.length && items.length > 0 && (
                  <Check className="w-3 h-3" strokeWidth={2.5} />
                )}
              </button>
              {(
                [
                  { id: 'name', label: 'Name', cls: 'flex-1 justify-start' },
                  { id: 'size', label: 'Size', cls: 'w-[84px] justify-end' },
                  { id: 'modifiedAt', label: 'Modified', cls: 'hidden sm:flex w-[104px] justify-end' },
                ] as { id: SortField; label: string; cls: string }[]
              ).map((col) => (
                <button
                  key={col.id}
                  type="button"
                  onClick={() => onSortChange(col.id)}
                  className={`flex items-center gap-1 hover:text-[var(--rf-ink)] cursor-pointer whitespace-nowrap ${col.cls}`}
                >
                  <span>{col.label}</span>
                  {sortField === col.id &&
                    (sortDir === 'asc' ? (
                      <ArrowUp className="w-3 h-3" />
                    ) : (
                      <ArrowDown className="w-3 h-3" />
                    ))}
                </button>
              ))}
              <span className="w-[68px] shrink-0" aria-hidden="true" />
            </div>
          )}

          {items.length === 0 ? (
            <div className="flex-1 flex flex-col items-center justify-center p-10 text-center">
              <p className="text-[15px] font-medium text-[var(--rf-ink)]">This folder is empty</p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                Create a folder or move items here to get started.
              </p>
              <button
                type="button"
                onClick={onNewFolder}
                className="mt-4 h-9 px-4 rounded-lg bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
              >
                New folder
              </button>
            </div>
          ) : viewMode === 'list' ? (
            <div className="divide-y divide-[var(--rf-outline)]/60">
              {items.map((node) => {
                const selected = selectedSet.has(node.id);
                const childCount =
                  node.kind === 'dir' ? countDirectChildren(nodes, node.id, showHidden) : 0;
                return (
                  <div
                    key={node.id}
                    className={`group relative px-4 ${rowPadClass} flex items-center gap-3 transition-colors ${
                      selected
                        ? 'bg-[var(--rf-selection-fill)]'
                        : 'hover:bg-[var(--rf-hover)]'
                    }`}
                  >
                    {selected && (
                      <span
                        aria-hidden="true"
                        className="absolute inset-y-0 left-0 w-[3px] bg-[var(--rf-selection-bar)]"
                      />
                    )}
                    <button
                      type="button"
                      aria-label={`Select ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleSelect(node.id);
                      }}
                      className={`w-4 h-4 rounded border flex items-center justify-center cursor-pointer shrink-0 ${
                        selected
                          ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                          : 'border-[var(--rf-outline-strong)] opacity-70 group-hover:opacity-100'
                      }`}
                    >
                      {selected && <Check className="w-3 h-3" strokeWidth={2.5} />}
                    </button>

                    <button
                      type="button"
                      onClick={() => {
                        if (node.kind === 'dir' || node.kind === 'archive') {
                          onNavigate(node.id, '');
                        } else {
                          onOpenPreview(node);
                        }
                      }}
                      className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                    >
                      {thumbnailsEnabled && node.imageUrl ? (
                        <img
                          src={node.imageUrl}
                          alt={node.name}
                          referrerPolicy="no-referrer"
                          className="w-9 h-9 rounded object-cover shrink-0 bg-[var(--rf-surface-sunken)]"
                        />
                      ) : (
                        <FileIcon node={node} className="w-5 h-5 shrink-0" />
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="text-[14px] font-medium text-[var(--rf-ink)] truncate">
                          {node.name}
                        </div>
                        <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                          {node.kind === 'dir'
                            ? `${childCount} item${childCount === 1 ? '' : 's'}`
                            : node.kind === 'archive'
                            ? `${(node.archiveFormat ?? 'zip').toUpperCase()} · ${node.archiveEntries?.length ?? 0} entries`
                            : node.mime ?? 'File'}
                        </div>
                      </div>
                    </button>

                    <span className="w-[84px] text-right text-[12px] text-[var(--rf-ink-muted)] font-mono tabular-nums shrink-0">
                      {node.kind === 'dir' ? '—' : formatBytes(node.size)}
                    </span>
                    <span className="hidden sm:inline w-[104px] text-right text-[12px] text-[var(--rf-ink-subtle)] tabular-nums shrink-0">
                      {formatShortDate(node.modifiedAt)}
                    </span>
                    <div className="w-[68px] flex items-center justify-end gap-0.5 shrink-0">
                      <button
                        type="button"
                        aria-label={`Preview ${node.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenPreview(node);
                        }}
                        className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-pressed)] text-[var(--rf-ink-muted)] opacity-0 group-hover:opacity-100 focus:opacity-100 cursor-pointer"
                      >
                        <Eye className="w-4 h-4" />
                      </button>
                      <button
                        type="button"
                        aria-label={`Properties for ${node.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenProperties(node);
                        }}
                        className="w-8 h-8 flex items-center justify-center rounded-md hover:bg-[var(--rf-pressed)] text-[var(--rf-ink-muted)] opacity-0 group-hover:opacity-100 focus:opacity-100 cursor-pointer"
                      >
                        <Edit3 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="p-4 grid grid-cols-[repeat(auto-fill,minmax(176px,1fr))] gap-3">
              {items.map((node) => {
                const selected = selectedSet.has(node.id);
                return (
                  <div
                    key={node.id}
                    className={`group relative rounded-lg overflow-hidden border transition-colors ${
                      selected
                        ? 'border-[var(--rf-accent)] bg-[var(--rf-selection-fill)]'
                        : 'border-[var(--rf-outline)] bg-[var(--rf-surface)] hover:border-[var(--rf-outline-strong)]'
                    }`}
                  >
                    <button
                      type="button"
                      aria-label={`Select ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleSelect(node.id);
                      }}
                      className={`absolute top-2 right-2 z-10 w-6 h-6 rounded-full border flex items-center justify-center cursor-pointer transition-opacity ${
                        selected
                          ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)] opacity-100'
                          : 'bg-[var(--rf-surface-raised)]/90 border-[var(--rf-outline-strong)] opacity-0 group-hover:opacity-100 focus:opacity-100'
                      }`}
                    >
                      {selected && <Check className="w-3.5 h-3.5" strokeWidth={2.5} />}
                    </button>

                    <button
                      type="button"
                      onClick={() => {
                        if (node.kind === 'dir' || node.kind === 'archive') {
                          onNavigate(node.id, '');
                        } else {
                          onOpenPreview(node);
                        }
                      }}
                      className="w-full text-left cursor-pointer"
                    >
                      <div className="aspect-[4/3] w-full bg-[var(--rf-surface-sunken)] flex items-center justify-center overflow-hidden">
                        {thumbnailsEnabled && node.imageUrl ? (
                          <img
                            src={node.imageUrl}
                            alt={node.name}
                            referrerPolicy="no-referrer"
                            className="w-full h-full object-cover"
                          />
                        ) : (
                          <FileIcon node={node} className="w-9 h-9" />
                        )}
                      </div>
                      <div className="p-2.5">
                        <div className="text-[13px] font-medium truncate text-[var(--rf-ink)]">
                          {node.name}
                        </div>
                        <div className="text-[12px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
                          {node.kind === 'dir'
                            ? 'Folder'
                            : node.kind === 'archive'
                            ? `${(node.archiveFormat ?? 'zip').toUpperCase()} · ${formatBytes(node.size)}`
                            : formatBytes(node.size)}
                        </div>
                      </div>
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {/* Subtle footer summary */}
          <div className="mt-auto px-4 py-2 border-t border-[var(--rf-outline)] bg-[var(--rf-surface)] text-[12px] text-[var(--rf-ink-subtle)] flex items-center justify-between tabular-nums shrink-0">
            <span>
              {items.length} item{items.length === 1 ? '' : 's'}
            </span>
            <span>
              Sort: {sortField === 'modifiedAt' ? 'Modified' : sortField[0].toUpperCase() + sortField.slice(1)} ({sortDir})
            </span>
          </div>
        </div>
      )}
    </section>
  );
}
