# Screen 11 — Quick preview

**Surfaces:** image preview (zoom/pan), text/code viewer, archive contents preview, system hand-off card for audio/video/PDF, loading/error/large-file states. Preview reads bytes off the UI thread (WP-11); the UI shows bounded placeholders and never blocks.
**Entry:** tap a file in browser list/grid, search result, Trash row (if readable), or archive entry. **Exit:** back returns to previous list with scroll/selection preserved. **Tokens:** `previewCanvas` (#12100E), `onPreview`, `onPreviewMuted`, `surface`, `surfaceRaised`, `surfaceSunken`, `onSurface`, `onSurfaceMuted`, `outline`, `outlineStrong`, `focusRing`, `scrim`, `accent`, `onAccent`, `accentSubtle`, `onAccentSubtle`, `accentText`, `dangerSubtle`, `dangerText`, `danger`, `skeletonBase`, `radius.sm/md/lg`, `elevation 3`, motion `enter 180`, `exit 120`, `press 120`, `selection 140`, type `titleMedium/bodyLarge/bodyMedium/bodySmall/labelLarge/labelMedium/codeSmall`.

## A. Image preview wireframe (360 × 640; canvas fills screen under controls)

```
┌──────────────────────────────────────────┐
│ [back] IMG_20260314_142233.jpg   [open][⋮]│ 56 overlay on previewCanvas
│  onPreview text; scrim behind top bar    │
│                                          │
│                                          │
│        ┌──────────────────────┐          │
│        │                      │          │
│        │   [photo zoomed 2x]  │          │  previewCanvas #12100E
│        │   pinch / pan        │          │  image bounds-fit at 1x
│        │                      │          │
│        └──────────────────────┘          │
│                                          │
│                                          │
│ [−]  [fit]  [+]          2.0×            │ bottom controls 48 each
│──────────────────────────────────────────│ scrim/fade? flat previewCanvas
│ IMG_20260314_142233.jpg                  │ bodyMedium onPreview
│ 4032 × 3024 · 4.2 MB · 14 Mar 2026, 14:22│ bodySmall onPreviewMuted tabular
└──────────────────────────────────────────┘
```

- **Canvas:** `previewCanvas` (#12100E, same in light/dark) edge-to-edge including under status bar inset; top app bar 56 dp and bottom info bar 72 dp (min; grows) are flat translucent? No glassmorphism — use solid `previewCanvas` with top/bottom 1 dp hairline `onPreview` at 16% opacity; controls `onPreview` 48 dp targets; file name `titleMedium onPreview` end-ellipsis; `open-external` 48 dp (`Open with`) and `more-vertical` 48 dp (menu sheet: `Details`, `Open containing folder`? menu sheet on previewCanvas? Use standard surfaceRaised sheet).
- **Zoom/pan:** initial fit-to-screen (1.0× fit scale; indicator `Fit`), pinch-to-zoom 1×–8× (design range), pan when zoomed; double-tap toggles fit ↔ 2.0× around tap point; bottom-left `[−]` 48 dp, `[fit]` 48 dp, `[+]` 48 dp; trailing zoom readout `1.0×`, `2.0×` tabular `onPreviewMuted`. Buttons disabled at limits (dimmed 38%? use `onPreviewMuted` with disabled state and TalkBack disabled). Pan/zoom respond at touch refresh; nothing animates during pan; double-tap zoom animation 180 ms standard, reduced motion instant. Image decoding uses downsampled bitmap fitted to viewport with memory cap; full-resolution decode only when zoomed and within cache budget (WP-6/WP-11 verify; UI shows low-res preview while high-res tile loads? Show fit bitmap immediately; zoomed detail may show slight blur until loaded; no spinner overlay).
- **Image loading:** while bitmap loads, `previewCanvas` with centered 32 dp image glyph in `onPreviewMuted` and 4 dp indeterminate bar at top of content? Use a 120 × 12 dp skeleton block? On dark canvas use `skeletonBase`#2A2520 blocks: 1:1 or aspect placeholder + `Loading IMG_20260314_142233.jpg` text `onPreviewMuted`; no flash. When loaded, fade 120 ms (no slide). Error: center card: `error-circle` in `danger`? On dark canvas use `danger` (#FF8A80 in dark theme passes 7.43+ on preview? Check tokens contrast check only dark? previewCanvas shared; dark danger on previewCanvas contrast: #FF8A80 vs #12100E likely high; light theme danger #B42318 vs #12100E low! Use `danger` from dark theme? Preview always uses dark preview surface, so consume **preview-specific** tokens: `onPreview`, `onPreviewMuted`, and status tones from dark theme? Better define preview error using `onPreview` text + `danger` from respective theme? Light theme danger #B42318 on #12100E fails. Avoid theme mismatch: error icon uses `onPreview` with `error-circle`; error text `Couldn't load this image` / `The file may be damaged or in an unsupported format.` in `onPreview` / `onPreviewMuted`, buttons on preview canvas: filled `accent` from active theme? In light theme accent #C24C18 on #12100E contrast ~3.1? Not checked. Hmm preview controls need contrast against previewCanvas independent of theme. Let's define preview-specific button tokens? Tokens currently only `onPreview`, `onPreviewMuted`, `previewCanvas`. We can specify buttons on preview surfaces use **dark theme accent** tokens? But WP-9 tokens would need preview-specific action tokens. Maybe simpler: put error/empty state as a **light/dark theme `surfaceRaised` card** over previewCanvas (contrast verified in both themes). Use cards/sheets on `surfaceRaised` for errors/empty/hand-off; overlay controls on canvas use `onPreview` / `onPreviewMuted` only (verified 16+ and 7.9+ on previewCanvas). For buttons on canvas (zoom, open) use icon buttons with `onPreview` icon; filled actions live inside surfaceRaised sheets/cards. `open-external` icon is plain icon button. Good. Error state: centered `surfaceRaised` card (radius 12, padding 24, max width 320): `error-circle` in `dangerText` (verified on surfaceRaised 8.5+/7.6+), title `Couldn't load this image`, body muted, buttons `Retry` (filled) / `Open with` (text). That resolves contrast cleanly. Bottom info bar stays on canvas with `onPreview`/`onPreviewMuted` (verified contrast 15+ and 7.9+ on previewCanvas). 
- **System hand-off** also uses a `surfaceRaised` card centered on previewCanvas (see C).
- **Info line:** name + `4032 × 3024 · 4.2 MB · 14 Mar 2026, 14:22` (dimensions only when known; otherwise omit). Top bar title truncates; info line full name? Info bar name can wrap to 2 lines at 200% (min-height grows) or truncate with full name in TalkBack; spec wrap 2 lines.

## B. Text / code preview wireframe

```
┌──────────────────────────────────────────┐
│ [back] Ferry_log.txt      [wrap][open][⋮]│ 56 on previewCanvas
│──────────────────────────────────────────│ hairline onPreview 16%
│ 1  # Ferry transfer log — 14 Mar 2026    │ codeSmall 13/18 mono
│ 2  14:22:08  Sent 12 files to Pixel 8    │ onPreview
│ 3  14:22:09  Verified 12 checksums       │ line numbers onPreviewMuted
│ 4  14:22:10  Transfer complete           │ horizontal scroll or wrap
│ 5                                        │
│ ...                                      │
│                                          │
│ [info] Preview truncated — file is larger │ info banner above info bar
│ than the preview limit.                  │ (on preview? surfaceRaised card
│                                          │  or inline bar on canvas)
│──────────────────────────────────────────│
│ Ferry_log.txt · UTF-8 · 6 KB             │ bodySmall onPreviewMuted
│ 14 Mar 2026, 14:22                       │
└──────────────────────────────────────────┘
```

- **Viewer:** monospace `codeSmall` 13/18, line numbers optional (on by default for code files; off for `.txt`/`.md`? Keep consistent: line numbers on for code/`.txt` logs? Simpler: line numbers shown for all text previews, not for Markdown rendered? Preview is plain text/code viewer; no Markdown rendering in v1 to keep memory low; show raw text with line numbers. Toggle? Skip toggle; show line numbers). Background `previewCanvas`; text `onPreview`; line numbers `onPreviewMuted`; selection uses system selection colours? Use `accentSubtle`? On dark canvas selecting text: highlight `accentText`? Specify selection background dark accent `#3A2015` with `onSurface`? That's theme-dependent; simplest: use platform selection handles with `accent` default; contrast verify not critical. Use `onPreview` text highlight with inverted background `onPreview` and `previewCanvas` text? That's high contrast (15:1) and theme-independent; specify selected text = `previewCanvas` on `onPreview`. Good.
- **Wrap toggle:** 48 dp icon button `wrap-text`, `aria-pressed`; default on for `.txt/.md/.log`, off for code (horizontal scroll). Long lines never force horizontal scroll of screen; overflow scrolls inside viewer.
- **Encoding/format:** engine detects text encoding (upstream `rf-core` text loading ideas); info line shows `UTF-8` or `Windows-1252` (when detected) + size + modified date. Binary/unsupported: `surfaceRaised` card `This file isn't text` / `Open it with another app to view it.` / `Open with` / `Close`? `Open with` only.
- **Loading:** skeleton lines (alternating 80%/60%/90% widths × 12 dp on previewCanvas using `skeletonBase`? skeletonBase #2A2520 works on dark canvas) + `Loading Ferry_log.txt`; error card `Couldn't open this file` / reason (`The file may have been changed or removed.`, `Access was revoked.`) / `Retry` / `Open with`.
- **Truncation:** when preview exceeds the engine's bounded preview limit: inline banner above info bar (48 dp min, `surfaceRaised`? On canvas use `warningSubtle`? Theme mismatch if light theme on dark canvas? `surfaceRaised` works in both themes: inline banner inside a 16 dp margin bar at bottom of viewer with `surfaceRaised` bg, `onSurface` text, `warningText` glyph? `warningText` contrast on surfaceRaised verified (light 7.6+, dark 10.4+); good): `Preview truncated` / `This file is larger than the preview limit. Open with another app to see all of it.` (height grows, non-interactive). `codeSmall` text remains readable.
- **Huge files / low memory:** preview loads bounded excerpt only; no full-file read on UI thread; if allocation fails → card `Couldn't preview this file` / `It's too large to preview on this device.` / `Open with`.

## C. Archive contents preview

When previewing an archive file (not yet opened as folder):

```
┌──────────────────────────────────────────┐
│ [back] project-assets.zip         [open][⋮]│ 56
│                                          │
│   [archive-box 64 accent]                │ previewCanvas? use theme background
│   project-assets.zip                     │ background theme surface? Let's use
│   248 items · 48 MB · 14 Mar 2026        │ regular themed screen (background)
│                                          │
│   [ Open as folder ]   [ Extract… ]      │ buttons 48
│                                          │
│   Contents                               │ labelMedium muted
│   [folder] icons/                        │ first-level rows 56
│   [folder] photos/                       │
│   [doc]    README.md                     │
│   [doc]    LICENSE                       │
│   ...                                    │
│   248 items — open as folder to see all  │ bodySmall muted
└──────────────────────────────────────────┘
```

- Archive preview uses the normal themed `background` (not `previewCanvas`) with top bar 56 dp: back 48, archive name + archive glyph, `open-external` 48 (`Open in another app`? For archives use `Open as folder` primary button on page; top-right `more` 48: `Details`, `Extract…`, `Open containing folder`). Header block: archive glyph 64 dp in `accentSubtle` rounded 12 dp badge, name `titleLarge`, meta `bodyMedium onSurfaceMuted` (`248 items · 48 MB · 14 Mar 2026`; compressed size; only fields known). Actions row: `Open as folder` (filled 48) + `Extract…` (tonal 48). Preview list shows first-level entries (up to a bounded preview count, e.g., first 50? Don't invent fixed count unless design decision: show a bounded preview list with a final row `Open as folder to see all 248 items`; specify "bounded preview (engine limit); remainder summarized"). Rows 56 dp with type glyphs; tapping a folder/file opens the archive browser at that location (shared-axis 200 ms). Loading: header skeleton + 5 row skeletons; error (corrupt/unsupported): themed error state with `Couldn't open this archive` card and `Open with` / `Retry`; password-protected: show Password dialog (Screen 09 B) before contents; empty archive: `This archive is empty` empty state with only `Open as folder`? An empty archive has nothing to open; show empty state with no actions except back/Open with.

## D. System hand-off card (audio, video, PDF — and any file without inline preview)

```
┌──────────────────────────────────────────┐
│ [back] Quarterly_Report_Q1_2026.pdf  [open]│ 56 themed? Use themed screen
│                                          │
│        [surfaceRaised card radius 12]    │
│        [document glyph 64 in accentSubtle│
│        Quarterly_Report_Q1_2026.pdf      │
│        PDF document · 2.1 MB             │
│        14 Mar 2026, 14:22                │
│        PDF files open in your PDF viewer.│
│        [ Open with ]  (filled 48)        │
│        [ Details ]    (text 48)          │
└──────────────────────────────────────────┘
```

- Hand-off card uses **themed** `background` + `surfaceRaised` card (not previewCanvas) for audio/video/PDF: top bar 56 dp with back 48, truncated title, `open-external` 48 dp; centered card max width 360: 64 dp type glyph in 80 dp `accentSubtle` badge, file name `titleLarge` max 2 lines, meta `bodyMedium onSurfaceMuted` (`MP3 audio · 8.4 MB`, `PDF document · 2.1 MB`), explanatory body `Audio files open in your default player.` / `Video files open in your default player.` / `PDF files open in your PDF viewer.` (sentence case), primary `Open with` (filled 48), secondary `Details` (text 48). Also `more` menu offers `Details`, `Open containing folder`? Not for handoff? Keep top bar `more` → `Details`.
- **No handler available:** tapping `Open with` → inline error card state: `No app can open this file` / `Install an app that supports PDF files, or share the file another way.`? Share not in scope; copy string `Install an app that supports PDF files.` + buttons `Try again` / `Details`. If the intent launch fails (platform error) → `Couldn't open this file` / `Try again`.
- **Open with always launches the system chooser/default app; returning keeps preview state.** PDF is hand-off in v1 (inline PDF rendering not required).
- Metadata fields shown only when in `Meta`/known: `MP3 audio · 8.4 MB`; `MP4 video · 18.4 MB`; dimensions/duration only if engine/preview provides them; otherwise omit.

## States summary

| State | Behaviour / visual |
| --- | --- |
| Default | Image canvas fit, text viewer, archive preview or hand-off card per file type. |
| Pressed | Icon buttons and cards' buttons press state 120 ms; image double-tap zoom feedback. |
| Focused | 2 dp `focusRing` on overlay controls? Focus ring colour `focusRing` may not contrast on previewCanvas in light theme! Use `onPreview` 2 dp ring on canvas controls (token `onPreview` passes 15+ on previewCanvas), and standard `focusRing` on themed surfaces/cards. Document this exception in tokens? We didn't define preview focus ring in tokens; use `onPreview` for canvas control focus ring (2 dp offset 2). Add note in WP-D decisions; maybe add token `previewFocusRing: onPreview`? Could update tokens/verify? Not necessary but cleaner: add contrast check? onPreview on previewCanvas already checked 15.48? We'll mention. For themed cards standard `focusRing`. |
| Selected | Text selection inverted; zoom level active button? `[fit]` is action; no selected state beyond zoom readout; wrap toggle `aria-pressed` uses `onPreview` underline? Use icon button selected = `onPreview` 100% vs default `onPreviewMuted` + `aria-pressed`; not colour-only because icon glyph same and state spoken? Toggle should have visible pressed indicator: use `surfaceRaised` rounded background behind wrap icon with `onSurface` icon when active (theme-neutral card surface on canvas, contrast verified). Good. |
| Disabled | Zoom out at fit / zoom in at 8×: icon `onPreviewMuted` at 40%? Use `onPreviewMuted` + non-interactive, TalkBack disabled. `Open with` disabled while intent launching (`Opening…`). |
| Loading | Image: placeholder + `Loading <name>`; text: skeleton lines; archive preview: header + row skeletons; hand-off: no loading besides intent launch (`Opening…` with ring in button). Heavy decode off-thread; no blocking spinner over scroll. |
| Empty | Empty archive preview: `This archive is empty`; zero-byte text file: viewer shows empty document area with helper `This file is empty.` (`onPreviewMuted`) and info line; image 0 bytes → error card. |
| Error | Themed `surfaceRaised` error cards on canvas for image/text: `Couldn't load this image` / `Couldn't open this file` + reason + `Retry` / `Open with`; archive `Couldn't open this archive`; hand-off `No app can open this file`. Errors always glyph + text. |
| Permission revoked | Preview cannot read further; if bytes already loaded, image remains visible with an inline themed banner? Revoked card replaces content: `surfaceRaised` card `Access revoked` / `RustyFiles no longer has access to this file.` / `Grant access` / `Back`; text viewer clears? Keep already-rendered excerpt visible? Policy: keep already rendered content on screen but show card? Simplest and safest: show Revoked card; if file was opened via Archive in memory? Still show card if reading failed. |
| Scanning | Not applicable; loading states cover decoding/listing. |
| Low storage | Preview reads only; no storage needed. If thumb/preview cache cannot write due to full storage, preview still works from memory; no banner. |

## Copy strings

- Image: top bar `IMG_20260314_142233.jpg`; info `4032 × 3024 · 4.2 MB · 14 Mar 2026, 14:22`; controls labels `Zoom out`, `Fit to screen`, `Zoom in`, `Zoom 2.0×`; loading `Loading IMG_20260314_142233.jpg`; error `Couldn't load this image` / `The file may be damaged or in an unsupported format.` / `Retry` / `Open with`.
- Text: `Ferry_log.txt`; sample content lines `# Ferry transfer log — 14 Mar 2026`, `14:22:08  Sent 12 files to Pixel 8`, `14:22:09  Verified 12 checksums`, `14:22:10  Transfer complete`; info `Ferry_log.txt · UTF-8 · 6 KB` / `14 Mar 2026, 14:22`; banner `Preview truncated` / `This file is larger than the preview limit. Open with another app to see all of it.`; binary card `This file isn't text` / `Open it with another app to view it.` / `Open with`; empty `This file is empty.`
- Archive preview: `project-assets.zip` / `248 items · 48 MB · 14 Mar 2026` / `Open as folder` / `Extract…` / `Contents` / `248 items — open as folder to see all`; error `Couldn't open this archive` / `The file may be damaged or in an unsupported format.` / `Retry` / `Open with`; empty `This archive is empty`.
- Hand-off: `Quarterly_Report_Q1_2026.pdf` / `PDF document · 2.1 MB` / `14 Mar 2026, 14:22` / `PDF files open in your PDF viewer.` / `Open with` / `Details`; audio `Ferry_interview.mp3` / `MP3 audio · 8.4 MB` / `Audio files open in your default player.`; video `Clip_20260314_142233.mp4` / `MP4 video · 18.4 MB` / `Video files open in your default player.`; errors `No app can open this file` / `Install an app that supports PDF files.` / `Try again` / `Details`; `Couldn't open this file` / `Try again`.
- Revoked: `Access revoked` / `RustyFiles no longer has access to this file.` / `Grant access` / `Back`.
- TalkBack: image `IMG_20260314_142233.jpg, JPEG image, 4032 by 3024 pixels, 4.2 megabytes. Zoom 2.0 times.` (image content itself not described); text viewer announces file name, encoding, lines; wrap toggle `Wrap long lines, on`; archive button `Open project-assets.zip as folder`; hand-off `Open Quarterly_Report_Q1_2026.pdf with another app`.

## Accessibility

- Canvas controls use `onPreview` icons with 48 dp targets and explicit TalkBack labels; zoom readout is a live value? Announce zoom on button press (`Zoom 2.0 times`); pinch zoom changes are not continuously announced.
- Text viewer scrolls with TalkBack linear navigation; line numbers are decorative (`aria-hidden`) and not read; text selectable where toolkit allows (verify WP-9/WP-11); wrap toggle state spoken.
- Error/empty cards on canvas are `surfaceRaised` themed for contrast; focus ring on canvas controls uses `onPreview` 2 dp ring (15+:1 on previewCanvas) instead of theme `focusRing`, because light `focusRing` (#A63D12) does not reach 3:1 on #12100E.
- 200% font scaling: image info wraps; text viewer text scales (codeSmall 13 sp × 2 = 26 sp) with horizontal scrolling inside viewer; buttons/controls stay 48 dp; hand-off card scrolls; archive rows grow.
- Reduced motion: double-tap zoom animates 180 ms normally, instant under reduced motion; preview open uses 180 ms fade/translate? Use shared-axis folder transition? Preview opens as a fade/scale 180 ms; reduced motion instant.
- Never colour-only: wrap toggle has pressed background; errors/revoked use glyph + text; zoom limits use disabled state + TalkBack.

## RTL behaviour

- Top bar mirrors: back at inline start (right), open/more at inline end (left); file name text alignment RTL.
- Image pan/zoom is spatial and not mirrored (image content unaffected); overlay buttons order mirrors (zoom controls at inline start? Bottom controls: `[−][fit][+]` stay LTR numeric sequence? Zoom symbols are arithmetic, universal; keep order −, fit, + in physical left-to-right? In RTL mirroring control order is conventional; choose logical order: zoom-out/fit/zoom-in stay grouped at inline start (right in RTL), zoom readout at inline end (left). Pinch/double-tap unchanged spatially.
- Text/code viewer: text direction follows detected content language; code and logs are LTR-isolated (Force LTR for code/logs; plain `.txt` uses detected direction? Spec: code/logs render LTR; prose text files use detected first-strong direction per paragraph). Line numbers stay at inline start (right in RTL) and are tabular; horizontal scroll mirrors direction for RTL text.
- Archive preview and hand-off cards mirror: glyph/badge centered, text right-aligned, buttons reading order (`Details` before `Open with` in RTL reading order).
- Bottom info bar text aligns inline start; metadata with `·` separators stays bidi-isolated; extensions/dimensions/bytes LTR.

## 48 dp touch-target check

| Element | Target | Result |
| --- | --- | --- |
| Top bar back / open with / more | 48 × 48 dp | PASS |
| Image zoom `−` / fit / `+` controls | 48 × 48 dp each | PASS |
| Wrap toggle / open with / more (text viewer) | 48 × 48 dp | PASS |
| Error/empty card `Retry` / `Open with` / `Details` / `Grant access` / `Back` | 48 dp tall buttons | PASS |
| Archive preview `Open as folder` / `Extract…` | 48 dp tall buttons | PASS |
| Archive preview first-level rows | 56 dp min height | PASS |
| Hand-off `Open with` / `Details` | 48 dp tall buttons | PASS |
| Zoom readout / info line / line numbers | non-interactive | n/a |
