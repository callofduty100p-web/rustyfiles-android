import { useMemo, useState } from 'react';
import {
  Archive,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  Columns2,
  Copy,
  Edit3,
  FolderInput,
  FolderPlus,
  LayoutGrid,
  List,
  MoreVertical,
  PackagePlus,
  Send,
  Trash2,
  X,
} from 'lucide-react';
import { formatShortDateDayMonth, getSlashPath } from '../lib/fileChips';
import {
  countDirectChildren,
  getBreadcrumbs,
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
import { formatBytes } from '../lib/preview';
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
  inspectedNodeId?: string | null;
  onFocusPane: () => void;
  onToggleDualPane?: () => void;
  onSelectTab?: (tabId: string) => void;
  onCloseTab?: (tabId: string) => void;
  onAddTab?: () => void;
  onNavigate: (locationId: string, archiveSubPath?: string) => void;
  onInspectNode?: (node: FsNode | null) => void;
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
  onCopyPath: (path: string) => void;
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
  inspectedNodeId,
  onFocusPane,
  onToggleDualPane,
  onSelectTab,
  onCloseTab,
  onAddTab,
  onNavigate,
  onInspectNode,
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
  onCopyPath,
}: BrowserPaneProps) {
  const [menuOpen, setMenuOpen] = useState(false);

  const currentNode = useMemo(
    () => nodes.find((n) => n.id === pane.locationId),
    [nodes, pane.locationId]
  );
  const isInsideArchive = currentNode?.kind === 'archive';
  const breadcrumbs = useMemo(
    () => getBreadcrumbs(nodes, pane.locationId),
    [nodes, pane.locationId]
  );
  const archiveParts = useMemo(
    () => (pane.archiveSubPath ? pane.archiveSubPath.split('/').filter(Boolean) : []),
    [pane.archiveSubPath]
  );

  const fullPathLabel = useMemo(() => {
    const base = getSlashPath(nodes, pane.locationId);
    if (archiveParts.length === 0) return base;
    return `${base === '/' ? '' : base}/${archiveParts.join('/')}`;
  }, [nodes, pane.locationId, archiveParts]);

  const items = useMemo(
    () =>
      isInsideArchive
        ? []
        : listChildren(nodes, pane.locationId, { showHidden, sortField, sortDir }),
    [nodes, pane.locationId, showHidden, sortField, sortDir, isInsideArchive]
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
  const selectedTotalBytes = useMemo(
    () => selectedNodes.reduce((sum, n) => sum + (n.kind === 'dir' ? 0 : n.size), 0),
    [selectedNodes]
  );

  const toggleSelect = (id: string) => {
    const next = new Set(pane.selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    onSelectionChange(Array.from(next));
    const target = items.find((item) => item.id === id);
    if (target) onInspectNode?.(target);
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

  const hasSelection = selectedNodes.length > 0;
  const allSelected = items.length > 0 && selectedNodes.length === items.length;
  const canGoBack = pane.historyIndex > 0;
  const canGoForward = pane.historyIndex < pane.history.length - 1;
  const tabletRowCls = density === 'compact' ? 'h-[38px]' : 'h-[42px]';
  const currentTitle = currentNode?.name === 'Internal storage' ? 'Internal' : currentNode?.name ?? 'Files';

  const breadcrumbNodes = (
    <div className="flex items-center gap-1 min-w-0 overflow-x-auto text-[13px]">
      {breadcrumbs.map((crumb, idx) => {
        const isLast = idx === breadcrumbs.length - 1 && archiveParts.length === 0;
        const label = crumb.id === 'root:internal' ? 'Internal' : crumb.name;
        return (
          <div key={crumb.id} className="flex items-center gap-1 shrink-0">
            {idx > 0 && <span className="text-[var(--rf-ink-subtle)] px-0.5">/</span>}
            <button
              type="button"
              onClick={() => onNavigate(crumb.id, '')}
              className={`rounded px-1 py-0.5 whitespace-nowrap cursor-pointer hover:bg-[var(--rf-hover)] ${
                isLast
                  ? 'font-semibold text-[var(--rf-ink)]'
                  : 'text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)]'
              }`}
            >
              {label}
            </button>
          </div>
        );
      })}
      {archiveParts.map((part, idx) => {
        const sub = archiveParts.slice(0, idx + 1).join('/');
        const isLast = idx === archiveParts.length - 1;
        return (
          <div key={sub} className="flex items-center gap-1 shrink-0">
            <span className="text-[var(--rf-ink-subtle)] px-0.5">/</span>
            <button
              type="button"
              onClick={() => currentNode && onNavigate(currentNode.id, sub)}
              className={`rounded px-1 py-0.5 whitespace-nowrap cursor-pointer hover:bg-[var(--rf-hover)] ${
                isLast
                  ? 'font-semibold text-[var(--rf-ink)]'
                  : 'text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)]'
              }`}
            >
              {part}
            </button>
          </div>
        );
      })}
    </div>
  );

  const sortArrow = sortDir === 'asc' ? <ArrowUp className="w-3.5 h-3.5" /> : <ArrowDown className="w-3.5 h-3.5" />;

  return (
    <section
      onClick={() => {
        onFocusPane();
        if (menuOpen) setMenuOpen(false);
      }}
      aria-label={paneId === 'primary' ? 'Primary file pane' : 'Secondary file pane'}
      className={`flex flex-col min-w-0 flex-1 h-full bg-[var(--rf-surface)] ${
        dualPaneEnabled && isActivePane ? 'ring-1 ring-inset ring-[var(--rf-accent)]/50' : ''
      }`}
    >
      {/* 1. PHONE: Selection top bar (accent-soft) OR normal Browse header */}
      <div className="md:hidden shrink-0">
        {hasSelection ? (
          <div className="h-[60px] px-2 flex items-center justify-between gap-2 bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] border-b border-[var(--rf-outline)]">
            <div className="flex items-center gap-2 min-w-0">
              <button
                type="button"
                onClick={() => onSelectionChange([])}
                aria-label="Clear selection"
                className="w-11 h-11 flex items-center justify-center rounded-full hover:bg-[var(--rf-pressed)] cursor-pointer shrink-0"
              >
                <X className="w-5 h-5" />
              </button>
              <div className="min-w-0">
                <div className="text-[16px] font-semibold leading-tight tabular-nums">
                  {selectedNodes.length} selected
                </div>
                <div className="text-[12px] opacity-85 leading-tight tabular-nums">
                  {formatBytes(selectedTotalBytes)} total
                </div>
              </div>
            </div>

            <div className="flex items-center gap-1 shrink-0 relative">
              <button
                type="button"
                onClick={() => onSelectionChange(allSelected ? [] : items.map((i) => i.id))}
                className="h-10 px-2.5 rounded-[8px] text-[13px] font-semibold text-[var(--rf-accent-text)] hover:bg-[var(--rf-pressed)] cursor-pointer whitespace-nowrap"
              >
                {allSelected ? 'None' : 'Select all'}
              </button>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  setMenuOpen((o) => !o);
                }}
                aria-label="Selection options"
                className="w-10 h-10 flex items-center justify-center rounded-full hover:bg-[var(--rf-pressed)] cursor-pointer"
              >
                <MoreVertical className="w-5 h-5" />
              </button>
              {menuOpen && (
                <div
                  onClick={(e) => e.stopPropagation()}
                  className="absolute right-0 top-11 z-40 w-44 rounded-[10px] bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] shadow-xl py-1 text-[13px] text-[var(--rf-ink)]"
                >
                  {selectedNodes.length === 1 && (
                    <button
                      type="button"
                      onClick={() => {
                        setMenuOpen(false);
                        onRename(selectedNodes[0]);
                      }}
                      className="w-full h-10 px-3.5 text-left hover:bg-[var(--rf-hover)] cursor-pointer"
                    >
                      Rename
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setMenuOpen(false);
                      onBulkRename(selectedNodes);
                    }}
                    className="w-full h-10 px-3.5 text-left hover:bg-[var(--rf-hover)] cursor-pointer"
                  >
                    Bulk rename
                  </button>
                  {selectedNodes.length === 1 && (
                    <button
                      type="button"
                      onClick={() => {
                        setMenuOpen(false);
                        onOpenProperties(selectedNodes[0]);
                      }}
                      className="w-full h-10 px-3.5 text-left hover:bg-[var(--rf-hover)] cursor-pointer"
                    >
                      Properties
                    </button>
                  )}
                </div>
              )}
            </div>
          </div>
        ) : (
          <div className="h-[54px] px-2 flex items-center justify-between gap-2 bg-[var(--rf-surface)] border-b border-[var(--rf-divider)]">
            <div className="flex items-center gap-1 min-w-0">
              <button
                type="button"
                onClick={onBack}
                disabled={!canGoBack}
                aria-label="Navigate back"
                className="w-10 h-10 flex items-center justify-center rounded-full hover:bg-[var(--rf-hover)] disabled:opacity-35 cursor-pointer disabled:cursor-not-allowed shrink-0"
              >
                <ArrowLeft className="w-5 h-5" />
              </button>
              <span className="text-[17px] font-semibold truncate">{currentTitle}</span>
            </div>
            <div className="flex items-center shrink-0 relative">
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  setMenuOpen((o) => !o);
                }}
                aria-label="Browse options"
                className="w-10 h-10 flex items-center justify-center rounded-full hover:bg-[var(--rf-hover)] cursor-pointer"
              >
                <MoreVertical className="w-5 h-5" />
              </button>
              {menuOpen && (
                <div
                  onClick={(e) => e.stopPropagation()}
                  className="absolute right-0 top-11 z-40 w-48 rounded-[10px] bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] shadow-xl py-1 text-[13px] text-[var(--rf-ink)]"
                >
                  {!isInsideArchive && (
                    <button
                      type="button"
                      onClick={() => {
                        setMenuOpen(false);
                        onNewFolder();
                      }}
                      className="w-full h-10 px-3.5 text-left flex items-center gap-2.5 hover:bg-[var(--rf-hover)] cursor-pointer"
                    >
                      <FolderPlus className="w-4 h-4 text-[var(--rf-accent-text)]" />
                      <span>New folder</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setMenuOpen(false);
                      onSelectionChange(items.map((i) => i.id));
                    }}
                    className="w-full h-10 px-3.5 text-left hover:bg-[var(--rf-hover)] cursor-pointer"
                  >
                    Select all
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setMenuOpen(false);
                      onCopyPath(fullPathLabel);
                    }}
                    className="w-full h-10 px-3.5 text-left hover:bg-[var(--rf-hover)] cursor-pointer"
                  >
                    Copy path
                  </button>
                </div>
              )}
            </div>
          </div>
        )}

        {/* Phone breadcrumb row + Copy path */}
        <div className="h-[44px] px-3.5 flex items-center justify-between gap-2 bg-[var(--rf-surface)] border-b border-[var(--rf-divider)]">
          <div className="min-w-0 flex-1">{breadcrumbNodes}</div>
          <button
            type="button"
            onClick={() => onCopyPath(fullPathLabel)}
            className="h-8 px-2 rounded-[8px] flex items-center gap-1.5 text-[13px] font-medium text-[var(--rf-accent-text)] hover:bg-[var(--rf-hover)] cursor-pointer shrink-0 whitespace-nowrap"
          >
            <Copy className="w-4 h-4" />
            <span>Copy path</span>
          </button>
        </div>

        {/* Phone sort row + grid toggle */}
        {!isInsideArchive && (
          <div className="h-[40px] px-3.5 flex items-center justify-between bg-[var(--rf-surface)] border-b border-[var(--rf-divider)]">
            <button
              type="button"
              onClick={() => onSortChange(sortField)}
              className="flex items-center gap-1 text-[13px] font-medium text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)] cursor-pointer"
            >
              <span>
                {sortField === 'modifiedAt'
                  ? 'Modified'
                  : sortField[0].toUpperCase() + sortField.slice(1)}
              </span>
              {sortArrow}
            </button>
            <button
              type="button"
              aria-label={viewMode === 'list' ? 'Switch to grid view' : 'Switch to list view'}
              onClick={() => onToggleView(viewMode === 'list' ? 'grid' : 'list')}
              className="w-9 h-9 flex items-center justify-center rounded-[8px] text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)] cursor-pointer"
            >
              {viewMode === 'list' ? <LayoutGrid className="w-4 h-4" /> : <List className="w-4 h-4" />}
            </button>
          </div>
        )}
      </div>

      {/* 2. TABLET / DESKTOP: Tab strip + compact toolbar (matches Image 3) */}
      <div className="hidden md:block shrink-0">
        {tabs && tabs.length > 0 ? (
          <div className="h-[42px] px-2 flex items-end gap-1 bg-[var(--rf-bg)] border-b border-[var(--rf-outline)] overflow-x-auto">
            {tabs.map((tab) => {
              const active = tab.id === activeTabId;
              return (
                <div
                  key={tab.id}
                  className={`flex items-center gap-2 pl-3 pr-1.5 h-[34px] min-w-[116px] max-w-[180px] rounded-t-[8px] text-[13px] transition-colors shrink-0 border ${
                    active
                      ? 'bg-[var(--rf-surface)] text-[var(--rf-ink)] font-semibold border-[var(--rf-outline)] border-b-[var(--rf-surface)] -mb-px'
                      : 'bg-transparent text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)] border-transparent'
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
              className="w-8 h-[34px] flex items-center justify-center rounded-t-[8px] hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)] text-[16px] cursor-pointer shrink-0"
            >
              +
            </button>
          </div>
        ) : (
          <div className="h-[42px] px-3 flex items-center justify-between gap-2 bg-[var(--rf-bg)] border-b border-[var(--rf-outline)]">
            <span className="text-[13px] font-medium text-[var(--rf-ink-muted)]">
              Split pane · {currentNode?.name ?? 'Folder'}
            </span>
            {onToggleDualPane && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleDualPane();
                }}
                aria-label="Close split pane"
                className="w-7 h-7 flex items-center justify-center rounded-[6px] hover:bg-[var(--rf-pressed)] text-[var(--rf-ink-subtle)] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            )}
          </div>
        )}

        {/* Contextual selection bar on tablet/desktop OR standard toolbar */}
        {hasSelection ? (
          <div className="h-[48px] px-3 flex items-center justify-between gap-2 bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] border-b border-[var(--rf-outline)] overflow-x-auto">
            <div className="flex items-center gap-2 shrink-0">
              <button
                type="button"
                onClick={() => onSelectionChange([])}
                aria-label="Clear selection"
                className="w-8 h-8 flex items-center justify-center rounded-[8px] hover:bg-[var(--rf-pressed)] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
              <span className="text-[13px] font-semibold tabular-nums whitespace-nowrap">
                {selectedNodes.length} selected · {formatBytes(selectedTotalBytes)}
              </span>
            </div>
            <div className="flex items-center gap-1 shrink-0">
              <button
                type="button"
                onClick={() => onCopySelected(selectedNodes)}
                className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <Copy className="w-3.5 h-3.5" /> Copy
              </button>
              <button
                type="button"
                onClick={() => onMoveSelected(selectedNodes)}
                className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <FolderInput className="w-3.5 h-3.5" /> Move
              </button>
              {selectedNodes.length === 1 ? (
                <button
                  type="button"
                  onClick={() => onRename(selectedNodes[0])}
                  className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <Edit3 className="w-3.5 h-3.5" /> Rename
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => onBulkRename(selectedNodes)}
                  className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <Edit3 className="w-3.5 h-3.5" /> Bulk rename
                </button>
              )}
              <button
                type="button"
                onClick={() => onCompressSelected(selectedNodes)}
                className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <PackagePlus className="w-3.5 h-3.5" /> Compress
              </button>
              <button
                type="button"
                onClick={() => onSendFerry(selectedNodes)}
                className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-pressed)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <Send className="w-3.5 h-3.5" /> Send
              </button>
              <button
                type="button"
                onClick={() => onTrashSelected(selectedNodes)}
                className="h-8 px-2.5 rounded-[8px] hover:bg-[var(--rf-danger-subtle)] text-[var(--rf-danger-text)] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <Trash2 className="w-3.5 h-3.5" /> Trash
              </button>
            </div>
          </div>
        ) : (
          <div className="h-[48px] px-3 flex items-center justify-between gap-2 bg-[var(--rf-surface)] border-b border-[var(--rf-divider)]">
            <div className="flex items-center gap-1 min-w-0 flex-1">
              <button
                type="button"
                onClick={onBack}
                disabled={!canGoBack}
                aria-label="Navigate back"
                className="w-8 h-8 flex items-center justify-center rounded-[8px] hover:bg-[var(--rf-hover)] disabled:opacity-35 cursor-pointer disabled:cursor-not-allowed shrink-0"
              >
                <ArrowLeft className="w-4 h-4" />
              </button>
              <button
                type="button"
                onClick={onForward}
                disabled={!canGoForward}
                aria-label="Navigate forward"
                className="w-8 h-8 flex items-center justify-center rounded-[8px] hover:bg-[var(--rf-hover)] disabled:opacity-35 cursor-pointer disabled:cursor-not-allowed shrink-0"
              >
                <ArrowRight className="w-4 h-4" />
              </button>
              <div className="min-w-0 pl-1">{breadcrumbNodes}</div>
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => onCopyPath(fullPathLabel)}
                className="h-8 px-2.5 rounded-[8px] border border-[var(--rf-outline)] hover:bg-[var(--rf-hover)] text-[12px] font-medium text-[var(--rf-ink)] flex items-center gap-1.5 cursor-pointer whitespace-nowrap"
              >
                <Copy className="w-3.5 h-3.5 text-[var(--rf-ink-muted)]" />
                <span>Copy path</span>
              </button>

              {!isInsideArchive && (
                <button
                  type="button"
                  onClick={onNewFolder}
                  aria-label="New folder"
                  className="w-8 h-8 flex items-center justify-center rounded-[8px] hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)] cursor-pointer"
                >
                  <FolderPlus className="w-4 h-4" />
                </button>
              )}

              {showDualToggle && onToggleDualPane && (
                <button
                  type="button"
                  onClick={onToggleDualPane}
                  aria-label="Toggle dual pane"
                  className={`w-8 h-8 flex items-center justify-center rounded-[8px] cursor-pointer ${
                    dualPaneEnabled
                      ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)]'
                      : 'text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)]'
                  }`}
                >
                  <Columns2 className="w-4 h-4" />
                </button>
              )}

              {!isInsideArchive && (
                <button
                  type="button"
                  aria-label={viewMode === 'list' ? 'Switch to grid view' : 'Switch to list view'}
                  onClick={() => onToggleView(viewMode === 'list' ? 'grid' : 'list')}
                  className="w-8 h-8 flex items-center justify-center rounded-[8px] text-[var(--rf-ink-muted)] hover:bg-[var(--rf-hover)] cursor-pointer"
                >
                  {viewMode === 'list' ? <LayoutGrid className="w-4 h-4" /> : <List className="w-4 h-4" />}
                </button>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Archive info banner */}
      {isInsideArchive && currentNode && (
        <div className="px-4 py-2.5 bg-[var(--rf-accent-subtle)]/70 border-b border-[var(--rf-outline)] flex flex-wrap items-center justify-between gap-2 text-[13px] shrink-0">
          <div className="flex items-center gap-2 text-[var(--rf-on-accent-subtle)]">
            <Archive className="w-4 h-4 shrink-0" />
            <span>
              Archive preview · {currentNode.archiveEntries?.length ?? 0} entries ·{' '}
              {(currentNode.archiveFormat ?? 'zip').toUpperCase()}
            </span>
          </div>
          <button
            type="button"
            onClick={() => onExtractArchive(currentNode)}
            className="h-8 px-3 rounded-[8px] bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[12px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer whitespace-nowrap"
          >
            Extract here
          </button>
        </div>
      )}

      {/* Listing body */}
      {isInsideArchive ? (
        <div className="flex-1 overflow-y-auto divide-y divide-[var(--rf-divider)]">
          {archiveListing.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center p-8 text-center">
              <Archive className="w-7 h-7 text-[var(--rf-ink-subtle)] mb-2" />
              <p className="text-[14px] font-medium">This archive folder is empty</p>
            </div>
          ) : (
            archiveListing.map((entry) => (
              <button
                key={entry.fullPath}
                type="button"
                onClick={() =>
                  handleOpenArchiveEntry(entry.name, entry.fullPath, entry.isDir, entry.entry)
                }
                className="w-full px-4 min-h-[52px] py-2 flex items-center gap-3 hover:bg-[var(--rf-hover)] text-left cursor-pointer"
              >
                <FileIcon node={{ kind: entry.isDir ? 'dir' : 'file', name: entry.name }} size="sm" />
                <div className="flex-1 min-w-0">
                  <div className="text-[14px] font-medium truncate">{entry.name}</div>
                  <div className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums">
                    {entry.isDir
                      ? 'Folder inside archive'
                      : `${formatBytes(entry.size)} · ${formatBytes(entry.compressedSize)} packed`}
                  </div>
                </div>
                <span className="hidden sm:inline text-[12px] text-[var(--rf-ink-muted)] tabular-nums shrink-0">
                  {formatShortDateDayMonth(entry.modifiedAt)}
                </span>
              </button>
            ))
          )}
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto flex flex-col">
          {/* Tablet/Desktop table header */}
          {viewMode === 'list' && items.length > 0 && (
            <div className="hidden md:grid grid-cols-[24px_1fr_92px_88px] items-center gap-2.5 h-[34px] px-3.5 border-b border-[var(--rf-divider)] bg-[var(--rf-surface)] text-[12px] font-medium text-[var(--rf-ink-muted)] shrink-0 sticky top-0 z-10">
              <button
                type="button"
                aria-label="Select all items"
                onClick={() =>
                  onSelectionChange(allSelected ? [] : items.map((i) => i.id))
                }
                className={`w-4 h-4 rounded-[4px] border flex items-center justify-center cursor-pointer ${
                  allSelected
                    ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                    : 'border-[var(--rf-outline-strong)]'
                }`}
              >
                {allSelected && <Check className="w-3 h-3" strokeWidth={2.5} />}
              </button>
              {(
                [
                  { id: 'name', label: 'Name', cls: 'justify-start' },
                  { id: 'modifiedAt', label: 'Modified', cls: 'justify-start' },
                  { id: 'size', label: 'Size', cls: 'justify-start' },
                ] as { id: SortField; label: string; cls: string }[]
              ).map((col) => (
                <button
                  key={col.id}
                  type="button"
                  onClick={() => onSortChange(col.id)}
                  className={`flex items-center gap-1 hover:text-[var(--rf-ink)] cursor-pointer whitespace-nowrap ${col.cls}`}
                >
                  <span>{col.label}</span>
                  {sortField === col.id && sortArrow}
                </button>
              ))}
            </div>
          )}

          {items.length === 0 ? (
            <div className="flex-1 flex flex-col items-center justify-center p-10 text-center">
              <p className="text-[15px] font-medium">This folder is empty</p>
              <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
                Create a folder or move items here to get started.
              </p>
              <button
                type="button"
                onClick={onNewFolder}
                className="mt-4 h-9 px-4 rounded-[8px] bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[13px] font-semibold hover:bg-[var(--rf-accent-pressed)] cursor-pointer"
              >
                New folder
              </button>
            </div>
          ) : viewMode === 'list' ? (
            <div className="divide-y divide-[var(--rf-divider)]">
              {items.map((node) => {
                const selected = selectedSet.has(node.id);
                const inspected = inspectedNodeId === node.id;
                const childCount =
                  node.kind === 'dir' ? countDirectChildren(nodes, node.id, showHidden) : 0;
                const highlighted = selected || inspected;

                return (
                  <div key={node.id}>
                    {/* Phone row (56px, checkbox + chip/folder + name + meta) */}
                    <div
                      className={`md:hidden min-h-[56px] px-3.5 py-2 flex items-center gap-3 transition-colors ${
                        selected ? 'bg-[var(--rf-selection-fill)]' : 'hover:bg-[var(--rf-hover)]'
                      }`}
                    >
                      <button
                        type="button"
                        aria-label={`Select ${node.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          toggleSelect(node.id);
                        }}
                        className={`w-5 h-5 rounded-[4px] border flex items-center justify-center cursor-pointer shrink-0 ${
                          selected
                            ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                            : 'border-[var(--rf-outline-strong)] bg-[var(--rf-surface)]'
                        }`}
                      >
                        {selected && <Check className="w-3.5 h-3.5" strokeWidth={2.5} />}
                      </button>

                      <button
                        type="button"
                        onClick={() => {
                          if (hasSelection) {
                            toggleSelect(node.id);
                            return;
                          }
                          if (node.kind === 'dir' || node.kind === 'archive') {
                            onNavigate(node.id, '');
                          } else {
                            onOpenPreview(node);
                          }
                        }}
                        className="flex-1 min-w-0 flex items-center gap-3 text-left cursor-pointer"
                      >
                        <FileIcon node={node} size="md" className="w-6 h-6" />
                        <div className="min-w-0 flex-1">
                          <div className="text-[14px] font-medium text-[var(--rf-ink)] truncate">
                            {node.name}
                          </div>
                          <div className="text-[12px] text-[var(--rf-ink-muted)] truncate tabular-nums">
                            {node.kind === 'dir'
                              ? `${childCount} item${childCount === 1 ? '' : 's'}`
                              : `${formatBytes(node.size)} · ${formatShortDateDayMonth(node.modifiedAt)}`}
                          </div>
                        </div>
                      </button>
                    </div>

                    {/* Tablet / Desktop compact 40px table row */}
                    <div
                      className={`hidden md:grid grid-cols-[24px_1fr_92px_88px] items-center gap-2.5 ${tabletRowCls} px-3.5 transition-colors cursor-pointer ${
                        highlighted ? 'bg-[var(--rf-selection-fill)]' : 'hover:bg-[var(--rf-hover)]'
                      }`}
                      onClick={() => {
                        if (node.kind === 'dir' || node.kind === 'archive') {
                          onNavigate(node.id, '');
                        } else {
                          onInspectNode?.(node);
                        }
                      }}
                      onDoubleClick={() => {
                        if (node.kind !== 'dir' && node.kind !== 'archive') {
                          onOpenPreview(node);
                        }
                      }}
                    >
                      <button
                        type="button"
                        aria-label={`Select ${node.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          toggleSelect(node.id);
                        }}
                        className={`w-4 h-4 rounded-[4px] border flex items-center justify-center cursor-pointer ${
                          selected
                            ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                            : 'border-[var(--rf-outline-strong)] opacity-65 hover:opacity-100'
                        }`}
                      >
                        {selected && <Check className="w-3 h-3" strokeWidth={2.5} />}
                      </button>

                      <div className="min-w-0 flex items-center gap-2.5">
                        <FileIcon node={node} size="sm" className="w-[18px] h-[18px]" />
                        <span className="text-[13px] font-medium text-[var(--rf-ink)] truncate">
                          {node.name}
                        </span>
                      </div>

                      <span className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums whitespace-nowrap">
                        {formatShortDateDayMonth(node.modifiedAt)}
                      </span>

                      <span className="text-[12px] text-[var(--rf-ink-muted)] tabular-nums whitespace-nowrap">
                        {node.kind === 'dir'
                          ? `${childCount} item${childCount === 1 ? '' : 's'}`
                          : formatBytes(node.size)}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="p-3.5 grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-3">
              {items.map((node) => {
                const selected = selectedSet.has(node.id);
                return (
                  <div
                    key={node.id}
                    className={`group relative rounded-[12px] overflow-hidden border transition-colors ${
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
                      className={`absolute top-2 right-2 z-10 w-6 h-6 rounded-[6px] border flex items-center justify-center cursor-pointer ${
                        selected
                          ? 'bg-[var(--rf-accent)] border-[var(--rf-accent)] text-[var(--rf-on-accent)]'
                          : 'bg-[var(--rf-surface-raised)]/90 border-[var(--rf-outline-strong)] opacity-70 group-hover:opacity-100'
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
                          onInspectNode?.(node);
                          onOpenPreview(node);
                        }
                      }}
                      className="w-full text-left cursor-pointer"
                    >
                      <div className="aspect-[4/3] w-full bg-[var(--rf-bg)] flex items-center justify-center overflow-hidden">
                        {thumbnailsEnabled && node.imageUrl ? (
                          <img
                            src={node.imageUrl}
                            alt={node.name}
                            referrerPolicy="no-referrer"
                            className="w-full h-full object-cover"
                          />
                        ) : (
                          <FileIcon node={node} size="lg" className="w-9 h-9" />
                        )}
                      </div>
                      <div className="p-2.5">
                        <div className="text-[13px] font-medium truncate text-[var(--rf-ink)]">
                          {node.name}
                        </div>
                        <div className="text-[11px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
                          {node.kind === 'dir'
                            ? `${countDirectChildren(nodes, node.id, showHidden)} items`
                            : formatBytes(node.size)}
                        </div>
                      </div>
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {/* Tablet/Desktop status bar */}
          <div className="hidden md:flex mt-auto h-[32px] px-3.5 border-t border-[var(--rf-divider)] bg-[var(--rf-surface)] text-[12px] text-[var(--rf-ink-muted)] items-center gap-2 tabular-nums shrink-0">
            <span>
              {items.length} item{items.length === 1 ? '' : 's'}
            </span>
            {(selectedNodes.length > 0 || (inspectedNodeId && items.some((i) => i.id === inspectedNodeId))) && (
              <>
                <span>·</span>
                <span>{selectedNodes.length > 0 ? selectedNodes.length : 1} selected</span>
              </>
            )}
          </div>
        </div>
      )}

      {/* Phone bottom contextual action bar (Copy, Move, Compress, Send, Trash) when items selected */}
      {hasSelection && (
        <nav
          aria-label="Selection actions"
          className="md:hidden h-[64px] w-full bg-[var(--rf-surface)] border-t border-[var(--rf-outline)] flex items-center justify-around px-1 shrink-0 z-30"
        >
          <button
            type="button"
            onClick={() => onCopySelected(selectedNodes)}
            className="flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 text-[var(--rf-ink)] hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            <Copy className="w-5 h-5" strokeWidth={1.8} />
            <span className="text-[11px] font-medium">Copy</span>
          </button>
          <button
            type="button"
            onClick={() => onMoveSelected(selectedNodes)}
            className="flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 text-[var(--rf-ink)] hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            <ArrowRight className="w-5 h-5" strokeWidth={1.8} />
            <span className="text-[11px] font-medium">Move</span>
          </button>
          <button
            type="button"
            onClick={() => onCompressSelected(selectedNodes)}
            className="flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 text-[var(--rf-ink)] hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            <PackagePlus className="w-5 h-5" strokeWidth={1.8} />
            <span className="text-[11px] font-medium">Compress</span>
          </button>
          <button
            type="button"
            onClick={() => onSendFerry(selectedNodes)}
            className="flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 text-[var(--rf-ink)] hover:bg-[var(--rf-hover)] cursor-pointer"
          >
            <Send className="w-5 h-5" strokeWidth={1.8} />
            <span className="text-[11px] font-medium">Send</span>
          </button>
          <button
            type="button"
            onClick={() => onTrashSelected(selectedNodes)}
            className="flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 text-[var(--rf-danger-text)] hover:bg-[var(--rf-danger-subtle)] cursor-pointer"
          >
            <Trash2 className="w-5 h-5" strokeWidth={1.8} />
            <span className="text-[11px] font-medium">Trash</span>
          </button>
        </nav>
      )}
    </section>
  );
}
