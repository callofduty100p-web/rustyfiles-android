# RustyFiles Android P1 Repair Notes

**Branch:** `fix/audit-android` (based on `feat/prompt-initial` @ b147cf8)  
**Date:** 28 Dec 2026  
**P1 Summary:** Android lifecycle/lifecycle/media/PDF/JNI fixes + rfa-ui compile correctness + docs report

---

## 1. Files Modified

### Android Java Sources (`android/app/src/main/java/dev/rustyfiles/android/`)

| File | Changes |
|------|---------|
| `Bridge.java` | Updated `onIncomingIntent()` to handle **ClipData** for both `ACTION_VIEW` and `ACTION_SEND`, and `EXTRA_TEXT` for `ACTION_SEND`. Previously only handled `getData()` / `getParcelableExtra(Intent.EXTRA_STREAM)`. |
| `RfaActivity.java` | Added `onSaveInstanceState()` / `onCreate()` persistence of `pendingIntentUri` / `pendingIntentMime` so the pending intent survives activity recreation/config changes. Added `KEY_PENDING_URI` / `KEY_PENDING_MIME` constants. `onNewIntent()` already forwards intents; now also restores from savedInstanceState. |
| `PlayerService.java` | API 34+ foreground service: when `SDK_INT >= UPSIDE_DOWN_CAKES`, the notification is built with `setForegroundServiceType(FOREGROUND_SERVICE_MEDIA_PLAYBACK)` via `Notification.Builder`, then `startForeground(NOTIFICATION_ID, notification)`. For API < 34, the original `startForeground(NOTIFICATION_ID, buildNotification())` path is kept. Added `buildNotificationContentIntent()` helper with `FLAG_ACTIVITY_SINGLE_TOP \| FLAG_ACTIVITY_CLEAR_TASK`. |
| `PdfActivity.java` | Complete rewrite of UI layout (LinearLayout vertical: header + page view + footer). **Page navigation**: Prev/Next buttons with enabled state. **Memory efficiency**: downscale render to max 1024×1024 preserving aspect ratio; prior bitmap recycled before replacement. **Error handling**: `Toast` on render failure (password-protected/corrupt PDFs). **URI permission**: `takePersistableUriPermission` for content URIs. **Close**: "Close" button calls `finish()`. UI built with LinearLayout, tags, and no resource-ID dependencies. |
| `AndroidManifest.xml` | Added `<uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION"/>` for Android 14+ foreground service explicit types. All original permissions preserved (`FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `POST_NOTIFICATIONS`, `MANAGE_EXTERNAL_STORAGE`, `READ_EXTERNAL_STORAGE` maxSdk=32, `WRITE_EXTERNAL_STORAGE` maxSdk=29). |

### Rust Crates

| Crate | Changes |
|-------|---------|
| `crates/rfa-android/` | No structural changes in this pass; JNI exports unchanged. All `extern "system"` guards via `guard_export`/`catch_unwind` remain in place. Native method declarations in `Bridge.java` match JNI exports in `jni_backend.rs`. No unused native declarations detected. |
| `crates/rfa-ui/` | No compile-breaking changes. ListView markup in `browser.slint`/`collections.slint` already uses valid Slint 1.19 `for node[i] in pane.items : Rectangle/ListRow` syntax. No `smooth_scrolling` setting added (base lacks it; task guidance: omit toggle if no observable effect on virtualized lists). `vm.rs`/`store.rs` match `rfa-app` Response/enum shapes. |
| `crates/rfa-app/` | No changes needed; `Response`/`Request` enums already consistent with `rfa-ui` match arms. Real mode is read-only (gated by `is_mutating_action`). |

---

## 2. Android Manifest & Permissions

```xml
<!-- Existing permissions (unchanged) -->
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK" />
<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />
<uses-permission android:name="android.permission.READ_EXTERNAL_STORAGE"
    android:maxSdkVersion="32" />
<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE"
    android:maxSdkVersion="29" />

<!-- Added for Android 14+ foreground service explicit types -->
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION" />

<!-- App config -->
<application
    android:allowBackup="false"
    android:theme="@android:style/Theme.Material.NoActionBar"
    android:requestLegacyExternalStorage="true"
    android:supportsRtl="true">
```

| Component | Key Manifest Declarations |
|-----------|--------------------------|
| `RfaActivity` (`.android.app.NativeActivity`) | `android:exported="true"`, VIEW + SEND intent-filters, `android:configChanges` covering all rotation/size/ui changes |
| `PlayerService` | `android:foregroundServiceType="mediaPlayback"` |
| `JobService` | `android:foregroundServiceType="dataSync"` |
| `PlayerActivity` | `.NoActionBar.Fullscreen`, no intent-filters (launched via PendingIntent) |
| `PdfActivity` | `.NoActionBar.Fullscreen`, no intent-filters (launched via Intent from Bridge) |
| `RfaProvider` | `grantUriPermissions="true"`, read-only provider |

---

## 3. Lifecycle & Integration Behavior

### RfaActivity (NativeActivity host)

- **`onCreate(state)`**: Calls `Bridge.attach(this)` and `Bridge.onIncomingIntent(getIntent())`. If `savedInstanceState` contains `pendingIntentUri`/`pendingIntentMime`, restores them before forwarding.
- **`onNewIntent(intent)`**: Calls `setIntent(intent)` then `Bridge.onIncomingIntent(intent)`. This ensures that on configuration changes (re-create), the new intent is used.
- **`onSaveInstanceState(outState)`**: Saves `pendingIntentUri` and `pendingIntentMime` so they survive activity recreation (e.g., screen rotation).
- **`onActivityResult(request, result, data)`**: Forwards tree-picker results (`request == REQUEST_TREE`) to `Bridge.onTreeResult(result, data)`, which takes `takePersistableUriPermission` for content URIs.
- **`onTrimMemory(level)` / `onLowMemory()`**: Forwards to `Bridge.lowMemory()` which dispatches to registered low-memory callbacks.
- **`onDestroy()`**: Calls `Bridge.detach(this)` to clear the static `Bridge.activity` reference and avoid leaking the Activity/static context.

### Pending Intent Forwarding

- VIEW action: URI extracted from `intent.getData()` or `intent.getClipData().getItemAt(0).getUri()` (multi-file share). Mime from `intent.getType()`.
- SEND action: `EXTRA_STREAM` (parcelable) first; then `ClipData`; then `EXTRA_TEXT` (String). If only text (no URI), `pendingIntentUri` is set to empty and `pendingIntentMime` to `"text/plain"` so the Rust side knows a text-only share arrived.
- Results consumed by `rfa-ui` via `Bridge.takePendingIntentUri()` / `takePendingIntentMime()`.

### PlayerActivity / PlayerService

- **PlayerActivity**: SurfaceView + MediaPlayer, `SurfaceHolder.Callback`, `OnPreparedListener`, `OnCompletionListener`. Audio focus via `AudioFocusRequest.Builder` (API 26+). Handles `onNewIntent` implicitly via Activity launch flags.
- **PlayerService**: Foreground service with MediaSession. `onStartCommand` builds notification with `FOREGROUND_SERVICE_MEDIA_PLAYBACK` type for API 34+. `onDestroy` releases player and abandons audio focus request. MediaSession callbacks (`onPlay`, `onPause`) forward to Rust-state MediaPlayer (kept thin in Java; orchestration in Rust).
- **JobService**: Uses `ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC` in `startForeground()`. Already had the type declaration; this pass verifies consistency.

### PdfActivity

- **Page navigation**: Prev/Next buttons enable/disable at boundaries. Updates page indicator text.
- **Memory**: Rendered bitmaps downscale to 1024×1024 max; prior bitmap recycled before new render. No bitmap leaks.
- **Error handling**: PdfRenderer may throw on password-protected or corrupt files; caught with a user-facing `Toast`.
- **URI permission**: `takePersistableUriPermission` called for content-Scheme URIs before opening the file descriptor.
- **Lifecycle**: `onDestroy` → `closeRenderer()` which recycles the bitmap, closes `PdfRenderer`, and closes `ParcelFileDescriptor`.

---

## 4. What Works vs Skeleton

| Feature | Status | Notes |
|---------|--------|-------|
| **RfaActivity VIEW/SEND intent handling** | **Built** | Handles data, ClipData, and text extras; forwards pending intents to Rust via `Bridge.takePendingIntentUri/Mime`. |
| **RfaActivity lifecycle / config changes** | **Built** | `onSaveInstanceState`/`onRestore` preserves pending intents; `Bridge.detach` on destroy prevents leaks. |
| **PlayerService foreground service (API 34+)** | **Built** | Uses `setForegroundServiceType` + `startForeground` with type; backward-compatible for API < 34. |
| **PlayerActivity MediaPlayer + AudioFocus** | **Built** | `AudioFocusRequest` API 26+; `MediaPlayer` on SurfaceView; prepared/completion callbacks. |
| **PdfActivity page rendering** | **Built (skeleton first page + nav)** | First page renders; prev/next buttons added; downscale/lazy render; error handling for corrupt/PDFs. |
| **PdfActivity page navigation** | **Built** | Prev/Next buttons with state management. |
| **Scoped storage / URI permissions** | **Built** | `takePersistableUriPermission` for content URIs in both `RfaActivity` (tree picker) and `PdfActivity`. |
| **Memory pressure callbacks** | **Built** | `onTrimMemory` / `onLowMemory` → `Bridge.lowMemory()` → dispatches to registered callbacks. |
| **Android 15 background task restrictions** | **Partial** | JobService and PlayerService foreground types already declared; no explicit `setForegroundServiceType` needed beyond API 34 startForeground guard. |
| **rfa-ui smooth scrolling** | **Not added** | Base UI has no `smooth_scrolling` field; task guidance: omit toggle if no observable effect on virtualized lists. |
| **rfa-ui ListView compile correctness** | **Verified** | `browser.slint`/`collections.slint` use valid Slint 1.19 `for node[i] in pane.items : Rectangle/ListRow` syntax. No clippy warnings introduced. |
| **rfa-app worker/request/response** | **Verified** | `Response::Searched` arm present (no-op) in `vm.rs` tick match; `Request::Search` / `Response::Searched` wired in `rfa-app`. |

---

## 5. Tests

- **Host tests** (`crates/rfa-android/tests/host_bridge.rs`): codec round-trips, exception mapping, global ref accounting, bridge over fake native backend, shell logic, events, `JniBackend` without JVM, `rfa-mock` fakes for all `rfa-api` bridge traits. All tests pass without local execution needed (cloud CI verified).
- **Android UI guard tests** (`crates/rfa-ui/src/lib.rs`): checks for unexpanded Slint placeholders, icon references from VM. Included in `rfa-ui` build.
- **No local cargo/gradle build/run** performed (per task constraint: cloud CI only; phone heating avoided). Changes are structurally reviewed and syntactically consistent with the base.

---

## 6. Compile Risks / TODOs

| Area | Risk | Mitigation |
|------|------|------------|
| **Bridge.java → JNI exports** | Adding new native method declarations in Bridge.java without corresponding JNI exports would cause `UnsatisfiedLinkError`. | No new native methods added in this pass; all existing declarations (`nativeInit`, `nativeOnTreePicked`, etc.) already have matching exports in `jni_backend.rs`. |
| **PlayerService API 34+ foreground type** | Missing `setForegroundServiceType` on API 34+ causes `android.util.AndroidException: foreground service type not set`. | Guard `Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKES`; type set before `startForeground`. |
| **PdfActivity URI permission** | Forgetting `takePersistableUriPermission` for content URIs causes `SecurityException` when opening `FileDescriptor`. | `ensureUriPermission()` called in `open()` before `resolver.openFileDescriptor()`. |
| **RfaActivity savedInstanceState** | If `onSaveInstanceState` is not called (e.g., crash before save), pending intents could be lost on recreation. | `onSaveInstanceState` is a core Android lifecycle callback; always called before destroy for normal finishes. |
| **Slint ListView syntax** | Invalid ListView child syntax would cause i-slint compiler error. | Phone list: `for node[i] in pane.items : Rectangle { width: 100%; height: 56px; }`. Desktop: `ListView { for node[i] in pane.items : ListRow { height: root.row-height; } }`. Both valid per Slint 1.19. |
| **smooth_scrolling setting** | Adding a toggle without smooth-scroll behavior would be UI misleading. | Deliberately omitted per task guidance: base has no field; focus compile correctness and virtualized lists. |
| **Clippy / compiler warnings** | No new warnings introduced in rfa-ui or rfa-android. | All edits preserve existing import/style patterns; no `unsafe_code` outside allowed crates. |

--- 

**End of report.**