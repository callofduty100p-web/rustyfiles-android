# RustyFiles Pro: UI design prompt

Design and implement the UI for **RustyFiles Pro**, a professional Android file manager (phone first, with a tablet layout at 768 px and wider). Calm, dense and trustworthy: neutral surfaces, one blue accent, colored category icons only on Home. No emoji, no gradients, no decorative illustration.

## Design tokens
- Font: Inter (400, 500, 600). Body 14 px, secondary text 12 px, section labels 12 px uppercase with 0.05em tracking, screen titles 24 px semibold.
- Colors: background #F7F8FA, surface #FFFFFF, border #E3E6EB, divider #EEF0F3, text #12161C, muted text #5B6472, accent #1F4FD8, accent-soft #E8EEFC, selected row #EEF3FE, destructive #B42318, notification dot #D92D20.
- Radii: cards 12, buttons and inputs 8 to 10, file-type chips 8, category icons fully round.
- Cards: 1 px border plus a very soft shadow (0 1px 2px rgba(16,24,40,.05)).
- Icons: 24 px viewBox, 1.8 px rounded outline strokes, drawn at 18 to 24 px. Touch targets are at least 44 px.
- File-type chips (36 px square, 3-letter label): PDF red (#FDECEA / #B42318), ZIP amber (#FEF3DC / #8A5200), XLS blue (#E8EEFC / #1F4FD8), JPG and TXT grey (#EEF0F3 / #3B4351). Folders use an accent outline folder icon.
- Category icon colors (white glyph on a 48 px circle): Images #12996A, Videos #D9603F, Docs #8A55D0, Music #D93A85, APKs #3E9B33, Bluetooth and downloads #0B8FC7, Archives #C97A14, More #D93A3F.

## Navigation
- Phone: bottom bar with 4 tabs: Browse, Recent, Transfers (blue count badge for pending incoming files), Settings. No floating action button; "New folder" lives in the Browse overflow menu.
- Tablet: left sidebar (220 px) with Locations (Internal storage, SD card, Cloud and network), Pinned, Library (Recent, Transfers with badge, Large files, Archives, Trash), then a storage meter and Settings at the bottom.
- Favorites become "Pinned". Trash, Large files, Archives and Operations and undo are Tools, not top-level tabs.

## Screen 1: Home (phone, 390 x 844)
1. Title "Files" with a theme toggle on the right.
2. Search field with a leading magnifier icon.
3. Storage card: "Internal storage", "41.2 GB free", a segmented usage bar (Images, Videos, Docs, Other) filling 68%, "86.8 GB used of 128 GB", and a dot legend.
4. "Pinned" (with a "Manage" link): a 4 x 2 grid of round colored category shortcuts with labels. Images and Docs show a red new-items dot. Order: Images, Videos, Docs, Music, APKs, Bluetooth and downloads, Archives, More.
5. "Tools" card with four rows, each with a 32 px accent-soft icon tile, title, subtitle and chevron: Large files (over 1 MB, largest first), Archives (ZIP, TAR.GZ, 7z), Operations and undo (job queue and journal), Trash (restore or empty).
6. "Recent" with a "View all" link: file rows with a type chip, name, and "date, size".

## Screen 2: Folder browser with selection (phone)
- Top bar turns accent-soft: close (x), "3 selected" with "6.8 MB total" beneath, "Select all", overflow menu (Rename, Bulk rename, Properties).
- Breadcrumb row (Internal / Documents / Reports) with a **Copy path** text button with an icon on the right, copying the full path of the current folder and confirming with a snackbar.
- Sort row: "Name" with a direction arrow, plus a list/grid toggle.
- File rows (56 px): checkbox, folder icon or type chip, name, meta ("2.4 MB, 12 Dec" or "12 items"). Selected rows use the selected-row color.
- Bottom action bar with labels: Copy, Move, Compress, Send, Trash (Trash in destructive red).

## Screen 3: Tablet workspace (1024 x 720)
- Sidebar as described above.
- Main pane: tab strip (open folders with close buttons and a new-tab button), toolbar (back, forward, breadcrumb, **Copy path** button, split-view toggle, grid toggle), table with sortable columns Name, Modified, Size, 40 px compact rows with type chips, and a status bar ("7 items, 1 selected").
- Right inspector (260 px): file preview tile, name and type, primary "Open" plus secondary "Send" buttons, and a Properties list (Location, Modified, Size, SHA-256 "Compute checksum").

## Other screens to design with the same system
Transfers (incoming with Accept and Decline, nearby devices with a visibility toggle: Off, Trusted, Everyone), Trash (Restore all, Empty trash with an inline confirmation), Settings (theme, list density, default sort, hidden files, thumbnails, network locations), Quick Preview (full screen, info toggle), and modals for New folder, Bulk rename, Conflict (Replace, Keep both, Skip), Folder picker, Compress, and Properties.

## Behavior notes
- Light theme first; dark theme must reuse the same tokens, with the accent lightened for contrast.
- Every icon-only button has an accessible label. Text contrast is at least 4.5:1. Do not rely on color alone for status.
- Respect reduced-motion settings. Keep animations to short fades and slides.
