package dev.rustyfiles.android;
import android.app.Activity;
import android.content.*;
import android.content.ClipboardManager;
import android.content.ClipData;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.*;
import android.provider.DocumentsContract;
import android.os.storage.StorageManager;
import android.os.storage.StorageVolume;
import android.text.*;
import android.util.Size;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.webkit.MimeTypeMap;
import android.widget.EditText;
import java.io.*;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;
/** Static JNI surface for rfa-android; all logic and UI state live in Rust. */
public final class Bridge {
    static {
        // Single-library packaging: rfa-ui statically links rfa-android, so the
        // NativeActivity's librfa_ui.so is already mapped. Fall back to the
        // standalone rfa_android library for the legacy WP-8 harness.
        try { System.loadLibrary("rfa_ui"); }
        catch (UnsatisfiedLinkError e) { System.loadLibrary("rfa_android"); }
    }
    private static volatile Activity activity;
    private static volatile String pendingIntentUri;
    private static volatile String pendingIntentMime;
    private static EditText capture;
    private static boolean forwarding;
    private static android.net.wifi.WifiManager.MulticastLock multicast;
    private static final Map<Long, Cursor> SESSIONS = new ConcurrentHashMap<>();
    private static final AtomicLong nextSession = new AtomicLong(1);
    private static native void nativeInit();
    private static native void nativeOnLowMemory();
    private static native void nativeOnTreePicked(String uri);
    private static native void nativeOnTreeRevoked(String uri);
    private static native void nativeOnTextCommitted(String text);
    public static native int nativeGlobalRefs();
    public static native String nativeSelfTest();
    public static void attach(Activity a) { activity = a; nativeInit(); }
    static void detach(Activity a) { if (activity == a) activity = null; }
    static Activity activityOrNull() { return activity; }
    /** Records VIEW/SEND URIs for the Rust UI to consume via takePendingIntent*. */
    static void onIncomingIntent(Intent intent) {
        if (intent == null) return;
        String action = intent.getAction();
        Uri uri = null;
        String mime = null;
        if (Intent.ACTION_VIEW.equals(action)) {
            uri = intent.getData();
            // Handle ClipData for VIEW (e.g. multi-file share)
            if (uri == null && intent.getClipData() != null) {
                uri = intent.getClipData().getItemAt(0).getUri();
            }
        } else if (Intent.ACTION_SEND.equals(action)) {
            // Handle EXTRA_STREAM first (for files)
            try { uri = intent.getParcelableExtra(Intent.EXTRA_STREAM); }
            catch (RuntimeException ignored) { }
            // Handle ClipData for SEND
            if (uri == null && intent.getClipData() != null) {
                uri = intent.getClipData().getItemAt(0).getUri();
            }
            // Handle EXTRA_TEXT
            if (uri == null) {
                Object textExtra = intent.getSerializableExtra(Intent.EXTRA_TEXT);
                if (textExtra instanceof String) {
                    // For text-only shares, we can't directly get a URI;
                    // the Rust side will need to handle this via other means.
                    pendingIntentUri = null;
                    pendingIntentMime = "text/plain";
                    return;
                }
            }
        }
        if (uri != null) {
            pendingIntentUri = uri.toString();
            mime = intent.getType();
            pendingIntentMime = mime == null ? "*/*" : mime;
        } else {
            pendingIntentUri = "";
            pendingIntentMime = "";
        }
    }
    public static String takePendingIntentUri() {
        String uri = pendingIntentUri;
        pendingIntentUri = null;
        return uri == null ? "" : uri;
    }
    public static String takePendingIntentMime() {
        String mime = pendingIntentMime;
        pendingIntentMime = null;
        return mime == null ? "" : mime;
    }

    /** Save the current pending-intent URI/mime into the given bundle for later restoration. */
    static void savePendingIntent(Bundle outState) {
        if (outState == null) return;
        outState.putString("pending_uri", pendingIntentUri);
        outState.putString("pending_mime", pendingIntentMime);
    }

    /** Restore the pending-intent URI/mime from a prior saved bundle (called from Activity.onCreate). */
    static void restorePendingIntent(Bundle state) {
        if (state == null) return;
        pendingIntentUri = state.getString("pending_uri");
        pendingIntentMime = state.getString("pending_mime");
    }
    /** App-private files directory (trash/journal/caches). */
    public static String filesDir() { Activity a = activity; return a == null ? "" : a.getFilesDir().getAbsolutePath(); }
    /** App-private cache directory (shared temp files). */
    public static String cacheDir() { Activity a = activity; return a == null ? "" : a.getCacheDir().getAbsolutePath(); }
    /** Primary shared-storage root (/storage/emulated/0). */
    public static String externalStorageDir() { return Environment.getExternalStorageDirectory().getAbsolutePath(); }
    public static boolean isActivityAttached() { return activity != null; }
    static void lowMemory() { nativeOnLowMemory(); }
    static void onTreeResult(int result, Intent data) {
        if (result != Activity.RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        int flags = Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
        try { activity.getContentResolver().takePersistableUriPermission(uri, flags); }
        catch (SecurityException e) { activity.getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION); }
        nativeOnTreePicked(uri.toString());
    }
    private static String esc(String s) { return s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r"); }
    private static String rec(String... f) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < f.length; i++) { if (i > 0) sb.append('\t'); sb.append(esc(f[i] == null ? "" : f[i])); }
        return sb.append('\n').toString();
    }
    public static String volumes() {
        StringBuilder out = new StringBuilder();
        for (StorageVolume v : activity.getSystemService(StorageManager.class).getStorageVolumes()) {
            if (!Environment.MEDIA_MOUNTED.equals(v.getState())) continue;
            String id = v.isPrimary() ? "primary" : String.valueOf(v.getUuid());
            out.append(rec(id, v.getDescription(activity), v.isPrimary() ? "internal" : (v.isRemovable() ? "sdcard" : "other")));
        }
        return out.toString();
    }
    public static long safListOpen(String tree, String doc) {
        Activity a = activity;
        if (a == null) throw new IllegalStateException("activity not attached");
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(Uri.parse(tree), doc);
        String[] cols = { DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED };
        Cursor c = a.getContentResolver().query(children, cols, null, null, null);
        if (c == null) throw new IllegalStateException("query returned null cursor");
        long id = nextSession.getAndIncrement();
        SESSIONS.put(id, c);
        return id;
    }
    public static String safListPage(long session, int limit) {
        Cursor c = SESSIONS.get(session);
        if (c == null) throw new IllegalStateException("unknown SAF session");
        StringBuilder out = new StringBuilder();
        int n = 0;
        boolean done;
        synchronized (c) {
            while (n++ < limit && c.moveToNext()) {
                String name = c.isNull(0) ? "" : c.getString(0), mime = c.isNull(1) ? "" : c.getString(1);
                boolean dir = DocumentsContract.Document.MIME_TYPE_DIR.equals(mime);
                long size = c.isNull(2) ? 0 : c.getLong(2), modified = c.isNull(3) ? 0 : c.getLong(3);
                out.append(rec(name, dir ? "d" : "f", Long.toString(size), Long.toString(modified), mime));
            }
            done = c.getPosition() >= c.getCount() - 1;
        }
        return (done ? "D\n" : "M\n") + out;
    }
    public static void safListClose(long session) {
        Cursor c = SESSIONS.remove(session);
        if (c != null) {
            synchronized (c) { c.close(); }
        }
    }
    public static String safStat(String tree, String doc) throws FileNotFoundException {
        Uri uri = DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), doc);
        String[] cols = { DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED };
        try (Cursor c = activity.getContentResolver().query(uri, cols, null, null, null)) {
            if (c == null || !c.moveToFirst()) throw new FileNotFoundException("ENOENT: " + doc);
            String mime = c.isNull(0) ? "" : c.getString(0);
            return rec(DocumentsContract.Document.MIME_TYPE_DIR.equals(mime) ? "d" : "f", Long.toString(c.isNull(1) ? 0 : c.getLong(1)), Long.toString(c.isNull(2) ? 0 : c.getLong(2)), mime);
        }
    }
    public static int safOpenFd(String uri, String mode) throws IOException {
        ParcelFileDescriptor p = activity.getContentResolver().openFileDescriptor(Uri.parse(uri), mode);
        if (p == null) throw new FileNotFoundException(uri);
        try { return p.detachFd(); } finally { p.close(); }
    }
    public static String safCreate(String tree, String parent, String name, boolean dir) throws IOException {
        Uri parentUri = DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), parent);
        String mime = DocumentsContract.Document.MIME_TYPE_DIR;
        if (!dir) {
            mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT));
            if (mime == null) mime = "application/octet-stream";
        }
        Uri created = DocumentsContract.createDocument(activity.getContentResolver(), parentUri, mime, name);
        if (created == null) throw new IOException("createDocument returned null"); return created.toString();
    }
    public static String safRename(String tree, String doc, String newName) throws IOException {
        Uri renamed = DocumentsContract.renameDocument(activity.getContentResolver(), DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), doc), newName);
        if (renamed == null) throw new IOException("renameDocument returned null"); return renamed.toString();
    }
    public static void safRemove(String tree, String doc) throws IOException {
        if (!DocumentsContract.deleteDocument(activity.getContentResolver(), DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), doc))) throw new IOException("deleteDocument failed");
    }
    public static byte[] mediaThumbnail(String uri, int maxPx) {
        try {
            Bitmap bmp = activity.getContentResolver().loadThumbnail(Uri.parse(uri), new Size(maxPx, maxPx), null);
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            bmp.compress(Bitmap.CompressFormat.JPEG, 80, out); bmp.recycle();
            return out.toByteArray();
        } catch (Exception e) { return null; }
    }
    private static void job(String action, long id, String title, long done, long total) {
        Intent i = new Intent(activity, JobService.class).setAction(action).putExtra("id", id).putExtra("done", done).putExtra("total", total);
        if (title != null) i.putExtra("title", title);
        activity.startForegroundService(i);
    }
    public static void jobStarted(long id, String title) { job(JobService.ACTION_START, id, title, 0, 0); }
    public static void jobProgress(long id, long done, long total) { job(JobService.ACTION_PROGRESS, id, null, done, total); }
    public static void jobFinished(long id) { job(JobService.ACTION_FINISH, id, null, 0, 0); }
    public static boolean allFilesAccess() { return Build.VERSION.SDK_INT < 30 || Environment.isExternalStorageManager(); }
    public static void openAllFilesSettings() {
        try { activity.startActivity(new Intent("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION", Uri.parse("package:" + activity.getPackageName()))); }
        catch (Exception e) { activity.startActivity(new Intent("android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION")); }
    }
    public static void pickTree() {
        activity.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION), MainActivity.REQUEST_TREE);
    }
    public static String persistedTreeUris() {
        StringBuilder out = new StringBuilder();
        for (UriPermission p : activity.getContentResolver().getPersistedUriPermissions()) { if (p.isReadPermission()) out.append(rec(p.getUri().toString())); }
        return out.toString();
    }
    public static boolean hasTreeGrant(String uri) {
        for (UriPermission p : activity.getContentResolver().getPersistedUriPermissions()) { if (p.isReadPermission() && p.getUri().toString().equals(uri)) return true; }
        return false;
    }
    public static boolean releaseTreeGrant(String uri) {
        ContentResolver resolver = activity.getContentResolver();
        Uri parsed = Uri.parse(uri);
        int[] modes = {
            Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            Intent.FLAG_GRANT_READ_URI_PERMISSION,
        };
        for (int mode : modes) {
            try {
                resolver.releasePersistableUriPermission(parsed, mode);
                nativeOnTreeRevoked(uri);
                return true;
            } catch (SecurityException | IllegalArgumentException e) {
                // Try the read-only flag set next: read-only grants reject read+write.
            }
        }
        return false;
    }
    public static void multicastLock(boolean held) {
        if (multicast == null) {
            multicast = activity.getApplicationContext().getSystemService(android.net.wifi.WifiManager.class).createMulticastLock("rfa-mdns");
            multicast.setReferenceCounted(false);
        }
        if (held) multicast.acquire(); else if (multicast.isHeld()) multicast.release();
    }
    private static void ensureCapture() {
        if (capture != null) return;
        capture = new EditText(activity);
        capture.setAlpha(0f); capture.setSingleLine(true);
        capture.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            public void onTextChanged(CharSequence s, int a, int b, int c) {}
            public void afterTextChanged(Editable s) {
                if (forwarding || s.length() == 0) return;
                String text = s.toString();
                forwarding = true; s.clear(); forwarding = false;
                nativeOnTextCommitted(text);
            }
        });
    }
    public static void keyboardShow() {
        ensureCapture();
        if (capture.getParent() == null) ((ViewGroup) activity.findViewById(android.R.id.content)).addView(capture, new ViewGroup.LayoutParams(1, 1));
        capture.requestFocus();
        ((InputMethodManager) activity.getSystemService(InputMethodManager.class)).showSoftInput(capture, InputMethodManager.SHOW_IMPLICIT);
    }
    public static void keyboardHide() {
        InputMethodManager imm = activity.getSystemService(InputMethodManager.class);
        View focus = activity.getCurrentFocus();
        if (focus != null) imm.hideSoftInputFromWindow(focus.getWindowToken(), 0);
        if (capture != null) { capture.clearFocus(); imm.hideSoftInputFromWindow(capture.getWindowToken(), 0); }
    }
    public static void keyboardCommitText(String text) {
        ensureCapture();
        forwarding = true; capture.setText(text); capture.setSelection(text.length()); forwarding = false;
        nativeOnTextCommitted(text);
    }
    public static boolean clipboardSetText(String text) {
        ((ClipboardManager) activity.getSystemService(ClipboardManager.class)).setPrimaryClip(ClipData.newPlainText("RustyFiles", text));
        return true;
    }
    public static String clipboardGetText() {
        ClipboardManager cm = activity.getSystemService(ClipboardManager.class);
        if (!cm.hasPrimaryClip() || cm.getPrimaryClip() == null || cm.getPrimaryClip().getItemCount() == 0) return null;
        CharSequence text = cm.getPrimaryClip().getItemAt(0).coerceToText(activity);
        return text == null ? null : text.toString();
    }
    private static Uri sharedUri(String path) {
        try {
            File shared = new File(activity.getCacheDir(), "shared").getCanonicalFile(), file = new File(path).getCanonicalFile();
            if (!shared.equals(file.getParentFile()) || !file.isFile()) return null;
            return new Uri.Builder().scheme("content").authority(activity.getPackageName() + ".files").appendPath("shared").appendPath(file.getName()).build();
        } catch (IOException e) { return null; }
    }
    public static boolean shareFile(String path, String mime, String title) {
        Uri uri = sharedUri(path);
        if (uri == null) return false;
        activity.startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), title));
        return true;
    }
    public static boolean openFile(String path, String mime) {
        Uri uri = sharedUri(path);
        if (uri == null) return false;
        activity.startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        return true;
    }
    private Bridge() {}
}
