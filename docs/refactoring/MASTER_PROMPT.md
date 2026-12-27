# RustyFiles for Android — Project Prompt

Owner's binding guide for coding agents, merged 27 December 2026 from the **Full Feature Build Guide** (P0–P14) and the earlier **Pre-Production Refactor Prompt** (owner-gated §9).

- **Product:** Android file manager in Rust, in the spirit of desktop `gelenmedya/rustyfiles` (repo `callofduty100p-web/rustyfiles-android`).
- **Goals, in order:** (1) low RAM and CPU use on the phone, (2) faster than other file managers, (3) complete. APK size matters less than these; when they conflict, the higher one wins.
- **Provenance:** the §1 snapshot was written from `main` (`4008522`) and `repair/autonomous-qa` (`d4bfa0d`) on 27 Dec 2026. **Current checkout (28 Dec 2026):** branch `repair/android-audit` (which integrates `repair/autonomous-qa`; merge to `main` pending owner/PR checks). Status since the snapshot: new `rfa-app` crate + worker-backed **read-only** real-storage mode in `rfa-ui` (browsing, real volume stats, bounded text preview, storage-permission gate); mutating actions stay blocked until device testing; `rfa-ui/src/storage.rs` and `android.rs` were dropped in favour of `rfa-app`; `rfa-ui` statically links `rfa-android` (single `librfa_ui.so`); logo/branding assets and adaptive/themed launcher icon added; `Bridge.java` is 263 lines. Re-check the code; trust the code over this file and report differences.
- **Precedence:** this guide governs build scope, order and done criteria. For an owner-requested refactor, §9 applies and no new features are built inside refactor phases.

## 0. How to work

1. Read `AGENTS.md`, `docs/AGENT_GUIDANCE.md`, `docs/CONTRACTS.md`, `docs/gates/G1.md`, then this file.
2. Re-check §1 against the code before using the snapshot.
3. Ask the owner §2 questions before the work they block. Never guess.
4. Do packages P0→P14 in order, one at a time unless §6 allows parallel work.
5. Keep the repo's ownership, change-request (`docs/cr/`) and report rules; preserve uncommitted work, existing UI and docs.

## 1. Starting point (historical snapshot 27 Dec 2026 on `main` — verify; see status above)

- Engine crates (`rfa-core`, `fs`, `ops`, `archive`, `thumb`, `index`, `preview`, `nearby`, `net`) exist with host tests.
- `rfa-ui` (Slint 1.19.1) on `main` is mostly demo data from `seed.rs`; `repair/autonomous-qa` adds real browsing/new folder/rename/text preview through `rfa-ui/src/storage.rs`, but uses blocking `std::fs` with no worker thread (breaks "UI never touches disk").
- Delete, copy, move, trash, archives, search, thumbnails and transfer in the app are not real yet on `main`.
- Java shim is ~310 lines (historical; current `Bridge.java` on `repair/android-audit` is 263 lines) (over the ~300-line G1 cap, Q2); launcher is `android.app.NativeActivity` (cannot receive activity results for the folder picker); release has no `[profile.release]`, no shrinking and uses the debug key; debug APK was 62.7 MB with two ABIs and a 20 MB arm64 `.so`; no real-device testing yet.
- Other gaps: Keystore methods in `rfa-android/src/jni_backend.rs` are "not yet implemented"; video thumbnails are a stub; index root persistence is a placeholder; journal fsyncs per entry; Slint needs NDK r30+ (r27 builds crash at start).
- **Confirmed owner decisions:** keep the Slint (Rust) UI; `.doc/.xls/.ppt` open in another app; `.docx/.pptx` get a simple in-app view (text, tables, pictures) plus "Open in another app"; OCR is a later separate download; video/audio use Android's built-in player, no bundled codecs; PDF viewing first, editing later; Android 10+ (API 29), direct APK install, royalty-free Slint licence (keep attribution); no cloud accounts, AI features, ads, tracking or required internet/account.

## 2. Ask the owner (do not decide these yourself)

| # | Question | Suggested answer | Blocks |
|---|---|---|---|
| Q1 | Merge `repair/autonomous-qa` into `main` and build on it? | Integrated into `repair/android-audit` (see status above); merging to `main` remains owner-gated | P0 |
| Q2 | Raise the Java limit? Player, PDF bridge, pickers and biometrics need more | Allow thin platform adapters; all logic stays in Rust | P1 |
| Q3 | Which phone can be used for testing (model, Android version)? | Any real arm64 phone | Every "done" claim |
| Q4 | Is 15 MB a hard limit for the arm64 release APK? | No, a warning only. RAM and speed come first | P0 |
| Q5 | Separate Android screens for video, HTML and PDF, outside Slint? | Yes | P8, P9 |
| Q6 | Read `.xls` cell values in-app with `calamine`? (also reads `.xlsx`/`.ods`) | Yes, values only | P8 |
| Q7 | Vault recovery: recovery password, recovery file, or none? | Recovery password | P13 |
| Q8 | Add `QUERY_ALL_PACKAGES` and install/uninstall permissions for the app manager? | Yes for direct APK; revisit for Google Play | P11 |
| Q9 | Are SMB, WebDAV and NFS worth their size? | SMB first, then WebDAV; NFS last | P12 |
| Q10 | Root access module? | Skip | P11 |
| Q11 | Which file managers must this app beat? | The one you use now, plus Files by Google and one full-featured app | P0 |

## 3. Rules

1. **Rust only.** All logic and state are Rust; Java/Kotlin only calls Android APIs. The UI thread never touches disk, network, hashing or image decoding. Long work runs on worker threads, reports progress and is cancellable.
2. **Stream files in chunks.** Never load a whole large file into memory.
3. **No silent overwrite, delete or ignored error.** Permanent delete always asks. Cross-volume moves delete the source only after the copy is verified; trash restore never overwrites. No fake data or buttons: unfinished features say "Not available yet".
4. **Use Android's own API first.** New libraries need a concrete reason, `default-features = false`, a passing `cargo-deny`, recorded size change, and a stable release at least two weeks old. Heavy protocols (SFTP/FTP etc.) sit behind cargo features. No new multi-thread async runtime outside `rfa-nearby` and `rfa-net`. Every new crate, trait, layer or dependency needs a concrete reason.
5. **`unsafe` only in `rfa-fs` and `rfa-android`,** every block with a `// SAFETY:` comment stating its invariant. The one exception is the documented Slint `AndroidApp` pointer bootstrap in `rfa-ui::android_main` (`#![deny(unsafe_code)]` + local `#[allow(unsafe_code)]` with a `// SAFETY:` comment). No panic may unwind across a foreign boundary; `catch_unwind` needs `panic = "unwind"` (do not set `panic = "abort"` unless proven unnecessary). Run Miri where code allows; audit with `cargo audit`/`cargo deny`.
6. **Log bugs separately.** If you find a data-loss or security bug, stop and report it at once before continuing.
7. **Test only on generated data** in a disposable directory/emulator for destructive operations. Cover interrupted copy/move/delete, full storage, collisions, removed volumes, permission revocation, process death, symlink loops, non-UTF-8 and very long names, deep trees, 0-byte and >4 GB files, hostile archives, and archive path traversal/unsafe links/expansion limits/nesting depth.
8. **Never report a number or passed check you did not measure or run.** Name the device; label emulator numbers as emulator numbers. Show the command and result.
9. **Never force-push, rewrite history, merge, or push the default branch without explicit approval.** Never print or commit secrets or signing keys; the release key stays outside git.
10. **Follow the RustyFiles visual identity** (`docs/design/DESIGN_BRIEF.md`, `.opencode/skills/ui-design`): rust-orange accent, warm neutrals, dense professional file-manager layout, real states, 48 dp targets. No generic template, placeholder copy, emoji icons or scroll-time animation.
11. **Release readiness** must be checked against current official Android/Play documentation, citing what was checked: target API level, 16 KB memory page support for native libraries, all-files access eligibility/declaration, foreground service types for long transfers, required ABIs, signing, native crash symbols.

## 4. Architecture

Keep the existing workspace; do not reorganise into the spec's folder tree.

```text
Slint screens (rfa-ui)
   | commands (bounded channel)         ^ events (batches, progress, errors)
   v                                    |
Engine controller (NEW: crates/rfa-engine, worker threads)
   |-- rfa-core     listing, sorting, tabs
   |-- rfa-fs       DirectFs, SafFs, volumes, watchers
   |-- rfa-ops      copy, move, trash, undo, journal
   |-- rfa-archive  rfa-thumb  rfa-index  rfa-preview  rfa-nearby  rfa-net
   |-- rfa-docs     (NEW: document readers)
rfa-android (JNI) <-> small Java adapters
```

- Adding `rfa-engine` and `rfa-docs` needs a change request.
- Every command carries a generation number and `CancelToken`; drop events from old generations. New navigation cancels the previous listing.
- Return to Slint with `slint::invoke_from_event_loop`. Feed lists through a virtual model reading the `rfa-core` arena; never copy names per row.
- Every storage provider implements `FsBackend` and reports capabilities (rename, random read, watch); hide actions a provider cannot do. Never assume a content URI has a file path.
- **Viewer registry:** `detect(name, first_bytes, mime) -> ViewerKind` lives in one place; a new format must not change the explorer.

### Low RAM and CPU requirements

### Smooth scrolling (explicit feature)

- **Virtualized lists everywhere:** file/folder lists, search results and collections render through Slint `ListView` or an arena-backed virtual model; only visible rows plus a small buffer are instantiated. Never build thousands of row elements inside a `ScrollView`/`VerticalLayout`.
- **Touch feel:** kinetic fling with stable fixed row heights, no layout thrash, no jank when scrolling while thumbnails/listing events arrive; cancel or throttle thumbnail/preview work during fast flicks.
- **No UI-thread I/O:** scrolling never touches disk, network, hashing or decoding; row data is precomputed in the view-model and only redrawn on real changes.
- **State and accessibility:** keep scroll position per tab/folder; expose a real Smooth scrolling setting only if it has an observable effect; honour the system reduced-motion preference; keep 48 dp touch targets.
- **Target:** 60 FPS with < 1% janky frames on a mid-range phone for a 10,000+ entry folder (measure with Perfetto frame timing in P0/P1/P3/release).

- Load nothing until used: no document, archive, network, transfer or index code runs at start.
- No background service, timer or polling while idle; indexing/scans only when the user allows.
- Free buffers when a viewer/screen closes; video and PDF screens release memory on exit.
- One shared, small worker pool sized to the phone — not one pool per feature. Start network runtimes on first use and stop them after.
- List names first; read size/date/thumbnails only for visible rows unless sorting needs them.
- Redraw only on change; send listing events in batches.
- Decode images at the displayed size, never full size for thumbnails.
- Drop thumbnail/listing/preview caches on low memory; cancel all work for a screen as soon as the user leaves it.

### Build settings (P0) — measure speed, RAM and size after each step

```toml
# root Cargo.toml
[profile.release]
opt-level = 3        # try "s" for cold crates; keep only if speed does not drop
lto = true
codegen-units = 1
strip = true
```

- Ship an arm64-only release APK; keep x86_64 for emulator builds only.
- Enable R8 with keep rules for every class/method called from Rust.
- Put SFTP/FTP and other heavy protocols behind cargo features.
- Add a CI check that reports APK growth.

## 5. Work packages

Each package ends with host tests, `clippy -D warnings`, an Android build, a device check (or "not verified on device"), and a note in `docs/wp/`.

### P0 — Baseline
Merge the repair branch (Q1); run all tests. Add release settings and a real release key kept outside git. On a device (Q3) record cold start, memory (PSS), CPU use and APK size; measure competing file managers (Q11) the same way (§7).

**Accept:** release APK installs and opens; baseline numbers written down.

### P1 — Connect screens to engines (§1, §25, §36) — first
Create `rfa-engine`; move file access from `rfa-ui/src/storage.rs` to worker threads; split `store.rs` into one module per feature; replace `seed.rs` screen by screen (keep it only for host screenshots). Add `RfaActivity extends NativeActivity` to receive activity results. Onboarding with a visible "Grant access" button, denied state, and SAF folder picker with persisted permission (the `repair/android-audit` branch already adds a read-only real-storage permission gate; SAF picker, `RfaActivity` results and real mutations remain to be wired). Volumes (internal, SD, USB OTG, SSD/HDD): detect, mount state, capacity, free space, filesystem if known, "safe eject" via system storage settings. MediaStore/document provider/content URIs. Clear message for restricted folders.

**Accept:** real internal/SD folders list in batches; a 100,000-file folder scrolls smoothly at 60 FPS using virtualized rows (only visible rows instantiated); leaving a folder cancels its listing.

### P2 — File operations, trash, operation centre (§2, §29, §32)
- **Operations:** create file (any extension), folder, nested folders; rename; copy, cut, paste, move, duplicate; permanent delete; trash, restore; share; open with; open containing folder; copy name/path/URI; in-app drag and drop; change extension with warning; keep modification time where possible.
- **Selection:** long press; all/none/invert/range; by extension, name pattern, size, date; files only/folders only; total size; batch actions.
- **Conflicts:** replace, skip, auto/manual rename, merge folders, apply to all, compare before replace; block copying a folder into itself; check free space; verify copy before deleting source across volumes; reject invalid names/characters.
- **Trash:** restore one/many with original folders/path, delete date, time left, retention period, size limit, empty, delete selected forever, excluded folders, restore conflicts, history, undo, crash recovery, reminders. Say permanent deletion cannot be recovered.
- **Operation centre:** active/queued/done/failed; per-item/total progress; current file, source, destination, speed, time left; pause, resume, cancel, retry; skipped files; error detail; notifications; concurrency limit and I/O throttle; history; reachable from every main screen.
- **How:** `rfa-ops` (`OperationsEngine`, `ConflictResolver`, `Trash`, `Journal`); add journal group commit; run long jobs in `JobService`. Android 15 limits `dataSync` services to 6 h/day — save state and stop on timeout.
- **Accept:** killing the app during a move loses no file; disk-full and SD-removal tests pass; undo works.

### P3 — Explorer (§3)
Breadcrumbs, editable address bar, back/forward/up, history, jump to path. Tabs: open, open folder in new tab, reorder, close, restore session, keep scroll position. Folder tree, sidebar, favourites, bookmarks, pinned, recent files/folders, frequent folders, home-screen shortcuts (`ShortcutManager`), A–Z fast scroll. Dual pane: side by side or stacked, own tabs/history, copy/move/drag between panes, synced navigation, compare, resize, landscape, tablet, foldable. Views: detailed/compact list, small/large grid, gallery, tree, columns, media timeline, table; column count, icon/thumbnail size, per-folder memory. All long list/grid views use virtualized rendering (Slint `ListView` or arena-backed virtual model) for smooth 60 FPS scrolling; sort by name, natural number, extension, MIME, size, modified/created/accessed where available, ascending/descending, folders/files first; group by date, type, size, extension.

**How:** `rfa-core` (`TabSet`, sorting, snapshots). Background tabs keep only path, scroll and selection. Draw only visible rows.

**Accept:** cached folder opens in under 100 ms; view/sort choices survive restart.

### P4 — Thumbnails, images, properties (§18, §21)
- **Formats:** JPEG, PNG, WebP, GIF, BMP, HEIF/HEIC, AVIF, SVG, TIFF, ICO, APNG, camera RAW where the device can decode it.
- **Viewer:** full screen, pinch/double-tap zoom, swipe, slideshow, rotate, flip, crop, resize, compress, convert, batch convert/resize/rename, compare, EXIF/GPS, strip metadata before sharing, dimensions, checkerboard, animation, timeline, filter by orientation/resolution, set wallpaper.
- **Properties:** name, extension, MIME, detected format, path, URI, exact/readable size, dates, volume, read/write/hidden, permissions, link target, folder count and recursive size, image dimensions, video length/size, audio tags, page count, archive entry count, MD5, SHA-1, SHA-256, SHA-512, compare hashes, copy one field, export.
- **How:** `rfa-thumb`, `rfa-preview`; Android `ImageDecoder` for HEIF/AVIF (Android 12+)/RAW; finish video thumbnails with `MediaMetadataRetriever`; hash with `sha2`, `sha1`, `md-5` in one streaming pass.
- **Accept:** memory stays within the cache limit while scrolling 5,000 photos; edits save a new file unless the user chooses overwrite.

### P5 — Search, analyzer, duplicates, cleanup (§13–§16)
- **Search:** current folder, recursive, all storage; name, extension, MIME, size, date, hidden, empty files/folders, hash; text inside documents, PDFs, Office files, archives; wildcard, regex, case option, AND/OR, exclusions; history, saved searches, suggestions, highlight, instant/incremental index, user-controlled background indexing, progress, cancel, rebuild.
- **Analyzer:** total/used/free; per-volume breakdown; charts, bars, treemap, sunburst, hierarchy, drill-down; recursive folder sizes; largest files/folders; oldest/recent; by category/extension; history, snapshots, compare over time; CSV/JSON export; show inaccessible space separately; cancel/resume/cache/incremental update.
- **Duplicates:** exact groups by size → partial hash → full hash (BLAKE3), ignoring names; similar images (resized/recompressed/screenshots) with `image_hasher`; similar video by sampled frames; preview, compare location/date, keep newest/oldest/preferred folder, select all but one, exclusions, reclaimable size, saved/incremental scans, move to trash; label "exact" and "similar" differently.
- **Cleanup:** large files, old APKs/archives, empty folders, zero-byte files, duplicates, old screenshots, recordings, downloads, large videos, reachable temporary files, leftovers, thumbnail caches; custom rules, exclusions, preview, space estimate; classes "safe", "review", "protected"; batch, trash-based, history, reminders.
- **How:** `rfa-index` for names (fix root persistence); document text search streams files on demand through `rfa-docs`, so build that after P8. Draw charts with Slint paths. Never auto-delete unknown files, app data or system folders.
- **Accept:** results appear while typing; every scan is cancellable; scanned totals match a test tree.

### P6 — Archives (§17)

| Format | Extract | Create |
|---|---|---|
| ZIP, ZIP64, 7z, TAR, GZIP, BZIP2, XZ, Zstd, TAR.GZ/BZ2/XZ/ZST | yes | yes |
| RAR, RAR5 | yes | no |
| CAB | where supported | no |
| Multipart | depends on format | depends on format |

Browse as folders; open/preview entries without full extraction; extract here/to folder/selected/batch; compress batch; passwords; AES-encrypted creation; level/method; split volumes; integrity test; ratio; add/remove/rename entries where possible; background jobs, progress, speed, time left; filename encodings; keep folders; cancel and clean partial output.

**How:** `rfa-archive`; verify and complete TAR.XZ/TAR.BZ2 creation and split output (WP-5 gaps); stream large entries (today an opened entry goes into memory); add CAB only if small.

**Accept:** round-trip tests per format; malicious-archive tests pass.

### P7 — Detection, text, code, hex (§4, §10–§12)
- **Text formats:** txt, text, log, nfo, diz, md, markdown, mdx, html, htm, xhtml, json, jsonl, xml, yaml, yml, toml, ini, cfg, conf, properties, env, gitignore, Dockerfile, Makefile, rs, py, js, ts, jsx, tsx, c, cpp, h, java, kt, go, dart, swift, php, rb, lua, cs, r, scala, css, scss, sass, less, sh, bash, zsh, bat, cmd, ps1, sql, srt, vtt, ass, ssa, tex, latex, bib, diff, patch, unknown text.
- **Detection:** MIME, magic bytes, missing/wrong extensions, text vs binary, zip-based documents, manual override, show format/encoding/signature, hex or external app as fallback.
- **Editor:** highlighting, line numbers, wrap, horizontal scroll, search, replace, regex, go to line, folding, indent guides, bracket match, language choice/auto-detect, tabs, copy all, read-only/edit, undo/redo, autosave, crash recovery, Save As, encodings (UTF-8, UTF-16, legacy via `encoding_rs`), LF/CRLF, large logs, tail mode, JSON format/validate, XML format, Markdown preview/source (`pulldown-cmark`), side-by-side compare.
- **Reader extras:** font, size, spacing, margins, light/dark/AMOLED/sepia, search highlight, select/copy/share, bookmarks, last position, recent, tabs, info panel, text-to-speech (`TextToSpeech`), orientation lock.
- **Hex:** hex + ASCII, offsets, search bytes, jump, select, copy, lazy loading, read-only.
- **How:** extend `rfa-preview`; read in windows with a line-offset index; colour tokens per visible line in view mode; Slint's editor cannot colour tokens, so edit mode is plain text with a device-measured size limit; HTML opens as source; rendered view uses a `WebView` with JavaScript and network off (Q5).
- **Accept:** a 1 GB log opens within the memory budget; saving never truncates the original on failure (write temp file, then replace where the provider allows).

### P8 — Documents (§4–§9)
Create `rfa-docs`: streaming readers over `zip` and `quick-xml`, returning pages or blocks lazily.
- **PDF:** Android `PdfRenderer`, render only visible pages. First release: vertical/horizontal, one/two pages, pinch, double tap, fit width/page, thumbnails, jump, page number, night mode, crop margins, password (API 35 or compat class where present), last page/zoom. Search/select/copy: framework API on API 35+, `PdfRendererPreV` on some Android 11–14 devices, otherwise show "Not supported on this Android version". Later (viewing first): outline, bookmarks, highlight, underline, strikethrough, drawing, notes, save/Save As, print, export/rotate/merge/split/reorder/extract/compress pages (candidate `lopdf`); keep the original unless the user chooses overwrite.
- **DOCX, ODT, RTF:** paragraphs, headings, basic styles/sizes, bold/italic/underline, tables, images, links, lists, headers/footers, outline, search, select, copy, reading mode, properties, "Open in another app". Page-layout mode, print and PDF export are **not** promised by the simple view — record as limits.
- **Sheets (XLSX, ODS, CSV, TSV; XLS only if Q6 yes):** sheet tabs, row/column headers, two-way scroll, zoom, select, copy, search all sheets, freeze panes, show formulas and cached values, sort, filter, basic cell, date/number formats, virtualised grid (`calamine` covers workbook formats).
- **PPTX, ODP:** slide list/thumbnails, full screen, swipe, jump, notes, images, search, text copy; exact layout and slide export to image/PDF are later limits.
- **EPUB, FB2:** chapters, contents, typography, progress, bookmarks, saved position, night/sepia, select, text-to-speech, images, reflow.
- **Legacy DOC, PPT (and XLS if Q6 no):** send to an external app via `RfaProvider` with a read-only grant.
- **OCR:** later as a separate add-on app the main app calls; do not put OCR data in the main APK or download native code into it.
- **Accept:** first page/block appears before the whole file is parsed; broken or huge files fail with a message, not a crash.

### P9 — Video and audio (§19, §20)
- **Video:** built-in/external player, thumbnails, full screen, speed, seek, gestures (seek, brightness, volume), embedded/external subtitles, audio-track choice, picture-in-picture, resume, history, playlists, rotation, frame capture, metadata (resolution, bitrate, codec, length, size), hardware decoding, local and network play.
- **Audio:** background play, play/pause/seek/skip, repeat, shuffle, speed, playlists, album art, tags and editing (`lofty`), group by artist/album/genre, notification and lock-screen controls, queue, sleep timer, bitrate, sample rate. MP3, AAC, FLAC, WAV, OGG, M4A, Opus, AMR where the device supports them.
- **How:** Java `PlayerActivity` (`MediaPlayer`, `SurfaceView`) and `PlayerService` (`MediaSession`, `mediaPlayback` foreground type). Queue/history live in Rust. Network play uses a random-access data source. If `MediaPlayer` cannot do a listed feature (e.g. some subtitles), report it and ask before adding Media3.
- **Accept:** audio continues after leaving the app; unsupported codecs offer an external player.

### P10 — Batch rename, compare, organise (§22–§24)
- **Batch:** rename, copy, move, delete, compress, extract, change extension; prefix, suffix, remove/replace text, regex, numbering, date/metadata names, upper/lower case, clean spaces/symbols; organise by extension/date/size; preview, conflict check, undo, saved presets.
- **Compare:** two files or two folder trees by name, size, date, hash; missing/changed/same/extra; side by side; added/removed lines; copy selected; preview sync; export.
- **Organise (rules only, no AI):** by type/extension/year/month/creation date; screenshots, camera, recordings, downloads; custom rules, virtual folders, multiple tags, labels/colours, collections, smart folders, favourites, recent/large collections, automation rules, preview before apply, exclusions.
- **How:** batch changes are `rfa-ops` jobs so undo works. Tags/rules live in one small versioned file or database keyed by path + size + time so moves can be reconciled.

### P11 — Android integration and app manager (§25, §31)
- **Sharing:** share one/many, receive shared files, handle view intents, system file picker.
- **Apps:** list, search, sort by name/size/install date; package, version name/code, dates, icon, metadata, permissions; launch, system info page, uninstall request, export APK and split APKs, share, browse/inspect APKs, find APK files, organise backups, install through the system installer.
- **How:** `PackageManager` through Java adapters (Q8). Full app sizes need usage access — explain before asking.

### P12 — Network and device transfer (§26, §27)
- **Network:** SMB, SFTP, FTP, FTPS, WebDAV, NFS where supported; discovery, manual servers, profiles, bookmarks; browse, upload, download, rename, delete, new folder, local/remote copies, streaming media, resume, timeouts, reconnect, speed, bandwidth limit, status, offline copies, secure passwords. Finish `rfa-net` (SFTP, FTP, FTPS), then implement Keystore methods. Candidates for new protocols: `smb`, `reqwest_dav`, `nfs3_client` (Q9), each an optional feature with size recorded. Warn that plain FTP sends the password unprotected.
- **Transfer:** local Wi-Fi to Android/Windows/Linux; browser receive page; QR pairing; temporary sessions; many files/folders preserving structure; pause/resume; speed, time left; checksums; encryption; receiver approval; expiry; history; Bluetooth/Nearby via share sheet. Wire `rfa-nearby` (QUIC, pairing code); QR with `qrcodegen`; browser page uses a small HTTP server with a one-time token (candidate `tiny_http`); self-signed browser certificate warning needs an owner decision on presentation.
- **Accept:** tested between two real devices and against real test servers; no internet needed.

### P13 — Privacy, vault, backup, sync (§28, §30)
- **Privacy:** app lock, biometrics, device credential, optional PIN/password, encrypted vault, auto-lock, Keystore, hidden previews in recents, optional screenshot block, encrypted export, password archives, private collections, explain permissions, local only. UI must say "hidden" is not "encrypted".
- **Vault design:** random key per file; AES-256-GCM (`ring`) in chunks; nonce never reused; chunk order and file end authenticated; file names encrypted; file keys wrapped by a master key protected by Android Keystore and (Q7) a password-derived key (Argon2id). Write and test the new file before touching the original; document recovery policy; have the design reviewed before release.
- **Backup:** manual/scheduled, full/incremental; internal/SD/USB/network; profiles, include/exclude, compression, encryption, verify, history, restore files/folders; one-way/two-way/mirror sync; detect changes/deletions; preview; conflicts; battery/network limits; export/import settings, bookmarks, rules.
- **How:** schedule with `JobScheduler`; keep a manifest of hashes per run; mirror/two-way deletions go to trash and need a preview.
- **Accept:** restore tests match byte for byte; tampered vault data is rejected.

### P14 — UI, settings, performance, release (§33–§35)
- **Home:** storage cards, chart, categories (Images, Videos, Docs, Music, APKs, Bluetooth/downloads, Archives, More), recents, favourites, shortcuts to analyzer, cleanup, network, trash, operations; sections can be rearranged.
- **Design:** follow `docs/design/` and `ui-design` skill; light/dark/AMOLED/system and accent colours; consistent icons, transitions, touch/haptic feedback, animated selection, action bar, floating button, menus, bottom sheets, collapsing bar, edge to edge, gesture navigation, landscape, tablet, foldable, font size, touch targets, screen reader, keyboard, reduced motion, smooth virtualized scrolling. Bottom tabs: Home, Files, Analyze, Tools, More.
- **Settings:** default screen, layout, sort; per-folder choices; hidden files; extensions; thumbnails/quality; size units; date/time format; theme, accent, font, animation, haptics; archive format/level; trash retention; cache/thumbnail limits; index; background/network use; storage access; default viewers/players; language; export, import, reset. Add each setting in the package that needs it; P14 completes the screen.

## 6. Order and parallel work

```text
P0 -> P1 -> P2 -> P3 -> P4
                         |-> P5 (document text search waits for P8)
                         |-> P6
                         |-> P7 -> P8
                         |-> P9
then P10 -> P11 -> P12 -> P13 -> P14
```

P5, P6, P7 and P9 may run in parallel (at most 4 agents) only after P1 splits the UI into separate modules. Contract and root-file changes merge one at a time.

## 7. Tests and targets

| Metric | Target (proposal until measured) |
|---|---|
| Cold start | under 1 s |
| Cached folder | under 100 ms |
| Scrolling | 60 FPS; < 1% janky frames; virtualized rows only |
| Large folder | 100,000+ entries, no freeze |
| Memory with 100,000 files | 60 MB or less |
| Idle memory | 35 MB or less |
| Copy | memory does not grow with file size |
| Idle CPU use | about 0% |
| arm64 release APK | about 15 MB, warning only (Q4) |

**Beating other file managers:** use the same phone, files, Android version and release build; run each test at least 5 times and report the median. Cold start until the list is visible (screen recording/Perfetto); open 10,000- and 100,000-file folders (tap to full first screen); scroll smoothness (Perfetto frame timing); RAM idle / large folder / after 10 minutes (`adb shell dumpsys meminfo <package>`); CPU idle/scan/copy (Perfetto or `adb shell top`); copy/search/unzip time on the same files. **Accept:** less RAM and faster than each chosen app; list and fix every loss before adding features. Run after P1, P3, P5 and at release.

- Unit tests per crate; integration tests on temporary trees and `rfa-mock`; benchmark hot paths and keep baselines in `bench/`.
- Fixtures: Unicode and very long names, symlink loops, 0-byte and >4 GB files, corrupt/hostile archives and documents.
- Fault tests: disk full, permission removed, SD removed, app killed mid-job, network lost.
- Device tests: Android 10, 14 and 15+ where available.

## 8. Done means

A feature is done only when the engine works, the screen is connected to it, errors and unsupported cases are handled, tests pass, size and speed are recorded, and it was tried on a real device. Without a device, mark it **"built, not verified"**.

Report after each package:

```text
Package / branch / commit:
Features done (spec section):
Features not done, and why:
Commands run and results:
APK size before -> after:
Device tested (or "none"):
Questions for the owner:
```

At release, check spec sections §1–§39 one by one. §37 (stages) is replaced by P0–P14; §38 (rules) by §3 and §8 here. List every limit openly.

## 9. Refactor program (owner-gated)

Use only when the owner requests a refactor. Stage 1 deliverables live in `docs/refactoring/` (`AUDIT`, `ARCHITECTURE`, `MIGRATION`, `BASELINE`, `RISKS`, `PROGRESS`). Pre-production policy: internal APIs, module layout and storage schemas may change only with owner approval — list cost and migration path, and first ask whether testers hold data (favorites, trash, settings, transfer queue) that must survive.

- **Stage 1 — Audit and design:** no production code changes and no commits. Audit repo (branches, CI, secrets, licences), Rust (crates, features, unsafe, panics, locks, channels, unsafe blocks), JNI boundary, Android (manifest, lifecycle, services, storage, packaging, R8, ABIs, signing), and structure (god files, duplication, dead code). Record baseline on a named device with a release build: fmt/clippy/tests/Android build+lint, cold start, idle/peak memory, APK and per-ABI library size, 10k-file listing, tree scan, large copy, scroll jank. Propose a target design with host-testable core, Android adapter owning JNI, non-blocking UI and inward dependencies; write the six docs above. Stop for owner approval.
- **Stage 2 — Adversarial review:** a fresh reviewer tries to break the plan: missing features/callers/permissions/lifecycle paths, abstractions adding copies or allocations, phase order/revertability, untested behavior. Simplify, update docs and write `REVIEW.md`. Stop for owner approval.
- **Stage 3 — Incremental refactor:** each approved phase gets branch `refactor/<phase>-<name>` and one draft PR; the owner merges. Characterization tests first; move/extract before rewriting (temporary adapters allowed); run baseline checks plus affected benchmarks (median regression over 5% blocks unless the owner accepts); self-review the diff; update `PROGRESS.md`; PR states what/why, commands and results, before/after numbers, risks and how to revert. Stop after each phase. No new features, UI redesign, language/framework migration or dependency upgrades inside refactor phases; log bugs separately.
- **Definition of done:** baseline behavior preserved; CI builds, lints and tests every pull request; dependency rules hold with no cycles; performance, memory and size compared with baseline; unverified items, limits and debt listed in `FINAL_REPORT.md`.

## 10. Parallel sub-agents

- Audit work may run read-only in parallel, split by Rust core, boundary, Android platform and build/CI.
- Implementation runs in parallel only for approved packages/phases with no shared files and no ordering dependency, each in its own worktree and branch.
- One lead owns `Cargo.toml`, `Cargo.lock`, the manifest, Gradle files, shared interfaces and `docs/refactoring/`. Freeze interfaces before splitting work; the lead verifies the combined result.
