# Prototype map (source of truth is `prototype/src`)

| File | What it defines |
|---|---|
| `prototype/src/index.css` | Authoritative palette tokens (`--rf-*`, `--m3-*`, `--chip-*`), dark default + light + `[data-dynamic-color]` overrides, `.rf-card` styles, typography, radii. |
| `prototype/src/lib/fsTypes.ts` | Data model (AppRoute, AppSettings, FsNode, PaneState, TabState, FerryPeer, RemoteConnection, IncomingTransfer, JobEntry, JournalEntry, etc.). Ported to `src/model.rs`. |
| `prototype/src/lib/seedData.ts` | Demo dataset. Ported to `src/seed.rs` (fixed "now" = 2026-12-20 UTC). |
| `prototype/src/lib/fsOps.ts` | Listing (natural sort), breadcrumbs, paths, mkdir, rename, bulk rename, trash/restore/delete, conflict detection, copy/move with policy, compress/extract, undo/redo journal, archive listing. Ported to `src/ops.rs`. |
| `prototype/src/lib/search.ts` | Name index + query (case-insensitive, `*` wildcard, filter categories). → `logic.rs::search_nodes`. |
| `prototype/src/lib/bulkRename.ts` | Bulk rename options/preview (regex via `regex` crate, case transforms, numbering, extension preserved, collision/empty errors). → `logic.rs::bulk_rename_preview`. |
| `prototype/src/lib/preview.ts` | formatBytes/DateTime/ShortDate/Duration, computePreviewDigest, hex dump, code tokenizer, windowTextLines. → `logic.rs`. |
| `prototype/src/lib/fileChips.ts` | File category, chip label + CSS token pairs (PDF, ZIP, XLS, neutral), slash path. → `logic.rs::chip_meta`. |
| `prototype/src/lib/bigFiles.ts` | Thresholds, big files filter/summary. → `logic.rs::big_files`, `BIG_FILE_THRESHOLDS`. |
| `prototype/src/lib/favorites.ts` | Favorite nodes, incoming transfer update, toggle pinned. → `logic.rs`. |
| `prototype/src/lib/storageBreakdown.ts` | Storage buckets by category for home chart. → `logic.rs::storage_breakdown`. |
| `prototype/src/App.tsx` | Lines 1–625: state, handlers, modals wiring, snackbar — the behavior spec for `store.rs`/`app.rs`. Lines 625–1064: shell layout, route titles, sidebar/topbar/inspector/phone nav composition, routes switch. Lines ~1064–1135: overlays (quick preview, modals, snackbar). |
| `prototype/src/components/ProNavigation.tsx` | ProSidebar (220px; brand, Locations/Pinned/Library, storage meter) + PhoneBottomBar. |
| `prototype/src/components/BrowserPane.tsx` | Tab strip 42px, toolbar 48px, breadcrumbs, selection bar, table (header 34px cols 24px/1fr/92px/88px; rows 40px compact / 42px), grid tiles (minmax 148px), status bar 32px, phone layout (54px header + 44px breadcrumb + 40px sort row + 64px bottom selection bar). |
| `prototype/src/components/InspectorPanel.tsx` | Right inspector (~280–300px): empty state, FileChip lg, name/path, Open/Send, properties rows, SHA checksum block. |
| `prototype/src/components/SecondaryViews.tsx` | 1648 lines: HomeView (140–426: "Files" title, search button, Internal storage card w/ segmented bar 28/18/13/9%, 4x2 Pinned category grid, Tools card 4 rows, Recent card, StorageBreakdownChart on desktop), FavoritesView, BigFilesView, SearchView, TrashView, OperationsView, FerryView, RemoteView, SettingsView, SimpleCollectionView. |
| `prototype/src/components/StorageBreakdownChart.tsx` | Recharts bar chart of storage buckets (labels, value labels, counts) — reimplemented with Rectangles. |
| `prototype/src/components/Modals.tsx` | ModalFrame + TextPromptModal (mkdir/rename), BulkRenameModal, ConflictModal, FolderPickerModal, CompressModal, PropertiesModal. |
| `prototype/src/components/QuickPreviewModal.tsx` | Quick preview overlay: canvas, toolbar (zoom/rotate), text/code/hex/archive/image/video/audio/folder/binary bodies. |
| `prototype/src/components/FileIcon.tsx` | FileTypeChip (label + bg/fg tokens; sm 28px / md 36px / lg 48px) and FileIcon (folder icon or chip). |
| `prototype/src/assets/images/*.jpg` | 8 photos, copied to `crates/rfa-ui/assets/images/`. |

Source file `image_url` values look like `/src/assets/images/<file>.jpg`; the Slint app loads `<file>.jpg` from `crates/rfa-ui/assets/images/`.
Prototype screenshots: `C:\Users\Sharif\AppData\Local\Temp\opencode\proto-shots\`.
