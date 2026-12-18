# Screen 09 — Archives as folders

**Surfaces:** archive browser (virtual read-only folder), password dialog, archive loading/error/limits states, Extract dialog (destination + options + conflict policy), extract progress sheet, extract result snackbar. Creation/editing of archives is out of v1 scope.
**Supported formats (from `rfa-archive` scope):** ZIP, 7z, TAR and compressed TAR (gz/zst/xz/bz2), RAR (read), ISO/UDF (read); single-file compression streams are previewed/extracted, not browsed as folders.
**Entry:** open any archive file from browser list/grid or preview; shared-axis navigation pushes archive root as a virtual folder. **Tokens:** shared shell + `accentText` (archive glyph), `warningSubtle/warningText`, `dangerSubtle/dangerText`, `accentSubtle/onAccentSubtle`, `surfaceSunken`, `outline`, `outlineStrong`, `focusRing`, `skeletonBase`, `radius.sm/md/lg`, `elevation 1/3`, motion `sharedAxis 200`, `sheetEnter 220`, `dialogEnter 160`, `press 120`, type `headlineSmall/titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium`.

## A. Archive browser wireframe (phone 360 × 640)

```
┌──────────────────────────────────────────┐
│ [back] backup_2026-03-01.tar.zst  [search][more]│ 56: archive glyph + archive name
│──────────────────────────────────────────│
│ [info] Read-only archive · 248 items      │ inline banner 48? accentSubtle
│──────────────────────────────────────────│
│ [arch] project-assets/                   │ row 56 compact
│         Folder · 14 Mar 2026             │
│ [img]  cover_photo.jpg                   │
│        2.4 MB · 14 Mar 2026              │
│ [doc]  README.md                         │
│        3 KB · 14 Mar 2026                │
│ [doc]  LICENSE                           │
│        1 KB · 14 Mar 2026                │
│ [glyph] release/                         │
│         Folder · 12 Mar 2026             │
│ ...                                      │
│                                          │
│ [ Extract all ]  ← bottom action bar 56  │ tonal/filled button 48
└──────────────────────────────────────────┘
```

- **Navigation:** tapping an archive file opens its root as a virtual folder using the shared-axis forward transition; breadcrumb appends the archive segment (`Internal storage › Download › backup_2026-03-01.tar.zst › photos`); archive name in app bar `titleMedium` truncated, with archive glyph (`accentText`). Back returns to the containing folder. Archive root and inner folders behave like folders; files tap → Quick preview (Screen 11) reading entry bytes through `rfa-archive` off UI thread.
- **Read-only contract:** no FAB, no Rename/Delete/Move/New folder inside archive. Long-press on entry opens context menu sheet: `Preview`, `Extract…` (extract this item), `Details`; no mutating actions. Top bar `more` menu: `Extract all`, `Archive details`, `Open containing folder`.
- **Bottom action bar (56 dp):** persistent in archive browser: summary text `Read-only` (`bodySmall muted`) + `Extract all` tonal button 48 dp (fills remaining width or inline-end; on selection mode bar replaced by selection bar with `Extract 3 items` action). On compact 360 dp: `[Read-only archive] [Extract all]` fits (text truncates first). Hidden when an error prevents listing.
- **Archive info line:** under app bar a 48 dp? Use 40 dp non-interactive info strip? Avoid non-48 target issue since not interactive; text `Read-only archive · 248 items` with `info` glyph in `accentSubtle`/`onAccentSubtle`, padding 12 dp inline, min-height 32 dp, 1 dp outline bottom. Item count appears after `ListingDone`; during loading show `Opening archive…` + indeterminate 4 dp line.
- **Search inside archive:** top bar search icon opens Search screen scoped to archive (`in backup_2026-03-01.tar.zst`), filtering entries already listed / archive listing query (no global index inside archives; direct scan of archive entries). Empty/error states same as Search (Screen 10).
- **Sorting:** Sort & view sheet limited to Sort by Name/Modified/Size/Type, Ascending/Descending, Folders first; `Show hidden files` not applicable; View List/Grid both supported (thumbnails for images inside archive if memory allows; otherwise type glyph placeholder — WP-6/WP-11 decide; UI shows glyph placeholder fallback). `Extract all` stays.

## B. Password-protected archives

- If listing or opening an entry requires a password (ZIP ZipCrypto/AES, 7z header/file encryption, RAR encrypted), show centered **Password dialog** (dialog component): lock glyph in `accentSubtle` badge; title `This archive is password-protected`; body `Enter the password for backup_2026-03-01.tar.zst. Passwords stay on this device.`; 48 dp password field with 48 dp show/hide eye toggle; checkbox? no; actions `Cancel` (text) / `Unlock` (filled). On submit: in-button `Unlocking…`; wrong password inline error `Incorrect password. Check it and try again.` with `error-circle`; dialog stays open, field kept, select-all? Field content preserved; no attempt counter/lockout (local archive). Cancel returns to previous folder with snackbar? No snackbar; list unchanged. For header-encrypted 7z, dialog appears before archive listing; for entry-encrypted ZIP, dialog appears when previewing/extracting that entry (title `Enter password for “secret_notes.txt”`, context archive name).
- Password is held in memory only for the session/job and never persisted or logged; clearing on archive close. `Unsupported` encryption (e.g., unsupported algorithm) error: `Couldn't open this archive` / `This archive uses encryption RustyFiles can't read.` / `Close`.
- Archive with encrypted names shows generic lock empty? If names unreadable until password, dialog precedes listing; if directory is partially encrypted, entries that can't be read show inline `lock` badge? Keep: error row? Use error state if listing fails with typed password error.

## C. Extract dialog

```
┌──────────────────────────────────────────┐
│ Extract 248 items? no — title: Extract 248 items │ headlineSmall? use titleLarge 20/28 500
│ From backup_2026-03-01.tar.zst            │ bodySmall muted, bidi-isolated
│ Destination                               │ labelMedium muted
│ ┌────────────────────────────────────┐   │
│ │ Internal storage / Download /      │   │ destination field-like row 48
│ │ backup_2026-03-01                  │   │ + [Change] text button 48
│ └────────────────────────────────────┘   │
│ [x] Keep folder structure                 │ switch row 48 (default on)
│ Conflict policy                           │ labelMedium
│ (•) Ask for each conflict                 │ radio 48 (default safe)
│ ( ) Replace existing                      │
│ ( ) Keep both (add number to name)        │
│ ( ) Skip existing files                   │
│ [info] 248 items · 1.8 GB will be written │ summary bodySmall muted
│                        Cancel  Extract    │ buttons 48
└──────────────────────────────────────────┘
```

- **Default destination:** sibling folder named after the archive without its extension: for `Download/backup_2026-03-01.tar.zst` → `Download/backup_2026-03-01/`; for `project-assets.zip` → `Download/project-assets/`. Created on start if missing (with confirmation implied by the dialog). `Change` opens destination picker (§7A) with folder rows 56 dp and `Choose this folder` button; destination must not be inside a read-only location; if target exists, show its name in field and merge (conflict policy handles files).
- **Keep folder structure** switch default on: off extracts all top-level files/folders directly into destination? For nested selected folders, flattening can collide; spec: off strips the selected top-level folder prefix(es) but keeps relative structure inside chosen folders; if flattening produces duplicate names, conflict policy applies.
- **Conflict policy:** radio list 48 dp rows; `Ask for each conflict` default (dialog will show conflict dialog during extraction), or preset policy applied silently for the whole job. `Keep both` uses auto-numbering `name (2).ext` (protocol/archive collision rule; consistent with key `rename_new` upstream).
- **Zip-slip / unsafe paths:** handled by backend (paths validated, links skipped, write cap); UI shows `Some entries were skipped` in result summary if backend reports skipped entries (`Unsupported`/symlink). Never invent skipped counts; show only when provided by job result.
- **Header:** title singular/plural `Extract 1 item` / `Extract 248 items` (or `Extract “photos”` when extracting one folder? Use `Extract 3 items`); body `From project-assets.zip`.
- States: default; pressed/focused; disabled (`Extract` disabled when destination invalid/read-only or size exceeds available space when known with inline warning); loading (`Extract` in-button `Preparing…` if destination check/listing takes time; dialog closes into progress sheet); error (inline `dangerText` row above buttons: `Not enough free space in Download. Choose another destination.` / `This folder is read-only. Choose another folder.` / `Couldn't create the destination folder.`); permission revoked (Revoked permission card replaces form fields; actions `Grant access` / `Cancel`); empty (archive with 0 entries cannot show Extract; bottom bar hidden, empty state `This archive is empty`); archive error (see D).

## D. Archive loading, empty, error and limits states

| State | Behaviour / visual |
| --- | --- |
| Loading (opening archive) | Top bar shows archive name + glyph; 6 row skeletons; status strip `Opening archive…` with 4 dp indeterminate line; no blocking full-screen spinner. Large archive first entries appear progressively if backend streams; otherwise skeleton until ready. |
| Empty archive | Empty state with geometric archive-box illustration: `This archive is empty` / `It contains no files or folders.`; no Extract button; back returns. |
| Corrupt / unsupported | Error state: `Couldn't open this archive` / `The file may be damaged or in an unsupported format.` / `Retry` (text? filled `Retry`) + `Open in another app` (text; system hand-off if any app can handle MIME) — no crash. Unsupported encryption covered in B. |
| Memory / limits | If archive needs more memory than available (backend `ArchiveLimits`), error: `This archive is too large to open here` / `It needs more memory than is available on this device. You can still open it on a computer.` (no Retry loop) + `Close`. For extraction write cap exceeded: progress error `Extraction stopped` / `This archive is larger than the extraction limit. Extract a smaller folder instead.` + `Close`. |
| Permission revoked | Revoked permission card replaces content; archive can't be read; actions `Grant access` / `Close`. |
| Error while browsing inner folder | Inline error state inside archive: `Couldn't open this folder` / `The archive entry may be damaged.` / `Back`? Use `Retry` + `Back to archive root`. |
| Scanning / index | Archive contents are not in the name index; archive search shows direct-scan notice `Searching inside backup_2026-03-01.tar.zst` (no index). |
| Low storage | On opening archive no storage needed (read-only). Extract dialog checks free space if known and blocks with warning; mid-extract `OutOfSpace` → progress error `Extraction stopped` / `Not enough storage in Download. Free up space and try again.` / `Retry remaining` (if backend supports resume from entry boundary) or `Close`; completed entries remain. **Verify pause/resume with WP-5** — extraction spec guarantees Cancel; Pause appears only if archive worker supports pausing (otherwise omitted, not disabled). |

## E. Extract progress

Uses the shared progress sheet (§7D): title `Extracting project-assets.zip`; status line `Extracting photos/IMG_20260314_142233.jpg · 84 of 248`; metrics `412 MB of 1.8 GB` (speed/time only when reported by backend); 4 dp determinate bar. Controls: `Pause`/`Resume` only if backend supports pause; `Cancel` always. Cancel confirmation if entries already extracted: `Stop extracting?` / `84 items already extracted will be kept. The current file will be removed.` / `Keep extracting` / `Stop`. Conflict dialog during extraction when policy is Ask: same conflict dialog component (`Keep both` default for extraction? Safe default `Skip this file`; Keep both shows new name); `Apply to all N remaining conflicts` supported. Completion: sheet shows success state `Extracted 248 items` + `Open folder` (destination) / `Done`; snackbar after close: `Extracted 248 items to Download/project-assets` [OPEN] (plain? [OPEN] action 8 s). Failures: partial summary `Extracted 240 of 248 items` / `8 items were skipped` or reason list; `Retry failed` only if backend can retry safely (re-run would collide; conflict policy handles? Simpler: action `Open folder` + `Close`; no retry for partial extract unless backend exposes it — mark verify WP-5). Permission revoked mid-extract: pause job, show Revoked card copy + `Grant access` / `Stop job`; completed items remain.

## Copy strings

- Archive browser: `backup_2026-03-01.tar.zst`, `project-assets.zip`, `photos.tar.zst`; read-only strip `Read-only archive · 248 items`; `Extract all`; `Extract 3 items`; `Opening archive…`; menu `Extract all`, `Archive details`, `Open containing folder`; entry menu `Preview`, `Extract…`, `Details`.
- Empty/error: `This archive is empty` / `It contains no files or folders.`; `Couldn't open this archive` / `The file may be damaged or in an unsupported format.` / `Retry` / `Open in another app`; `This archive is too large to open here` / `It needs more memory than is available on this device. You can still open it on a computer.` / `Close`.
- Password: `This archive is password-protected` / `Enter the password for backup_2026-03-01.tar.zst. Passwords stay on this device.` / `Unlock` / `Cancel`; error `Incorrect password. Check it and try again.`; entry variant `Enter password for “secret_notes.txt”`.
- Extract dialog: `Extract 248 items` / `From backup_2026-03-01.tar.zst` / `Destination` / `Internal storage / Download / backup_2026-03-01` / `Change` / `Keep folder structure` / `Conflict policy` / `Ask for each conflict` / `Replace existing` / `Keep both (add number to name)` / `Skip existing files` / `248 items · 1.8 GB will be written` / `Cancel` / `Extract`; warnings `Not enough free space in Download. Choose another destination.`, `This folder is read-only. Choose another folder.`
- Progress: `Extracting project-assets.zip` / `Extracting photos/IMG_20260314_142233.jpg · 84 of 248` / `412 MB of 1.8 GB` / `Pause` / `Resume` / `Cancel`; cancel `Stop extracting?` / `84 items already extracted will be kept. The current file will be removed.` / `Keep extracting` / `Stop`; done `Extracted 248 items` / `Open folder` / `Done`; snackbar `Extracted 248 items to Download/project-assets` [OPEN]; partial `Extracted 240 of 248 items` / `8 items were skipped`; out of space `Extraction stopped` / `Not enough storage in Download. Free up space and try again.`
- TalkBack: archive strip reads `Read-only archive, 248 items`; entry row same as file list plus "inside archive"; Extract button label includes count or "Extract all items"; progress live region.

## Accessibility

- Archive browser rows use same row component semantics; read-only status announced on entering archive: `Read-only archive, backup_2026-03-01.tar.zst, 248 items.`
- `Extract all` is a button (not FAB); bottom action bar stays reachable after content via focus order; 48 dp.
- Password dialog: password field labelled `Password`; show/hide toggle label changes `Show password` / `Hide password`; error announced; `Unlock` disabled until non-empty? Keep enabled? Disable when empty with helper `Enter the password`; IME action `Done` submits.
- Extract dialog: radio rows expose checked; switches expose checked; destination field is a button opening picker (not editable text) with label `Destination: Internal storage, Download, backup_2026-03-01`; warnings announced politely; errors paired with glyph + text.
- Font scaling 200%: dialogs/bottom sheets scroll; radio rows grow; archive strip wraps to two lines (min-height grows) or truncates item count? Allow wrap; bottom action bar buttons grow via min-height 48 and stack if needed (Extract button remains >=48).
- Reduced motion: shared-axis archive open instant; sheets/dialogs instant; progress determinate updates directly.

## RTL behaviour

- Archive breadcrumb mirrors; archive glyph at inline start; bottom action bar summary at inline start (right), `Extract all` at inline end (left).
- Rows mirror glyph slot/name/columns; archive entry paths with `/` separators are bidi-isolated segments; file names/extensions isolated.
- Password dialog field LTR/RTL per password content (passwords are LTR-isolated, bullets neutral); eye toggle at inline end.
- Extract dialog: destination button text right-aligned, `Change` at inline end; switch thumb mirrors; radio rows mirror; actions `Cancel` / `Extract` reading order with `Extract` at inline end.
- Progress sheet bar fills right-to-left in RTL; numeric metrics LTR-isolated.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Top bar back / search / more | 48 × 48 dp | PASS |
| Archive rows / grid tiles | 56 dp / tile >= 112 dp | PASS |
| Bottom action `Extract all` / `Extract 3 items` | 48 dp tall | PASS |
| Password field / eye toggle / Unlock / Cancel | 48 dp field; 48 × 48 toggle; 48 dp buttons | PASS |
| Extract dialog destination button / Change / switches / radio rows | 48 dp each | PASS |
| Extract dialog Cancel / Extract | 48 dp tall | PASS |
| Progress sheet controls | 48 dp tall | PASS |
| `Open folder` / `Done` / `Close` | 48 dp tall | PASS |
| Snackbar `OPEN` | 48 dp tall | PASS |
| Error state `Retry` / `Open in another app` | 48 dp tall | PASS |
