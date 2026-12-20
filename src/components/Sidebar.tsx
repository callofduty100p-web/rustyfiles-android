import {
  Archive,
  Clock,
  FolderOpen,
  Gauge,
  HardDrive,
  Home,
  ListChecks,
  Radio,
  Search,
  Server,
  Settings,
  Trash2,
  X,
} from 'lucide-react';
import { BENCH_100K_ID, ROOT_INTERNAL_ID } from '../lib/fsOps';
import type { AppRoute } from '../lib/fsTypes';
import { LogoMark } from './FileIcon';

interface SidebarProps {
  route: AppRoute;
  currentLocationId: string;
  trashCount: number;
  activeJobsCount: number;
  remoteEnabled: boolean;
  ferryOn: boolean;
  openMobile: boolean;
  onCloseMobile: () => void;
  onNavigate: (route: AppRoute, locationId?: string) => void;
}

export function Sidebar({
  route,
  currentLocationId,
  trashCount,
  activeJobsCount,
  remoteEnabled,
  ferryOn,
  openMobile,
  onCloseMobile,
  onNavigate,
}: SidebarProps) {
  const navBtnClass = (active: boolean) =>
    `w-full flex items-center gap-3 px-3 min-h-[42px] rounded-lg text-[14px] transition-colors whitespace-nowrap text-left cursor-pointer ${
      active
        ? 'bg-[var(--rf-accent-subtle)] text-[var(--rf-on-accent-subtle)] font-semibold'
        : 'text-[var(--rf-ink)] hover:bg-[var(--rf-hover)] font-medium'
    }`;

  const go = (r: AppRoute, loc?: string) => {
    onNavigate(r, loc);
    onCloseMobile();
  };

  const content = (
    <div className="flex flex-col h-full bg-[var(--rf-surface)] border-r border-[var(--rf-outline)] w-[248px] shrink-0 select-none">
      <div className="h-[56px] px-4 flex items-center justify-between border-b border-[var(--rf-outline)]">
        <button
          type="button"
          onClick={() => go('home')}
          className="flex items-center gap-2.5 text-[17px] font-semibold tracking-tight text-[var(--rf-ink)] cursor-pointer whitespace-nowrap"
        >
          <LogoMark className="w-6 h-6 shrink-0" />
          <span>RustyFiles</span>
        </button>
        <button
          type="button"
          onClick={onCloseMobile}
          aria-label="Close navigation menu"
          className="lg:hidden w-9 h-9 flex items-center justify-center rounded-lg hover:bg-[var(--rf-hover)] text-[var(--rf-ink-muted)] cursor-pointer"
        >
          <X className="w-5 h-5" strokeWidth={1.75} />
        </button>
      </div>

      <nav className="flex-1 overflow-y-auto px-3 py-4 space-y-5" aria-label="Places and tools">
        <div className="space-y-0.5">
          <p className="px-3 pb-1.5 text-[12px] font-medium text-[var(--rf-ink-subtle)]">
            Storage
          </p>
          <button
            type="button"
            onClick={() => go('browser', ROOT_INTERNAL_ID)}
            className={navBtnClass(route === 'browser' && currentLocationId !== BENCH_100K_ID)}
          >
            <HardDrive className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="truncate">Internal storage</span>
          </button>
          <button
            type="button"
            disabled
            className="w-full flex items-center gap-3 px-3 min-h-[40px] rounded-lg text-[14px] text-[var(--rf-disabled-content)] cursor-not-allowed whitespace-nowrap text-left"
          >
            <FolderOpen className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="truncate">SD card</span>
            <span className="ml-auto text-[12px]">None</span>
          </button>
          <button
            type="button"
            onClick={() => go('browser', BENCH_100K_ID)}
            className={navBtnClass(route === 'browser' && currentLocationId === BENCH_100K_ID)}
          >
            <Gauge className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="truncate">100k folder</span>
          </button>
        </div>

        <div className="space-y-0.5">
          <p className="px-3 pb-1.5 text-[12px] font-medium text-[var(--rf-ink-subtle)]">
            Places
          </p>
          <button type="button" onClick={() => go('home')} className={navBtnClass(route === 'home')}>
            <Home className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span>Home</span>
          </button>
          <button type="button" onClick={() => go('recent')} className={navBtnClass(route === 'recent')}>
            <Clock className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span>Recent</span>
          </button>
          <button type="button" onClick={() => go('archives')} className={navBtnClass(route === 'archives')}>
            <Archive className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span>Archives</span>
          </button>
          <button type="button" onClick={() => go('search')} className={navBtnClass(route === 'search')}>
            <Search className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span>Search</span>
          </button>
          <button type="button" onClick={() => go('trash')} className={navBtnClass(route === 'trash')}>
            <Trash2 className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="flex-1 truncate">Trash</span>
            {trashCount > 0 && (
              <span className="text-[12px] tabular-nums text-[var(--rf-ink-muted)]">{trashCount}</span>
            )}
          </button>
        </div>

        <div className="space-y-0.5">
          <p className="px-3 pb-1.5 text-[12px] font-medium text-[var(--rf-ink-subtle)]">
            Tools
          </p>
          <button type="button" onClick={() => go('operations')} className={navBtnClass(route === 'operations')}>
            <ListChecks className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="flex-1 truncate">Operations</span>
            {activeJobsCount > 0 && (
              <span className="text-[12px] tabular-nums text-[var(--rf-accent-text)] font-semibold">
                {activeJobsCount}
              </span>
            )}
          </button>
          <button type="button" onClick={() => go('ferry')} className={navBtnClass(route === 'ferry')}>
            <Radio className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
            <span className="flex-1 truncate">Ferry</span>
            <span className="text-[12px] text-[var(--rf-ink-muted)]">{ferryOn ? 'On' : 'Off'}</span>
          </button>
          {remoteEnabled && (
            <button type="button" onClick={() => go('remote')} className={navBtnClass(route === 'remote')}>
              <Server className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
              <span>Remote</span>
            </button>
          )}
        </div>
      </nav>

      <div className="p-3 border-t border-[var(--rf-outline)]">
        <button type="button" onClick={() => go('settings')} className={navBtnClass(route === 'settings')}>
          <Settings className="w-[18px] h-[18px] shrink-0" strokeWidth={1.75} />
          <span>Settings</span>
        </button>
      </div>
    </div>
  );

  return (
    <>
      <div className="hidden lg:flex h-full">{content}</div>
      {openMobile && (
        <div className="fixed inset-0 z-50 lg:hidden flex">
          <div
            className="fixed inset-0 bg-[var(--rf-scrim)]"
            onClick={onCloseMobile}
            aria-hidden="true"
          />
          <div className="relative z-10 h-full shadow-2xl">{content}</div>
        </div>
      )}
    </>
  );
}
