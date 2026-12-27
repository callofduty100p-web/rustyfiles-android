# Test Plan — RustyFiles Android Repair Session

## Automated (host, always available)

| Layer | Command | Covers |
| --- | --- | --- |
| UI crate fmt | `cargo fmt -p rfa-ui -- --check` | formatting |
| UI crate tests | `cargo test -p rfa-ui` | logic (23), ops (22), seed (10), store (3), vm (1) |
| UI crate clippy | `cargo clippy -p rfa-ui --all-targets -- -D warnings` | lints |
| Workspace tests (optional/nightly) | `cargo test --workspace` | all crates |
| Android native build | `cargo ndk --platform 29 -t arm64-v8a -t x86_64 -o android/app/src/main/jniLibs build --release --lib -p rfa-ui` | compile + link both ABIs |
| APK build | `android\gradlew.bat assembleDebug --no-daemon` | Gradle packaging |
| APK inspect | `aapt2 dump badging` / `unzip -l` | package/activity/ABI check |

## Feature coverage checklist (from source / UI_CONTRACT.md)

- [ ] App startup / launcher icon / cold start / no crash
- [ ] Home: storage card, segments, category tiles, tools, recent, breakdown
- [ ] Navigation: sidebar (desktop), phone bottom bar, top bar back, route switching
- [ ] Browser: list/grid, sort, hidden toggle, tabs, dual pane, breadcrumbs, back/forward/up,
      empty folder state, new folder, refresh, copy path, extract
- [ ] Selection: tap select, long-press/additive select, clear, select all, selection action bar
      (copy, move, rename, compress, send, trash, extract, properties)
- [ ] Dialogs: prompt (new folder/rename), bulk rename (pattern/regex/transform/numbering, preview,
      errors), conflict (keep both/replace/skip/apply-all), picker (copy/move destination),
      compress (format/name), properties
- [ ] Preview: image zoom/rotate/next/prev, text lines, hex, archive rows, extract, close
- [ ] Collections: Favorites, Big Files (thresholds), Search (query/filter/empty), Trash
      (restore/delete/empty), Archives, Recent
- [ ] Operations: jobs (pause/resume/cancel/retry/clear done), journal, undo/redo
- [ ] Ferry: peers, pairing PIN, send, incoming accept/decline, visibility, queued
- [ ] Remote: toggle, add/connect/disconnect/browse/remove, empty state
- [ ] Settings: theme/dynamic color/density/default sort/show hidden/thumbnails/name index/
      cache budget/ferry visibility/trash retention/remote enabled/version about
- [ ] Snackbar actions/dismiss
- [ ] Inspector (desktop ≥1024): properties, checksum, send, close
- [ ] Layout/UX at phone width (≈360–412dp) and desktop width (1280×800): safe areas, status/nav
      bars, overflow/clipping, touch target sizes, dark/light/dynamic themes, text scaling
- [ ] Restart/state: app relaunch, back button, background→foreground
- [ ] Performance: startup time, PSS memory, scroll smoothness (only when device available)

## On-device / runtime (blocked until device)

1. `adb devices -l` → confirm device model/Android version (must be ≥ API 29).
2. `adb install -r android\app\build\outputs\apk\debug\app-debug.apk`
3. `adb shell am start -n dev.rustyfiles.android/android.app.NativeActivity`
4. `adb exec-out screencap -p > baseline-home.png` (binary-safe via `cmd /c` or adb pull)
5. `adb logcat -d -t 500` filtered on PID/package; check for FATAL/ANR/Slint panics.
6. Coordinate taps on every action above using screenshot-derived coordinates; capture before/after
   screenshots per screen; record defects in `issue-tracker.md`.
7. Regression pass after each fix: reinstall (no uninstall, no data clear), relaunch, re-run
   affected flows + neighbouring screens.

## Nothing in this plan deletes app data, uninstalls the app, or resets git state.
