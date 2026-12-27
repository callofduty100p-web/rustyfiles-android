# RustyFiles Android — Repair Issue Tracker

Branch: `repair/android-audit` @ `ec5494e` (created from `main` at `4008522`; pushed, draft PR #2).
Baseline installed APK: `v0.1.0-wp9-ui-debug` (commit `a69d1fb`, SHA-256 `8fa356c0…9b95d3`).
Latest source: `repair/android-audit` @ `ec5494e` (worker-backed read-only real storage, logo/branding, real-file search engine, DL-2/BUG-10 fixes; cloud Host Tests + Android APK green; emulator smoke `52151732702` running).

> **Status update 28 Dec 2026:** this tracker was started as a 26–27 Dec audit snapshot.
> Statuses in the entries below were refreshed for the latest branch state; the detailed
> reproduction/evidence text from the original audit is kept as historical context.
> Engine/security findings (SEC-1, DL-1, DL-2, BUG-1..10) are tracked in
> `docs/refactoring/AUDIT.md` / `RISKS.md`; `docs/repair/final-report.md` and `progress.md`
> summarize the current state.

Severity: **Critical** = crash/data loss/unusable app; **High** = broken core
functionality; **Medium** = broken interaction/navigation; **Low** = visual/cosmetic.

Status: **Confirmed** means reproduced/observed with evidence; **Suspected** means
from source inspection only; **Fixed** means source fix exists; **Verified** means
tested on device/emulator with evidence.

---

## RFA-001 — No Android storage backend or permission flow; UI runs on seeded demo data

| Field | Value |
| --- | --- |
| Severity | **Critical** (app unusable as a file manager) |
| Status | **Substantially fixed for read-only real mode** `12ba480`; SAF picker/onboarding and real mutations pending; latest APK emulator/device verification pending |
| Screens | Home, Browser, Recent, Search, Big files, Favorites, Trash, Archives, Settings, all operations |
| Evidence | `docs/repair/evidence/physical_home_installed_a69d1fb.png`; `adb shell appops get dev.rustyfiles.android MANAGE_EXTERNAL_STORAGE` → `allow`; `adb shell df -h /storage/emulated/0` → 110G total / 41G used / 68G free; app shows “128 GB free / 180 MB used of 128 GB”. Installed APK SHA-256 matches old release `v0.1.0-wp9-ui-debug`. |

**Reproduction**
1. Install/launch the app on the Redmi Note 8 Pro (Android 11, API 30).
2. Grant “All files access” in Android settings if not already granted (`appops` shows `allow`).
3. Open Home and the Downloads category.

**Expected**
- App requests storage permission (or explains/links to Settings) when needed.
- Internal storage shows the real device capacity/free space.
- Browser lists real files/folders under `/storage/emulated/0`.

**Actual**
- No permission request or permission gate appears.
- Home shows seeded demo storage (128 GB / 180 MB).
- Browser shows seeded demo entries (`Download/invoices`, `invoice_2026-01.pdf`, etc.), never real device files.
- `MANAGE_EXTERNAL_STORAGE` is already allowed in Android appops, but the app never reads `/storage/emulated/0`.

**Root cause**
`crates/rfa-ui` is a deterministic in-memory demo: `AppState::seeded()` loads
`seed::initial_nodes()`, and `store.rs`/`ops.rs` mutate `Vec<FsNode>` only. The
Slint Android `NativeActivity` entry (`crates/rfa-ui/src/lib.rs::android_main`)
never calls the existing WP-8 Java shim/JNI bridge (`android/app/src/main/java/dev/rustyfiles/android/Bridge.java`,
`crates/rfa-android`) nor requests storage permissions. The manifest declares
`MANAGE_EXTERNAL_STORAGE`/`READ_EXTERNAL_STORAGE`, but declaration alone does
not grant or trigger anything.

**Proposed fix**
Major feature/architecture work (do not rush):
- Make the Android activity a `NativeActivity` subclass with permission check/request
  (`Environment.isExternalStorageManager()` + Settings intent), and/or expose
  permission/request through JNI.
- Replace seeded `rfa-ui` state with a real Android storage adapter (lazy directory
  listing via Rust `std::fs` or `rfa-fs`, real volume stats via `statvfs`, real
  preview reads).
- Wire real file operations through `rfa-ops`/`rfa-fs` (or explicitly disable
  mutating actions until wired; never fake mutations on real files).
- Requires owner approval (major architecture change; data-safety review required).

**Verification**
- Pending implementation + device verification.

---

## RFA-002 — All file operations mutate demo data only (no real filesystem effect)

| Field | Value |
| --- | --- |
| Severity | **High** |
| Status | **Real-mode mutations blocked read-only** `12ba480`; wiring real operations through `rfa-ops` with undo pending; demo mode remains in-memory by design |
| Screens | Browser selection actions, Rename/New folder dialogs, Copy/Move picker, Trash, Compress/Extract, Undo/Redo |

**Expected:** Copy/Move/Rename/Delete/Trash/Compress affect real files with conflict/error handling and undo.
**Actual:** `store.rs::dispatch` calls pure in-memory functions in `ops.rs` over `self.nodes`; nothing touches the device filesystem. Operations appear to work only inside the seeded demo dataset.
**Root cause:** Same as RFA-001 (demo-only store; `AppState.nodes` is synthetic).
**Proposed fix:** Wire engine calls (`rfa-fs`/`rfa-ops`) or disable mutating actions in real mode with clear messaging.
**Verification:** Pending (part of storage integration).

---

## RFA-003 — Browser phone and desktop layouts render simultaneously (overlapping UI)

| Field | Value |
| --- | --- |
| Severity | **High** |
| Status | **Fixed in source `827d6b9`; built in `4008522`; emulator verified (`51939265710`, `51940905934`); physical install blocked by MIUI** |
| Screens | Browser (phone) |
| Evidence | Before: `docs/repair/evidence/emulator_browser_before_fix_827d6b9.png` (phone+desktop headers/list fused). After: `docs/repair/evidence/emulator_browser_2c5e466.png`; latest smoke for `4008522`. |
| Source | `crates/rfa-ui/ui/browser.slint` |

**Reproduction:** Open Home → Downloads (Browser) on a phone-width screen.
**Expected:** Only the phone layout renders (header, breadcrumbs, sort row, list, bottom selection bar).
**Actual (before fix):** Both `if is-phone` phone layout and the desktop `VerticalLayout` rendered because the desktop branch lacked `if !is-phone`, producing overlapping headers, file rows and controls and intercepting touches.
**Root cause:** Desktop layout guard was `if !(pane.selected-count > 0)` instead of `if !is-phone`.
**Fix:** Changed desktop guard to `if !is-phone`; removed orange desktop pane frame on phone.
**Verification:** Emulator screenshots show clean phone Browser. Physical verification pending.

---

## RFA-004 — Phone browser rows could not open folders/archives

| Field | Value |
| --- | --- |
| Severity | **High** |
| Status | **Fixed in source `827d6b9`; built in `4008522`; emulator verified (`51939265710`, `51940905934`); physical install blocked** |
| Screens | Browser list (phone), Grid view |
| Evidence | `docs/repair/evidence/emulator_browser_2c5e466.png`, folder navigation verified in emulator smoke (`folder.png`). |
| Source | `crates/rfa-ui/ui/browser.slint` |

**Reproduction:** Tap a folder row in the phone browser.
**Expected:** Folder/archive opens on row tap; files open preview; checkbox selects.
**Actual (before fix):** Row tap only selected the item; `double-clicked` opened files only when `!is-dir && !is-archive`, so folders/archives were impossible to open by tap.
**Root cause:** Phone row `TouchArea` used select-on-click and guarded double-click against directories/archives.
**Fix:** Reworked phone row into `Rectangle` + full-row `TouchArea` that calls `open` for dirs/archives and `preview` for files; separate 44dp checkbox `TouchArea` calls `toggle-select`.
**Verification:** Emulator taps opened `Download` → `invoices` and returned via back. Physical verification pending.

---

## RFA-005 — Phone selection action bar (Copy/Move/Compress/Send/Trash) pushed off-screen

| Field | Value |
| --- | --- |
| Severity | **High** (selection actions inaccessible) |
| Status | **Fixed in source** `4008522` + SelectionAction layout fix merged in `7b78555`; emulator verification pending on latest APK |
| Screens | Browser selection mode (phone) |
| Evidence | `docs/repair/evidence/emulator_selected_2c5e466.png` (action bar missing); `docs/repair/evidence/emulator_selected_4008522_partial_actions.png` (bar visible, only “Copy” shown) |
| Source | `crates/rfa-ui/ui/browser.slint` |

**Reproduction:** Tap a row checkbox in Browser → selection bar appears at top, bottom actions do not.
**Expected:** Copy/Move/Compress/Send/Trash action bar visible above the app bottom navigation.
**Actual (before fix):** Listing body had `height: 100%` inside the phone `VerticalLayout`, consuming the column height and pushing the 64dp selection bar outside the clipped pane.
**Root cause:** Fixed-height child in a vertical layout instead of flexible stretch.
**Fix (part 1, `4008522`):** Changed both listing-body rectangles to `vertical-stretch: 1;` (removed `height: 100%`).
**Residual defect found in `4008522` smoke:** Action bar is now visible, but each `SelectionAction` used `width: 100%` inside the `HorizontalLayout`, so only “Copy” rendered and Move/Compress/Send/Trash were clipped off-screen.
**Fix (part 2, local `repair/android-audit`):** Reworked `SelectionAction` in `crates/rfa-ui/ui/browser.slint` to use `horizontal-stretch: 1` with explicitly centered icon/label and a full-size `TouchArea`, so all five actions share the bar width.
**Verification:** Part 1 verified in emulator smoke `51940905934`; part 2 pending build + runtime verification; physical pending MIUI settings.

---

## RFA-006 — Literal Slint placeholders shown in UI

| Field | Value |
| --- | --- |
| Severity | **Medium** |
| Status | **Fixed in source `2c5e466`; built in `4008522`; emulator verified (`51940905934`); physical install blocked** |
| Screens | Browser selection header, phone file rows, desktop selection bar |
| Evidence | `docs/repair/evidence/emulator_selected_2c5e466.png` (fixed metadata); prior screenshots showed `{node.size-label} · {node.modified-label}`. |
| Source | `crates/rfa-ui/ui/browser.slint` |

**Actual (before fix):** Text displayed literal `{pane.selected-count} selected`, `{node.size-label} · {node.modified-label}`, `{pane.selected-count} selected · {pane.selected-label}` because Slint does not interpolate `{...}` in plain string literals.
**Fix:** Bound to `pane.selected-label`/`pane.title`/`pane.status-left` and concatenated `node.size-label + " · " + node.modified-label`.
**Regression guard:** Added `ui_guard_tests::ui_has_no_unexpanded_slint_placeholders` in `crates/rfa-ui/src/lib.rs` (local uncommitted).
**Verification:** Emulator screenshot shows proper “48 MB · 13 Mar 2026” metadata.

---

## RFA-007 — Preview overlay unreadable / duplicated content / status-bar overlap

| Field | Value |
| --- | --- |
| Severity | **High** (preview unusable) |
| Status | **Fixed in source `2c5e466` + `4008522`; emulator verified (`51940905934`, header/close icon); physical install blocked** |
| Screens | Preview overlay (text/code, cards, toolbar) |
| Evidence | Before: `docs/repair/evidence/emulator_preview_before_fix_827d6b9.png`; after: `docs/repair/evidence/emulator_preview_4008522.png` (readable light card, safe area, fixed X icon, single text pane). |
| Source | `crates/rfa-ui/ui/preview.slint`, `crates/rfa-ui/ui/app.slint`, `crates/rfa-ui/ui/icons.slint` |

**Defects found**
- Preview text/card text used light-theme-incompatible colors (`#F5F5F5`/`#F5F0E8`/`#BDBDBD`) on `#ECECEC`/white backgrounds → invisible text.
- Preview root was not inset by `safe-area-insets`, so top bar sat under the status bar.
- Text/code preview showed both the line view and hex dump simultaneously; non-functional Text/Hex tabs overlapped header labels.
- Close icon `x` path was malformed (merged relative `m` subpath), rendering as a chevron.
- Global color replacement temporarily turned preview card header background dark (`#111827`); corrected to `#F5F5F5` in `4008522`.

**Fix applied**
- Converted preview cards/header/toolbar to light backgrounds with dark readable text; removed duplicate hex pane and fake tabs; simplified header.
- Inset `PreviewView` by AppWindow `safe-area-insets`.
- Fixed `x` SVG path and `scripts/gen-icons.mjs` to uppercase leading `m` when merging path chunks.
- Fixed `arrow-left-right` path earlier (`e867ab9`).

**Verification:** Emulator `51940905934` (`4008522`) preview screenshot verified readable with fixed header/close icon. Physical verification blocked.

---

## RFA-008 — Missing icons “layers” and “history” (Operations icons blank)

| Field | Value |
| --- | --- |
| Severity | **Medium** (visual/UX) |
| Status | **Fixed in source** (`7b78555` / earlier `fd02f5e`); build + emulator smoke pending |
| Screens | Home → Tools → Operations (blank icon); Operations screen job/journal icons |
| Evidence | `docs/repair/evidence/physical_home_installed_a69d1fb.png` (Operations row icon blank); source scan: Rust `vm.rs` references `icon: s("layers")` and `icon: s("history")`; `icons.slint` lacked both (79 defined icons). |
| Source | `crates/rfa-ui/ui/icons.slint`, `scripts/gen-icons.mjs`, `crates/rfa-ui/src/vm.rs` |

**Fix:** Added `layers` and `history` Lucide paths to `icons.slint` and `gen-icons.mjs`; added regression test `icons_include_operations_icons_referenced_by_vm`.
**Verification:** Pending build + emulator/device check.

---

## RFA-009 — Theme setting does not change the UI

| Field | Value |
| --- | --- |
| Severity | **Medium** |
| Status | **Theme.* conversions adopted from `7b78555`**; visual verification of Light/Dark toggle pending |
| Screens | Settings → Appearance → Theme / Dynamic color |
| Source | `crates/rfa-ui/ui/*.slint`, `crates/rfa-ui/ui/theme.slint`, `crates/rfa-ui/src/vm.rs` |

**Expected:** Choosing Light/Dark/System updates app palette.
**Actual:** `VmStore.vm.dark`/`Theme.dark` is set from state, but `grep Theme. crates/rfa-ui/ui/*.slint` returns 0 usages; almost every screen hardcodes light colors. Toggling theme changes nothing visually.
**Proposed fix:** Adopt `Theme.*()` palette functions consistently across UI files (or explicitly mark theme as unimplemented in Settings). Large visual change; needs design preservation and visual verification.

---

## RFA-010 — App icon is not declared (default launcher icon)

| Field | Value |
| --- | --- |
| Severity | **Low** |
| Status | **Fixed source** `fd02f5e` (adaptive icon) + new logo adaptive/monochrome icons `ca06f53`; launch check on latest APK pending |
| Source | `android/app/src/main/AndroidManifest.xml` (`<application>` has no `android:icon`/`roundIcon`) |

**Proposed fix:** Add adaptive launcher icon resources and manifest `android:icon`/`roundIcon`. Not attempted to preserve scope.

---

## RFA-011 — Remote connections screen likely overflows on phone (suspected)

| Field | Value |
| --- | --- |
| Severity | **Medium** (suspected) |
| Status | **Suspected by source**; not runtime verified (physical input blocked; emulator not yet exercising Remote) |
| Screens | Settings → Manage connections → Remote |
| Source | `crates/rfa-ui/ui/remote.slint` |

**Suspected issue:** ScrollView content uses `width: 100%` children inside a padded `VerticalLayout` and `ConnectionRow` has an inner `VerticalLayout { width: 100% }` beside action buttons; this is the same pattern that caused clipped/overlapping layouts in the old Settings and Ferry screens.
**Proposed fix after reproduction:** Replace with padded-card/mobile-friendly layout similar to fixed Settings/Ferry. Verify with emulator/device before changing.

---

## RFA-012 — Physical-device verification blocked by MIUI restrictions (environment blocker, not app defect)

| Field | Value |
| --- | --- |
| Severity | Blocker |
| Status | **Confirmed** |
| Evidence | `adb install -r` → `INSTALL_FAILED_USER_RESTRICTED: Install canceled by user`; `adb shell input tap`/`keyevent`/`monkey` → `SecurityException: Injecting to another application requires INJECT_EVENTS permission`; `uiautomator dump` works but Slint renders as a single native view (no actionable child nodes). |
| Required human action | On phone: Settings → Additional settings → Developer options → enable **USB debugging (Security settings)** (allows simulated input via USB debugging) and **Install via USB** (allows ADB installs; may require Mi Account/sign-in). Then re-run install and input tests. |

---

## Suspected / untested areas (not yet defects)

- Modal dialogs (prompt/rename/new folder, bulk rename, conflict, copy/move picker, compress, properties) on phone and keyboard overlap — source inspected (`modals.slint`), not runtime-tested on latest build.
- Remote screen layout (RFA-011) and operations screen visual layout on phone.
- Persistence across app restarts (RFA-001/002: UI state is re-seeded every launch; `rfa-ui` intentionally has no persistence).
- Real device performance/memory (no profiling numbers collected).
- Preview for binary/media/archive real files (demo only currently).
