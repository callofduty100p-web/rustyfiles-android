import {
  Archive,
  ArrowLeftRight,
  Clock,
  Cloud,
  Database,
  Folder,
  Settings,
  SlidersHorizontal,
  Smartphone,
  Trash2,
} from 'lucide-react';
import { ROOT_INTERNAL_ID } from '../lib/fsOps';
import type { AppRoute, FsNode } from '../lib/fsTypes';

interface ProSidebarProps {
  route: AppRoute;
  currentLocationId: string;
  pinnedFolders: FsNode[];
  pendingTransfersCount: number;
  remoteEnabled: boolean;
  onNavigate: (route: AppRoute, locationId?: string) => void;
}

export function ProSidebar({
  route,
  currentLocationId,
  pinnedFolders,
  pendingTransfersCount,
  remoteEnabled,
  onNavigate,
}: ProSidebarProps) {
  const isInternalActive =
    route === 'home' || (route === 'browser' && currentLocationId === ROOT_INTERNAL_ID);

  const navRowCls = (active: boolean) =>
    `w-full h-9 px-2.5 rounded-[8px] flex items-center gap-2.5 text-[14px] transition-colors cursor-pointer whitespace-nowrap ${
      active
        ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-medium'
        : 'text-[var(--rf-ink)] hover:bg-[var(--rf-hover)]'
    }`;

  return (
    <aside
      aria-label="Primary sidebar"
      className="hidden md:flex flex-col w-[220px] shrink-0 h-full bg-[var(--rf-surface)] border-r border-[var(--rf-outline)] select-none"
    >
      <div className="px-4 pt-5 pb-3 shrink-0">
        <button
          type="button"
          onClick={() => onNavigate('home')}
          className="text-[18px] font-semibold tracking-tight text-[var(--rf-ink)] hover:text-[var(--rf-accent-text)] transition-colors cursor-pointer"
        >
          RustyFiles
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-2.5 space-y-5 pb-4">
        {/* Locations */}
        <div className="space-y-0.5">
          <button
            type="button"
            onClick={() => onNavigate('browser', ROOT_INTERNAL_ID)}
            aria-current={isInternalActive ? 'page' : undefined}
            className={navRowCls(isInternalActive)}
          >
            <Folder
              className={`w-[18px] h-[18px] shrink-0 ${
                isInternalActive ? 'text-[var(--rf-accent-text)]' : 'text-[var(--rf-ink-muted)]'
              }`}
              strokeWidth={1.8}
            />
            <span className="truncate">Internal storage</span>
          </button>

          <div
            aria-disabled="true"
            className="w-full h-9 px-2.5 rounded-[8px] flex items-center gap-2.5 text-[14px] text-[var(--rf-ink-muted)]/75"
          >
            <Smartphone className="w-[18px] h-[18px] shrink-0" strokeWidth={1.7} />
            <span className="truncate">SD card</span>
          </div>

          <button
            type="button"
            onClick={() => (remoteEnabled ? onNavigate('remote') : onNavigate('settings'))}
            aria-current={route === 'remote' ? 'page' : undefined}
            className={navRowCls(route === 'remote')}
          >
            <Cloud
              className={`w-[18px] h-[18px] shrink-0 ${
                route === 'remote' ? 'text-[var(--rf-accent-text)]' : 'text-[var(--rf-ink-muted)]'
              }`}
              strokeWidth={1.8}
            />
            <span className="truncate">Cloud and network</span>
          </button>
        </div>

        {/* Pinned */}
        <div className="space-y-1">
          <div className="px-2.5 flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)]">
              Pinned
            </span>
          </div>
          <div className="space-y-0.5">
            {pinnedFolders.slice(0, 5).map((folder) => {
              const active = route === 'browser' && currentLocationId === folder.id;
              return (
                <button
                  key={folder.id}
                  type="button"
                  onClick={() => onNavigate('browser', folder.id)}
                  aria-current={active ? 'page' : undefined}
                  className={navRowCls(active)}
                >
                  <Folder
                    className={`w-[18px] h-[18px] shrink-0 ${
                      active ? 'text-[var(--rf-on-accent-subtle)]' : 'text-[var(--m3-secondary)]'
                    }`}
                    strokeWidth={1.8}
                  />
                  <span className="truncate">{folder.name}</span>
                </button>
              );
            })}
            {pinnedFolders.length === 0 && (
              <button
                type="button"
                onClick={() => onNavigate('favorites')}
                className="w-full h-8 px-2.5 text-left text-[12px] text-[var(--rf-ink-muted)] hover:text-[var(--rf-accent-text)] cursor-pointer"
              >
                Manage pinned folders
              </button>
            )}
          </div>
        </div>

        {/* Library */}
        <div className="space-y-1">
          <div className="px-2.5 text-[11px] font-semibold uppercase tracking-[0.05em] text-[var(--rf-ink-muted)]">
            Library
          </div>
          <div className="space-y-0.5">
            <button
              type="button"
              onClick={() => onNavigate('recent')}
              aria-current={route === 'recent' ? 'page' : undefined}
              className={navRowCls(route === 'recent')}
            >
              <Clock className="w-[18px] h-[18px] text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.8} />
              <span className="truncate">Recent</span>
            </button>

            <button
              type="button"
              onClick={() => onNavigate('ferry')}
              aria-current={route === 'ferry' ? 'page' : undefined}
              className={navRowCls(route === 'ferry')}
            >
              <ArrowLeftRight className="w-[18px] h-[18px] text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.8} />
              <span className="truncate flex-1 text-left">Transfers</span>
              {pendingTransfersCount > 0 && (
                <span className="min-w-[20px] h-5 px-1.5 rounded-full bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[11px] font-semibold leading-5 text-center tabular-nums">
                  {pendingTransfersCount}
                </span>
              )}
            </button>

            <button
              type="button"
              onClick={() => onNavigate('large')}
              aria-current={route === 'large' ? 'page' : undefined}
              className={navRowCls(route === 'large')}
            >
              <Database className="w-[18px] h-[18px] text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.8} />
              <span className="truncate">Large files</span>
            </button>

            <button
              type="button"
              onClick={() => onNavigate('archives')}
              aria-current={route === 'archives' ? 'page' : undefined}
              className={navRowCls(route === 'archives')}
            >
              <Archive className="w-[18px] h-[18px] text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.8} />
              <span className="truncate">Archives</span>
            </button>

            <button
              type="button"
              onClick={() => onNavigate('trash')}
              aria-current={route === 'trash' ? 'page' : undefined}
              className={navRowCls(route === 'trash')}
            >
              <Trash2 className="w-[18px] h-[18px] text-[var(--rf-ink-muted)] shrink-0" strokeWidth={1.8} />
              <span className="truncate">Trash</span>
            </button>
          </div>
        </div>
      </div>

      {/* Bottom storage meter & Settings */}
      <div className="shrink-0 border-t border-[var(--rf-divider)] px-4 pt-3 pb-3 space-y-2.5">
        <button
          type="button"
          onClick={() => onNavigate('home')}
          className="w-full text-left space-y-1.5 cursor-pointer group"
        >
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-[var(--rf-ink-muted)] group-hover:text-[var(--rf-ink)]">Internal</span>
            <span className="text-[var(--rf-ink-muted)] tabular-nums">41.2 GB free</span>
          </div>
          <div className="h-1.5 w-full rounded-full bg-[var(--rf-divider)] overflow-hidden">
            <div className="h-full rounded-full bg-[var(--rf-accent)]" style={{ width: '68%' }} />
          </div>
        </button>

        <button
          type="button"
          onClick={() => onNavigate('settings')}
          aria-current={route === 'settings' ? 'page' : undefined}
          className={`-mx-1.5 w-[calc(100%+12px)] h-9 px-2 rounded-[8px] flex items-center gap-2.5 text-[14px] cursor-pointer transition-colors ${
            route === 'settings'
              ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-medium'
              : 'text-[var(--rf-ink)] hover:bg-[var(--rf-hover)]'
          }`}
        >
          <SlidersHorizontal
            className={`w-[18px] h-[18px] shrink-0 ${
              route === 'settings' ? 'text-[var(--rf-on-accent-subtle)]' : 'text-[var(--rf-ink-muted)]'
            }`}
            strokeWidth={1.8}
          />
          <span>Settings</span>
        </button>
      </div>
    </aside>
  );
}

interface PhoneBottomBarProps {
  route: AppRoute;
  pendingTransfersCount: number;
  onNavigate: (route: AppRoute) => void;
}

const PHONE_TABS: {
  id: 'browse' | 'recent' | 'transfers' | 'settings';
  label: string;
  route: AppRoute;
  matches: AppRoute[];
}[] = [
  {
    id: 'browse',
    label: 'Browse',
    route: 'home',
    matches: ['home', 'browser', 'favorites', 'large', 'archives', 'search', 'operations', 'trash', 'remote'],
  },
  { id: 'recent', label: 'Recent', route: 'recent', matches: ['recent'] },
  { id: 'transfers', label: 'Transfers', route: 'ferry', matches: ['ferry'] },
  { id: 'settings', label: 'Settings', route: 'settings', matches: ['settings'] },
];

export function PhoneBottomBar({
  route,
  pendingTransfersCount,
  onNavigate,
}: PhoneBottomBarProps) {
  return (
    <nav
      aria-label="Mobile navigation"
      className="md:hidden h-[64px] w-full bg-[var(--rf-surface)] border-t border-[var(--rf-outline)] flex items-center justify-around px-1 shrink-0 select-none z-30"
    >
      {PHONE_TABS.map((tab) => {
        const active = tab.matches.includes(route);
        const badge = tab.id === 'transfers' ? pendingTransfersCount : 0;
        return (
          <button
            key={tab.id}
            type="button"
            onClick={() => onNavigate(tab.route)}
            aria-current={active ? 'page' : undefined}
            className={`flex-1 min-h-[48px] flex flex-col items-center justify-center gap-0.5 cursor-pointer transition-colors ${
              active ? 'text-[var(--rf-accent-text)]' : 'text-[var(--rf-ink-muted)]'
            }`}
          >
            <span className="relative flex items-center justify-center w-7 h-6">
              {tab.id === 'browse' && <Folder className="w-[21px] h-[21px]" strokeWidth={active ? 2 : 1.75} />}
              {tab.id === 'recent' && <Clock className="w-[21px] h-[21px]" strokeWidth={active ? 2 : 1.75} />}
              {tab.id === 'transfers' && <ArrowLeftRight className="w-[21px] h-[21px]" strokeWidth={active ? 2 : 1.75} />}
              {tab.id === 'settings' && (
                active ? <Settings className="w-[21px] h-[21px]" strokeWidth={2} /> : <SlidersHorizontal className="w-[21px] h-[21px]" strokeWidth={1.75} />
              )}
              {badge > 0 && (
                <span className="absolute -top-1.5 -right-2.5 min-w-[18px] h-[18px] px-1 rounded-full bg-[var(--rf-accent)] text-[var(--rf-on-accent)] text-[10px] font-semibold leading-[18px] text-center tabular-nums">
                  {badge}
                </span>
              )}
            </span>
            <span className={`text-[11px] leading-tight ${active ? 'font-semibold' : 'font-medium'}`}>
              {tab.label}
            </span>
          </button>
        );
      })}
    </nav>
  );
}
