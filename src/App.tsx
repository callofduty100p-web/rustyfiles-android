import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowLeft, Search } from 'lucide-react';
import { BrowserPane } from './components/BrowserPane';
import { InspectorPanel } from './components/InspectorPanel';
import { PhoneBottomBar, ProSidebar } from './components/ProNavigation';
import {
  BulkRenameModal,
  CompressModal,
  ConflictModal,
  FolderPickerModal,
  PropertiesModal,
  TextPromptModal,
} from './components/Modals';
import { QuickPreviewModal } from './components/QuickPreviewModal';
import {
  BigFilesView,
  FavoritesView,
  FerryView,
  HomeView,
  OperationsView,
  RemoteView,
  SearchView,
  SettingsView,
  SimpleCollectionView,
  TrashView,
} from './components/SecondaryViews';
import {
  INITIAL_INCOMING_TRANSFERS,
  INITIAL_PINNED_IDS,
  getFavoriteNodes,
  toggleFavoriteId,
  updateIncomingTransferStatus,
  type IncomingTransfer,
} from './lib/favorites';
import {
  BENCH_100K_ID,
  ROOT_INTERNAL_ID,
  applyRedo,
  applyTransferWithPolicy,
  applyUndo,
  createArchiveFromSelection,
  createFolderNode,
  deletePermanently,
  detectConflicts,
  extractArchiveToFolder,
  getDisplayPath,
  renameSingleNode,
  restoreTrashedNodes,
  trashNodes,
} from './lib/fsOps';
import type {
  AppRoute,
  AppSettings,
  ArchiveFormat,
  ConflictPolicy,
  FerryPeer,
  FsNode,
  JobEntry,
  JournalEntry,
  PaneState,
  PendingConflict,
  RemoteConnection,
  SortDir,
  SortField,
  TabState,
  ViewMode,
} from './lib/fsTypes';
import { formatBytes } from './lib/preview';
import {
  DEFAULT_SETTINGS,
  INITIAL_FERRY_PEERS,
  INITIAL_NODES,
  INITIAL_REMOTES,
} from './lib/seedData';

const STORAGE_KEY = 'rustyfiles_workspace_v1';

interface PersistedState {
  nodes: FsNode[];
  settings: AppSettings;
  undoStack: JournalEntry[];
  redoStack: JournalEntry[];
  remotes: RemoteConnection[];
  pinnedIds: string[];
}

function loadState(): PersistedState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      return {
        nodes: INITIAL_NODES,
        settings: DEFAULT_SETTINGS,
        undoStack: [],
        redoStack: [],
        remotes: INITIAL_REMOTES,
        pinnedIds: INITIAL_PINNED_IDS,
      };
    }
    const parsed = JSON.parse(raw) as Partial<PersistedState>;
    return {
      nodes: Array.isArray(parsed.nodes) && parsed.nodes.length > 0 ? parsed.nodes : INITIAL_NODES,
      settings: { ...DEFAULT_SETTINGS, ...(parsed.settings ?? {}) },
      undoStack: Array.isArray(parsed.undoStack) ? parsed.undoStack : [],
      redoStack: Array.isArray(parsed.redoStack) ? parsed.redoStack : [],
      remotes: Array.isArray(parsed.remotes) && parsed.remotes.length > 0 ? parsed.remotes : INITIAL_REMOTES,
      pinnedIds: Array.isArray(parsed.pinnedIds) ? parsed.pinnedIds : INITIAL_PINNED_IDS,
    };
  } catch {
    return {
      nodes: INITIAL_NODES,
      settings: DEFAULT_SETTINGS,
      undoStack: [],
      redoStack: [],
      remotes: INITIAL_REMOTES,
      pinnedIds: INITIAL_PINNED_IDS,
    };
  }
}

function makePane(locationId: string): PaneState {
  return {
    locationId,
    archiveSubPath: '',
    history: [{ locationId, archiveSubPath: '' }],
    historyIndex: 0,
    selectedIds: [],
  };
}

export default function App() {
  const initial = useMemo(() => loadState(), []);
  const [nodes, setNodes] = useState<FsNode[]>(initial.nodes);
  const [settings, setSettings] = useState<AppSettings>(initial.settings);
  const [undoStack, setUndoStack] = useState<JournalEntry[]>(initial.undoStack);
  const [redoStack, setRedoStack] = useState<JournalEntry[]>(initial.redoStack);
  const [remotes, setRemotes] = useState<RemoteConnection[]>(initial.remotes);
  const [pinnedIds, setPinnedIds] = useState<string[]>(initial.pinnedIds);
  const [incomingTransfers, setIncomingTransfers] = useState<IncomingTransfer[]>(INITIAL_INCOMING_TRANSFERS);

  const [route, setRoute] = useState<AppRoute>('home');

  // Adaptive dual-pane + tabs
  const [dualPane, setDualPane] = useState(false);
  const [activePane, setActivePane] = useState<'primary' | 'secondary'>('primary');
  const [primaryPane, setPrimaryPane] = useState<PaneState>(() => makePane('dir:reports'));
  const [secondaryPane, setSecondaryPane] = useState<PaneState>(() => makePane('dir:download'));
  const [tabs, setTabs] = useState<TabState[]>([
    { id: 'tab:1', label: 'Reports', locationId: 'dir:reports', archiveSubPath: '' },
    { id: 'tab:2', label: 'Downloads', locationId: 'dir:download', archiveSubPath: '' },
  ]);
  const [activeTabId, setActiveTabId] = useState('tab:1');
  const [inspectedNodeId, setInspectedNodeId] = useState<string | null>('f:rep_q3');

  const [viewMode, setViewMode] = useState<ViewMode>('list');
  const [sortField, setSortField] = useState<SortField>(settings.defaultSort);
  const [sortDir, setSortDir] = useState<SortDir>(settings.defaultSortDir);

  // Operations, Ferry & feedback
  const [jobs, setJobs] = useState<JobEntry[]>([]);
  const [ferryQueue, setFerryQueue] = useState<FsNode[]>([]);
  const [snackbar, setSnackbar] = useState<{ message: string; undoable?: boolean } | null>(null);
  const snackTimerRef = useRef<number | null>(null);

  // Modals
  const [previewNode, setPreviewNode] = useState<FsNode | null>(null);
  const [propertiesNode, setPropertiesNode] = useState<FsNode | null>(null);
  const [mkdirOpen, setMkdirOpen] = useState(false);
  const [mkdirError, setMkdirError] = useState<string | undefined>();
  const [renameTarget, setRenameTarget] = useState<FsNode | null>(null);
  const [renameError, setRenameError] = useState<string | undefined>();
  const [bulkTargets, setBulkTargets] = useState<FsNode[]>([]);
  const [compressTargets, setCompressTargets] = useState<FsNode[]>([]);
  const [transferRequest, setTransferRequest] = useState<{
    mode: 'copy' | 'move';
    sourceNodes: FsNode[];
  } | null>(null);
  const [conflictQueue, setConflictQueue] = useState<{
    mode: 'copy' | 'move';
    sourceIds: string[];
    targetParentId: string;
    conflicts: PendingConflict[];
    policies: Map<string, ConflictPolicy>;
  } | null>(null);

  // Persist workspace state to localStorage
  useEffect(() => {
    try {
      const payload: PersistedState = { nodes, settings, undoStack, redoStack, remotes, pinnedIds };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // Ignore quota errors gracefully
    }
  }, [nodes, settings, undoStack, redoStack, remotes, pinnedIds]);

  // Enforce permanent dark mode and optional Material You dynamic color
  useEffect(() => {
    document.documentElement.classList.add('dark');
    document.documentElement.setAttribute('data-theme', 'dark');
    document.documentElement.setAttribute('data-dynamic-color', settings.dynamicColor ? 'true' : 'false');
  }, [settings.dynamicColor]);

  // Tick active simulated jobs smoothly
  useEffect(() => {
    const hasRunning = jobs.some((j) => j.status === 'running');
    if (!hasRunning) return;
    const timer = window.setInterval(() => {
      setJobs((prev) =>
        prev.map((j) => {
          if (j.status !== 'running') return j;
          const nextProg = Math.min(100, j.progress + 25);
          const done = nextProg >= 100;
          return {
            ...j,
            progress: nextProg,
            bytesDone: Math.round((j.bytesTotal * nextProg) / 100),
            status: done ? 'done' : 'running',
          };
        })
      );
    }, 320);
    return () => window.clearInterval(timer);
  }, [jobs]);

  // Tick accepted incoming Ferry transfers smoothly
  useEffect(() => {
    const hasActiveIncoming = incomingTransfers.some((t) => t.status === 'accepted' && t.progress < 100);
    if (!hasActiveIncoming) return;
    const timer = window.setInterval(() => {
      setIncomingTransfers((prev) =>
        prev.map((t) => {
          if (t.status !== 'accepted' || t.progress >= 100) return t;
          const nextProg = Math.min(100, t.progress + 12);
          return {
            ...t,
            progress: nextProg,
            status: nextProg >= 100 ? 'done' : 'accepted',
          };
        })
      );
    }, 550);
    return () => window.clearInterval(timer);
  }, [incomingTransfers]);

  const notify = (message: string, undoable = false) => {
    setSnackbar({ message, undoable });
    if (snackTimerRef.current) window.clearTimeout(snackTimerRef.current);
    snackTimerRef.current = window.setTimeout(() => setSnackbar(null), 5000);
  };

  const pushJournal = (entry: JournalEntry) => {
    setUndoStack((prev) => [...prev.slice(-24), entry]);
    setRedoStack([]);
  };

  const enqueueJob = (job: Omit<JobEntry, 'id' | 'createdAt' | 'status' | 'progress' | 'bytesDone'>) => {
    const created: JobEntry = {
      ...job,
      id: `job_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      status: 'running',
      progress: 20,
      bytesDone: Math.round(job.bytesTotal * 0.2),
      createdAt: Date.now(),
    };
    setJobs((prev) => [created, ...prev.slice(0, 19)]);
  };

  const getLocationLabel = (locationId: string) => {
    if (locationId === BENCH_100K_ID) return '100k folder';
    return nodes.find((n) => n.id === locationId)?.name ?? 'Folder';
  };

  const navigatePane = (paneId: 'primary' | 'secondary', locationId: string, archiveSubPath = '') => {
    const updater = (prev: PaneState): PaneState => {
      const sliced = prev.history.slice(0, prev.historyIndex + 1);
      const nextHistory = [...sliced, { locationId, archiveSubPath }];
      return {
        locationId,
        archiveSubPath,
        history: nextHistory,
        historyIndex: nextHistory.length - 1,
        selectedIds: [],
      };
    };
    if (paneId === 'primary') {
      setPrimaryPane(updater);
      setTabs((prev) =>
        prev.map((t) =>
          t.id === activeTabId
            ? { ...t, locationId, archiveSubPath, label: getLocationLabel(locationId) }
            : t
        )
      );
    } else {
      setSecondaryPane(updater);
    }
    setInspectedNodeId((prevId) => {
      if (!prevId) return null;
      const node = nodes.find((n) => n.id === prevId);
      return node && node.parentId === locationId ? prevId : null;
    });
    setRoute('browser');
  };

  const stepHistory = (paneId: 'primary' | 'secondary', delta: -1 | 1) => {
    const updater = (prev: PaneState): PaneState => {
      const idx = prev.historyIndex + delta;
      if (idx < 0 || idx >= prev.history.length) return prev;
      const target = prev.history[idx];
      return {
        ...prev,
        locationId: target.locationId,
        archiveSubPath: target.archiveSubPath,
        historyIndex: idx,
        selectedIds: [],
      };
    };
    if (paneId === 'primary') setPrimaryPane(updater);
    else setSecondaryPane(updater);
  };

  const handleGlobalNavigate = (targetRoute: AppRoute, locationId?: string) => {
    setRoute(targetRoute);
    if (targetRoute === 'browser' && locationId) {
      navigatePane(activePane, locationId, '');
    }
  };

  const activePaneState = activePane === 'primary' ? primaryPane : secondaryPane;

  const handleUndo = () => {
    if (undoStack.length === 0) return;
    const last = undoStack[undoStack.length - 1];
    setNodes((prev) => applyUndo(prev, last));
    setUndoStack((prev) => prev.slice(0, -1));
    setRedoStack((prev) => [...prev, last]);
    notify(`Undid: ${last.label}`);
  };

  const handleRedo = () => {
    if (redoStack.length === 0) return;
    const last = redoStack[redoStack.length - 1];
    setNodes((prev) => applyRedo(prev, last));
    setRedoStack((prev) => prev.slice(0, -1));
    setUndoStack((prev) => [...prev, last]);
    notify(`Redid: ${last.label}`);
  };

  const handleMkdir = (name: string) => {
    const targetParent = route === 'home' ? ROOT_INTERNAL_ID : activePaneState.locationId;
    const res = createFolderNode(nodes, targetParent, name);
    if (res.error) {
      setMkdirError(res.error);
      return;
    }
    setNodes(res.nodes);
    if (res.journal) pushJournal(res.journal);
    setMkdirError(undefined);
    setMkdirOpen(false);
    if (route === 'home') {
      navigatePane('primary', ROOT_INTERNAL_ID, '');
    }
    notify(`Created folder "${name.trim()}"`, true);
  };

  const handleRenameSingle = (newName: string) => {
    if (!renameTarget) return;
    const res = renameSingleNode(nodes, renameTarget.id, newName);
    if (res.error) {
      setRenameError(res.error);
      return;
    }
    setNodes(res.nodes);
    if (res.journal) pushJournal(res.journal);
    setRenameTarget(null);
    setRenameError(undefined);
    notify(`Renamed to "${newName.trim()}"`, Boolean(res.journal));
  };

  const handleBulkRenameApply = (renames: { id: string; newName: string }[]) => {
    const now = Date.now();
    const map = new Map(renames.map((r) => [r.id, r.newName]));
    const before: FsNode[] = [];
    const after: FsNode[] = [];
    const next = nodes.map((n) => {
      const targetName = map.get(n.id);
      if (!targetName) return n;
      before.push(n);
      const updated = { ...n, name: targetName, modifiedAt: now };
      after.push(updated);
      return updated;
    });
    setNodes(next);
    pushJournal({
      id: `j_${now}`,
      label: `Bulk renamed ${after.length} items`,
      timestamp: now,
      kind: 'bulk_rename',
      undoPatch: { addedIds: [], removedNodes: [], updatedBefore: before },
      redoPatch: { addedNodes: [], removedIds: [], updatedAfter: after },
    });
    setBulkTargets([]);
    setPrimaryPane((p) => ({ ...p, selectedIds: [] }));
    setSecondaryPane((p) => ({ ...p, selectedIds: [] }));
    notify(`Renamed ${after.length} items`, true);
  };

  const executeTransfer = (
    mode: 'copy' | 'move',
    sourceIds: string[],
    targetParentId: string,
    policies: Map<string, ConflictPolicy>
  ) => {
    const res = applyTransferWithPolicy(nodes, sourceIds, targetParentId, mode, policies);
    setNodes(res.nodes);
    if (res.journal) pushJournal(res.journal);
    setPrimaryPane((p) => ({ ...p, selectedIds: [] }));
    setSecondaryPane((p) => ({ ...p, selectedIds: [] }));
    const targetName = getLocationLabel(targetParentId);
    if (res.appliedCount > 0) {
      enqueueJob({
        kind: mode,
        label: `${mode === 'copy' ? 'Copy' : 'Move'} ${res.appliedCount} item${res.appliedCount === 1 ? '' : 's'} to ${targetName}`,
        detail: `${formatBytes(res.bytesMoved)}${res.skippedCount > 0 ? ` · ${res.skippedCount} skipped` : ''}`,
        bytesTotal: Math.max(1024, res.bytesMoved),
        itemCount: res.appliedCount,
      });
      notify(`${mode === 'copy' ? 'Copied' : 'Moved'} ${res.appliedCount} item${res.appliedCount === 1 ? '' : 's'}`, true);
    } else {
      notify(`Skipped ${res.skippedCount} item${res.skippedCount === 1 ? '' : 's'}`);
    }
  };

  const handleConfirmDestination = (targetParentId: string) => {
    if (!transferRequest) return;
    const sourceIds = transferRequest.sourceNodes.map((n) => n.id);
    const conflicts = detectConflicts(nodes, sourceIds, targetParentId, transferRequest.mode);
    setTransferRequest(null);
    if (conflicts.length > 0) {
      setConflictQueue({
        mode: transferRequest.mode,
        sourceIds,
        targetParentId,
        conflicts,
        policies: new Map(),
      });
      return;
    }
    executeTransfer(transferRequest.mode, sourceIds, targetParentId, new Map());
  };

  const handleResolveConflict = (policy: ConflictPolicy, applyAll: boolean) => {
    if (!conflictQueue) return;
    const [current, ...rest] = conflictQueue.conflicts;
    const nextPolicies = new Map(conflictQueue.policies);
    nextPolicies.set(current.sourceNodeId, policy);

    if (applyAll || rest.length === 0) {
      if (applyAll) {
        for (const rem of rest) nextPolicies.set(rem.sourceNodeId, policy);
      }
      const { mode, sourceIds, targetParentId } = conflictQueue;
      setConflictQueue(null);
      executeTransfer(mode, sourceIds, targetParentId, nextPolicies);
      return;
    }

    setConflictQueue({
      ...conflictQueue,
      conflicts: rest,
      policies: nextPolicies,
    });
  };

  const handleTrash = (targets: FsNode[]) => {
    const res = trashNodes(nodes, targets.map((t) => t.id));
    if (res.trashedCount === 0) return;
    setNodes(res.nodes);
    if (res.journal) pushJournal(res.journal);
    setPrimaryPane((p) => ({ ...p, selectedIds: [] }));
    setSecondaryPane((p) => ({ ...p, selectedIds: [] }));
    notify(
      res.trashedCount === 1
        ? `Moved "${targets[0].name}" to Trash`
        : `Moved ${res.trashedCount} items to Trash`,
      true
    );
  };

  const handleCreateArchive = (name: string, format: ArchiveFormat) => {
    const res = createArchiveFromSelection(
      nodes,
      compressTargets.map((t) => t.id),
      activePaneState.locationId,
      name,
      format
    );
    if (res.error || !res.archive) {
      notify(res.error ?? 'Could not create archive.');
      return;
    }
    setNodes(res.nodes);
    setCompressTargets([]);
    setPrimaryPane((p) => ({ ...p, selectedIds: [] }));
    setSecondaryPane((p) => ({ ...p, selectedIds: [] }));
    enqueueJob({
      kind: 'compress',
      label: `Created ${res.archive.name}`,
      detail: `${format.toUpperCase()} · ${formatBytes(res.archive.size)}`,
      bytesTotal: Math.max(1024, res.archive.size),
      itemCount: res.archive.archiveEntries?.length ?? 0,
    });
    notify(`Created ${res.archive.name}`);
  };

  const handleExtractArchive = (archive: FsNode) => {
    const targetParent = archive.parentId ?? ROOT_INTERNAL_ID;
    const res = extractArchiveToFolder(nodes, archive, targetParent);
    setNodes(res.nodes);
    enqueueJob({
      kind: 'extract',
      label: `Extract ${archive.name}`,
      detail: `${res.extractedCount} files extracted`,
      bytesTotal: Math.max(1024, archive.size),
      itemCount: res.extractedCount,
    });
    notify(`Extracted ${res.extractedCount} files to ${res.folder?.name ?? 'folder'}`);
  };

  const handleSendFerryToPeer = (peer: FerryPeer) => {
    if (ferryQueue.length === 0) {
      notify(`Paired with ${peer.name}`);
      return;
    }
    const total = ferryQueue.reduce((sum, f) => sum + f.size, 0);
    enqueueJob({
      kind: 'ferry',
      label: `Ferry to ${peer.name}`,
      detail: `${ferryQueue.length} item${ferryQueue.length === 1 ? '' : 's'} · ${formatBytes(total)}`,
      bytesTotal: Math.max(1024, total),
      itemCount: ferryQueue.length,
    });
    setFerryQueue([]);
    notify(`Sending to ${peer.name}`);
  };

  const trashCount = useMemo(() => nodes.filter((n) => n.backend === 'trash').length, [nodes]);
  const activeJobsCount = useMemo(
    () => jobs.filter((j) => j.status === 'running' || j.status === 'paused').length,
    [jobs]
  );
  const indexedCount = useMemo(
    () => nodes.filter((n) => n.backend !== 'trash' && !n.id.startsWith('root:')).length,
    [nodes]
  );

  const handleCopyPath = (path: string) => {
    if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(path).catch(() => {});
    }
    notify(`Copied path: ${path}`);
  };

  const pinnedFolders = useMemo(
    () => getFavoriteNodes(nodes, pinnedIds).filter((n) => n.kind === 'dir'),
    [nodes, pinnedIds]
  );

  const inspectedNode = useMemo(
    () => (inspectedNodeId ? nodes.find((n) => n.id === inspectedNodeId) ?? null : null),
    [nodes, inspectedNodeId]
  );

  const siblingNamesForBulk = useMemo(() => {
    if (bulkTargets.length === 0) return new Set<string>();
    const parentId = bulkTargets[0].parentId;
    return new Set(
      nodes
        .filter((n) => n.parentId === parentId && n.backend !== 'trash')
        .map((n) => n.name)
    );
  }, [nodes, bulkTargets]);

  const pendingTransfersCount = useMemo(
    () => incomingTransfers.filter((t) => t.status === 'pending').length,
    [incomingTransfers]
  );

  const handleToggleFavorite = (id: string) => {
    const isRemoving = pinnedIds.includes(id);
    setPinnedIds((prev) => toggleFavoriteId(prev, id));
    const target = nodes.find((n) => n.id === id);
    if (target) {
      notify(isRemoving ? `Removed "${target.name}" from Favorites` : `Pinned "${target.name}" to Favorites`);
    }
  };

  const handleRespondTransfer = (id: string, action: 'accept' | 'decline') => {
    const transfer = incomingTransfers.find((t) => t.id === id);
    setIncomingTransfers((prev) => updateIncomingTransferStatus(prev, id, action));
    if (transfer) {
      notify(
        action === 'accept'
          ? `Receiving "${transfer.fileName}"`
          : `Declined "${transfer.fileName}"`
      );
    }
  };

  const isSubRoute =
    route === 'recent' ||
    route === 'archives' ||
    route === 'large' ||
    route === 'search' ||
    route === 'operations' ||
    route === 'remote';

  const topBarTitle =
    route === 'home'
      ? 'Files'
      : route === 'browser'
      ? 'Files'
      : route === 'favorites'
      ? 'Pinned'
      : route === 'large'
      ? 'Large files'
      : route === 'ferry'
      ? 'Transfers'
      : route === 'trash'
      ? 'Trash'
      : route === 'settings'
      ? 'Settings'
      : route === 'operations'
      ? 'Operations'
      : route === 'remote'
      ? 'Cloud and network'
      : route.charAt(0).toUpperCase() + route.slice(1);

  const showOuterTopBar =
    route !== 'home' && route !== 'browser' && route !== 'ferry' && route !== 'settings';
  const hidePhoneNav = route === 'browser' && primaryPane.selectedIds.length > 0;

  return (
    <div className="h-screen w-full flex overflow-hidden bg-[var(--rf-bg)] text-[var(--rf-ink)]">
      <ProSidebar
        route={route}
        currentLocationId={activePaneState.locationId}
        pinnedFolders={pinnedFolders}
        pendingTransfersCount={pendingTransfersCount}
        remoteEnabled={settings.remoteEnabled}
        onNavigate={(nextRoute, locationId) => handleGlobalNavigate(nextRoute, locationId)}
      />

      <div className="flex-1 flex flex-col min-w-0 h-full overflow-hidden">
        {/* Compact TopAppBar for library/secondary routes */}
        {showOuterTopBar && (
          <header className="h-[56px] px-3 sm:px-5 flex items-center justify-between gap-3 bg-[var(--rf-surface)] border-b border-[var(--rf-outline)] shrink-0">
            <div className="flex items-center gap-2 min-w-0">
              {isSubRoute && (
                <button
                  type="button"
                  onClick={() => setRoute('home')}
                  aria-label="Back to Files"
                  className="w-10 h-10 flex items-center justify-center rounded-full hover:bg-[var(--rf-hover)] cursor-pointer shrink-0"
                >
                  <ArrowLeft className="w-5 h-5" />
                </button>
              )}
              <span className="text-[18px] font-semibold tracking-tight whitespace-nowrap text-[var(--rf-ink)] truncate">
                {topBarTitle}
              </span>
            </div>

            <div className="flex items-center gap-1 shrink-0">
              <button
                type="button"
                onClick={() => setRoute('search')}
                aria-label="Search files"
                className="h-9 min-w-[36px] px-3 rounded-full hover:bg-[var(--rf-hover)] text-[14px] font-medium text-[var(--rf-ink-muted)] hover:text-[var(--rf-ink)] flex items-center justify-center gap-2 cursor-pointer whitespace-nowrap"
              >
                <Search className="w-[18px] h-[18px]" />
                <span className="hidden sm:inline">Search</span>
              </button>
            </div>
          </header>
        )}

        {/* Active route content */}
        <main className="flex-1 flex min-h-0 overflow-hidden">
          {route === 'home' && (
            <HomeView
              nodes={nodes}
              pinnedIds={pinnedIds}
              trashCount={trashCount}
              activeJobsCount={activeJobsCount}
              settings={settings}
              onNavigate={handleGlobalNavigate}
              onOpenFolder={(id) => navigatePane('primary', id, '')}
              onOpenPreview={setPreviewNode}
              onToggleFavorite={handleToggleFavorite}
            />
          )}

          {route === 'favorites' && (
            <FavoritesView
              nodes={nodes}
              pinnedIds={pinnedIds}
              showHidden={settings.showHidden}
              onOpenFolder={(id) => navigatePane('primary', id, '')}
              onOpenPreview={setPreviewNode}
              onToggleFavorite={handleToggleFavorite}
            />
          )}

          {route === 'browser' && (
            <div className="flex-1 flex min-w-0 min-h-0">
              <div className="flex-1 flex min-w-0 min-h-0 divide-x divide-[var(--rf-outline)]">
                <BrowserPane
                  paneId="primary"
                  pane={primaryPane}
                  isActivePane={activePane === 'primary'}
                  showDualToggle
                  dualPaneEnabled={dualPane}
                  tabs={tabs}
                  activeTabId={activeTabId}
                  nodes={nodes}
                  viewMode={viewMode}
                  density={settings.density}
                  sortField={sortField}
                  sortDir={sortDir}
                  showHidden={settings.showHidden}
                  thumbnailsEnabled={settings.thumbnailsEnabled}
                  inspectedNodeId={inspectedNodeId}
                  onFocusPane={() => setActivePane('primary')}
                  onToggleDualPane={() => setDualPane((d) => !d)}
                  onSelectTab={(tabId) => {
                    setActiveTabId(tabId);
                    const tab = tabs.find((t) => t.id === tabId);
                    if (tab) {
                      setPrimaryPane((p) => ({
                        ...p,
                        locationId: tab.locationId,
                        archiveSubPath: tab.archiveSubPath,
                        selectedIds: [],
                      }));
                    }
                  }}
                  onCloseTab={(tabId) => {
                    if (tabs.length <= 1) return;
                    const remaining = tabs.filter((t) => t.id !== tabId);
                    setTabs(remaining);
                    if (activeTabId === tabId) {
                      setActiveTabId(remaining[0].id);
                      setPrimaryPane(makePane(remaining[0].locationId));
                    }
                  }}
                  onAddTab={() => {
                    const id = `tab:${Date.now()}`;
                    setTabs((prev) => [
                      ...prev,
                      { id, label: 'Internal storage', locationId: ROOT_INTERNAL_ID, archiveSubPath: '' },
                    ]);
                    setActiveTabId(id);
                    setPrimaryPane(makePane(ROOT_INTERNAL_ID));
                  }}
                  onNavigate={(loc, sub) => navigatePane('primary', loc, sub)}
                  onInspectNode={(n) => setInspectedNodeId(n?.id ?? null)}
                  onBack={() => stepHistory('primary', -1)}
                  onForward={() => stepHistory('primary', 1)}
                  onToggleView={setViewMode}
                  onSortChange={(field) => {
                    if (sortField === field) setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
                    else {
                      setSortField(field);
                      setSortDir('asc');
                    }
                  }}
                  onSelectionChange={(ids) => setPrimaryPane((p) => ({ ...p, selectedIds: ids }))}
                  onOpenPreview={setPreviewNode}
                  onNewFolder={() => {
                    setActivePane('primary');
                    setMkdirError(undefined);
                    setMkdirOpen(true);
                  }}
                  onRename={(n) => {
                    setRenameError(undefined);
                    setRenameTarget(n);
                  }}
                  onBulkRename={setBulkTargets}
                  onCopySelected={(sel) => setTransferRequest({ mode: 'copy', sourceNodes: sel })}
                  onMoveSelected={(sel) => setTransferRequest({ mode: 'move', sourceNodes: sel })}
                  onTrashSelected={handleTrash}
                  onCompressSelected={setCompressTargets}
                  onSendFerry={(sel) => {
                    setFerryQueue(sel);
                    setRoute('ferry');
                  }}
                  onExtractArchive={handleExtractArchive}
                  onOpenProperties={setPropertiesNode}
                  onCopyPath={handleCopyPath}
                />

                {dualPane && (
                  <div className="hidden md:flex flex-1 min-w-0 min-h-0">
                    <BrowserPane
                      paneId="secondary"
                      pane={secondaryPane}
                      isActivePane={activePane === 'secondary'}
                      nodes={nodes}
                      viewMode={viewMode}
                      density={settings.density}
                      sortField={sortField}
                      sortDir={sortDir}
                      showHidden={settings.showHidden}
                      thumbnailsEnabled={settings.thumbnailsEnabled}
                      inspectedNodeId={inspectedNodeId}
                      onFocusPane={() => setActivePane('secondary')}
                      onToggleDualPane={() => setDualPane(false)}
                      onNavigate={(loc, sub) => navigatePane('secondary', loc, sub)}
                      onInspectNode={(n) => setInspectedNodeId(n?.id ?? null)}
                      onBack={() => stepHistory('secondary', -1)}
                      onForward={() => stepHistory('secondary', 1)}
                      onToggleView={setViewMode}
                      onSortChange={(field) => {
                        if (sortField === field) setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
                        else {
                          setSortField(field);
                          setSortDir('asc');
                        }
                      }}
                      onSelectionChange={(ids) => setSecondaryPane((p) => ({ ...p, selectedIds: ids }))}
                      onOpenPreview={setPreviewNode}
                      onNewFolder={() => {
                        setActivePane('secondary');
                        setMkdirError(undefined);
                        setMkdirOpen(true);
                      }}
                      onRename={(n) => {
                        setRenameError(undefined);
                        setRenameTarget(n);
                      }}
                      onBulkRename={setBulkTargets}
                      onCopySelected={(sel) => setTransferRequest({ mode: 'copy', sourceNodes: sel })}
                      onMoveSelected={(sel) => setTransferRequest({ mode: 'move', sourceNodes: sel })}
                      onTrashSelected={handleTrash}
                      onCompressSelected={setCompressTargets}
                      onSendFerry={(sel) => {
                        setFerryQueue(sel);
                        setRoute('ferry');
                      }}
                      onExtractArchive={handleExtractArchive}
                      onOpenProperties={setPropertiesNode}
                      onCopyPath={handleCopyPath}
                    />
                  </div>
                )}
              </div>

              {!dualPane && (
                <InspectorPanel
                  node={inspectedNode}
                  allNodes={nodes}
                  showHidden={settings.showHidden}
                  onOpen={(n) => {
                    if (n.kind === 'dir' || n.kind === 'archive') {
                      navigatePane(activePane, n.id, '');
                    } else {
                      setPreviewNode(n);
                    }
                  }}
                  onSend={(n) => {
                    setFerryQueue([n]);
                    setRoute('ferry');
                  }}
                />
              )}
            </div>
          )}

          {route === 'recent' && (
            <SimpleCollectionView
              title="Recent"
              subtitle="Recently modified files across internal storage."
              nodes={nodes
                .filter((n) => n.backend === 'local' && n.kind === 'file' && !n.hidden)
                .sort((a, b) => b.modifiedAt - a.modifiedAt)}
              allNodes={nodes}
              emptyTitle="No recent files yet."
              onOpen={(n) => navigatePane('primary', n.id, '')}
              onPreview={setPreviewNode}
            />
          )}

          {route === 'archives' && (
            <SimpleCollectionView
              title="Archives"
              subtitle="Open ZIP, TAR.GZ, and 7z files directly as folders or extract in place."
              nodes={nodes.filter((n) => n.kind === 'archive' && n.backend !== 'trash')}
              allNodes={nodes}
              emptyTitle="No archives found."
              onOpen={(n) => navigatePane('primary', n.id, '')}
              onPreview={setPreviewNode}
            />
          )}

          {route === 'large' && (
            <BigFilesView
              nodes={nodes}
              showHidden={settings.showHidden}
              onPreview={setPreviewNode}
              onTrash={(node) => handleTrash([node])}
            />
          )}

          {route === 'search' && (
            <SearchView
              nodes={nodes}
              showHidden={settings.showHidden}
              onJumpToFolder={(id, sub) => navigatePane('primary', id, sub)}
              onOpenPreview={setPreviewNode}
            />
          )}

          {route === 'trash' && (
            <TrashView
              nodes={nodes}
              retentionDays={settings.trashRetentionDays}
              onRestore={(ids) => {
                const res = restoreTrashedNodes(nodes, ids);
                setNodes(res.nodes);
                if (res.journal) pushJournal(res.journal);
                notify(`Restored ${res.restoredCount} item${res.restoredCount === 1 ? '' : 's'}`, true);
              }}
              onRestoreAll={() => {
                const ids = nodes.filter((n) => n.backend === 'trash').map((n) => n.id);
                const res = restoreTrashedNodes(nodes, ids);
                setNodes(res.nodes);
                if (res.journal) pushJournal(res.journal);
                notify(`Restored ${res.restoredCount} items`, true);
              }}
              onEmptyTrash={() => {
                const ids = nodes.filter((n) => n.backend === 'trash').map((n) => n.id);
                setNodes(deletePermanently(nodes, ids));
                notify('Trash emptied');
              }}
            />
          )}

          {route === 'operations' && (
            <OperationsView
              jobs={jobs}
              undoStack={undoStack}
              redoStack={redoStack}
              onTogglePauseJob={(id) =>
                setJobs((prev) =>
                  prev.map((j) =>
                    j.id === id ? { ...j, status: j.status === 'paused' ? 'running' : 'paused' } : j
                  )
                )
              }
              onCancelJob={(id) =>
                setJobs((prev) => prev.map((j) => (j.id === id ? { ...j, status: 'cancelled' } : j)))
              }
              onUndo={handleUndo}
              onRedo={handleRedo}
            />
          )}

          {route === 'ferry' && (
            <FerryView
              visibility={settings.ferryVisibility}
              peers={INITIAL_FERRY_PEERS}
              incomingTransfers={incomingTransfers}
              queuedFiles={ferryQueue}
              onVisibilityChange={(ferryVisibility) => setSettings((s) => ({ ...s, ferryVisibility }))}
              onSendToPeer={handleSendFerryToPeer}
              onRespondTransfer={handleRespondTransfer}
              onClearQueue={() => setFerryQueue([])}
            />
          )}

          {route === 'remote' && (
            <RemoteView
              connections={remotes}
              onAddConnection={(draft) => {
                const rootId = `remote:${Date.now()}`;
                const connId = `conn:${Date.now()}`;
                const newRoot: FsNode = {
                  id: rootId,
                  name: draft.host,
                  parentId: null,
                  kind: 'dir',
                  backend: 'remote',
                  remoteId: connId,
                  size: 0,
                  modifiedAt: Date.now(),
                };
                setNodes((prev) => [...prev, newRoot]);
                setRemotes((prev) => [
                  ...prev,
                  {
                    id: connId,
                    label: draft.label,
                    protocol: draft.protocol,
                    host: draft.host,
                    port: draft.port,
                    username: draft.username,
                    authMethod: draft.authMethod,
                    credentialStoredInKeystore: true,
                    connected: true,
                    rootNodeId: rootId,
                    lastConnectedAt: Date.now(),
                  },
                ]);
                notify(`Saved ${draft.label}`);
              }}
              onBrowseConnection={(rootId) => navigatePane('primary', rootId, '')}
            />
          )}

          {route === 'settings' && (
            <SettingsView
              nodes={nodes}
              settings={settings}
              indexedCount={indexedCount}
              onUpdate={(patch) => setSettings((s) => ({ ...s, ...patch }))}
              onTrimCache={() => {
                setSettings((s) => ({ ...s, cacheUsedMb: 0 }));
                notify('Thumbnail cache trimmed');
              }}
              onFindBigFiles={() => setRoute('large')}
            />
          )}
        </main>

        {/* Mobile 4-tab bottom bar (hidden when BrowserPane shows selection action bar) */}
        {!hidePhoneNav && (
          <PhoneBottomBar
            route={route}
            pendingTransfersCount={pendingTransfersCount}
            onNavigate={(nextRoute) => handleGlobalNavigate(nextRoute)}
          />
        )}
      </div>

      {/* Snackbar toast with UNDO */}
      {snackbar && (
        <div
          role="status"
          className="fixed left-1/2 -translate-x-1/2 bottom-[76px] md:bottom-5 z-40 px-4 py-3 rounded-[12px] bg-[var(--rf-surface-inverse)] text-[var(--rf-ink-inverse)] shadow-xl flex items-center gap-5 text-[14px] max-w-[92vw]"
        >
          <span className="truncate">{snackbar.message}</span>
          {snackbar.undoable && undoStack.length > 0 && (
            <button
              type="button"
              onClick={() => {
                handleUndo();
                setSnackbar(null);
              }}
              className="font-bold text-[var(--rf-action-inverse)] hover:underline cursor-pointer whitespace-nowrap"
            >
              UNDO
            </button>
          )}
        </div>
      )}

      {/* Modals */}
      <QuickPreviewModal
        node={previewNode}
        onClose={() => setPreviewNode(null)}
        onOpenArchive={(arc) => navigatePane('primary', arc.id, '')}
        onExtractArchive={handleExtractArchive}
      />

      <TextPromptModal
        open={mkdirOpen}
        title="New folder"
        label="Folder name"
        initialValue=""
        confirmLabel="Create"
        errorText={mkdirError}
        onClose={() => setMkdirOpen(false)}
        onSubmit={handleMkdir}
      />

      <TextPromptModal
        open={Boolean(renameTarget)}
        title="Rename item"
        label="New name"
        initialValue={renameTarget?.name ?? ''}
        confirmLabel="Rename"
        errorText={renameError}
        onClose={() => setRenameTarget(null)}
        onSubmit={handleRenameSingle}
      />

      <BulkRenameModal
        open={bulkTargets.length > 0}
        targets={bulkTargets}
        siblingNames={siblingNamesForBulk}
        onClose={() => setBulkTargets([])}
        onApply={handleBulkRenameApply}
      />

      <ConflictModal
        conflict={conflictQueue?.conflicts[0] ?? null}
        onResolve={handleResolveConflict}
        onCancel={() => setConflictQueue(null)}
      />

      <FolderPickerModal
        open={Boolean(transferRequest)}
        title={transferRequest?.mode === 'copy' ? 'Copy to folder' : 'Move to folder'}
        nodes={nodes}
        excludedIds={transferRequest?.sourceNodes.map((n) => n.id) ?? []}
        onClose={() => setTransferRequest(null)}
        onPick={handleConfirmDestination}
      />

      <CompressModal
        open={compressTargets.length > 0}
        count={compressTargets.length}
        onClose={() => setCompressTargets([])}
        onCreate={handleCreateArchive}
      />

      <PropertiesModal
        node={propertiesNode}
        path={propertiesNode?.parentId ? getDisplayPath(nodes, propertiesNode.parentId) : 'Internal storage'}
        onClose={() => setPropertiesNode(null)}
      />
    </div>
  );
}
