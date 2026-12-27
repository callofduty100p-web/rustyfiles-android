# Android platform adapters (initial code)

- `RfaActivity extends NativeActivity` is the launcher in `AndroidManifest.xml`
  (`android.app.lib_name = rfa_ui`), attaches to `Bridge`, forwards `onActivityResult`
  for SAF tree picker (`Bridge.onTreeResult`), records VIEW/SEND URIs via
  `Bridge.onIncomingIntent` and forwards low-memory callbacks.
- `Bridge.java` additions (thin shim): `detach`, `onIncomingIntent`,
  `takePendingIntentUri`, `takePendingIntentMime`; existing JNI/SAF/share helpers unchanged.
- `PlayerActivity` (MediaPlayer + SurfaceView + audio focus) and `PlayerService`
  (foreground mediaPlayback notification + MediaSession controls) are minimal skeletons.
- `PdfActivity` renders the first visible page with `PdfRenderer` into an `ImageView`.
- Manifest adds `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, VIEW/SEND filters, player service,
  PDF activity; keeps legacy NativeActivity/MainActivity/JobService/RfaProvider entries.
- No Java/Gradle build was run locally; Android Build Check/APK cloud CI will verify.
- TODO: connect PlayerService/PDF launch actions to Rust UI intents, add notification
  actions/MediaStyle, page navigation for PDFs, and Rust-side `takePendingIntent*` bridge
  exposing the pending URI to the app worker.
