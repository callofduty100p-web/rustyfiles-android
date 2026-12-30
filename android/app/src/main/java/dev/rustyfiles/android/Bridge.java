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
/** Static JNI surface for rfa-android; all logic and UI state live in Rust. */
public final class Bridge {
    static { System.loadLibrary("rfa_android"); }
    private static Activity activity;
    private static EditText capture;
    private static boolean forwarding;
    private static final CursorSessions<Cursor> SESSIONS = new CursorSessions<>();
    private static final String EXTERNAL_STORAGE = "com.android.externalstorage.documents";
    private static native void nativeInit();
    private static native void nativeOnLowMemory();
    private static native void nativeOnTreePicked(String uri);
    private static native void nativeOnTreeRevoked(String uri);
    private static native void nativeOnTextCommitted(String text);
    public static native int nativeGlobalRefs();
    public static native String nativeSelfTest();
    static void attach(Activity a) { activity = a; nativeInit(); }
    static void lowMemory() { nativeOnLowMemory(); }
    static void onTreeResult(int result, Intent data) {
        if (result != Activity.RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        int flags = Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
        try { activity.getContentResolver().takePersistableUriPermission(uri, flags); }
        catch (SecurityException e) {
            try { activity.getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION); }
            catch (SecurityException denied) { return; }
        }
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
    /** True if the provider answers for this exact document id. */
    private static boolean exists(Uri tree, String id) {
        String[] cols = { DocumentsContract.Document.COLUMN_DOCUMENT_ID };
        try (Cursor c = activity.getContentResolver().query(DocumentsContract.buildDocumentUriUsingTree(tree, id), cols, null, null, null)) {
            return c != null && c.moveToFirst();
        } catch (SecurityException e) {
            throw e;
        } catch (RuntimeException e) {
            return false;
        }
    }
    /**
     * Rust names a child "parentId/name". Local storage ids really look like that;
     * other providers use opaque ids, so those are found by display name.
     */
    private static String docId(Uri tree, String id) throws IOException {
        if (EXTERNAL_STORAGE.equals(tree.getAuthority()) || exists(tree, id)) return id;
        int slash = id.lastIndexOf('/');
        if (slash <= 0) throw new FileNotFoundException("ENOENT: " + id);
        String parent = docId(tree, id.substring(0, slash)), name = id.substring(slash + 1), found = null;
        String[] cols = { DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME };
        try (Cursor c = activity.getContentResolver().query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent), cols, null, null, null)) {
            while (c != null && c.moveToNext()) {
                if (!name.equals(c.getString(1))) continue;
                // Providers may allow duplicate names; guessing could delete the wrong file.
                if (found != null) throw new IOException("ambiguous document name: " + name);
                found = c.getString(0);
            }
        }
        if (found == null) throw new FileNotFoundException("ENOENT: " + id);
        return found;
    }
    private static Uri documentUri(String tree, String doc) throws IOException {
        Uri treeUri = Uri.parse(tree);
        return DocumentsContract.buildDocumentUriUsingTree(treeUri, docId(treeUri, doc));
    }
    public static long safListOpen(String tree, String doc) throws IOException {
        Uri treeUri = Uri.parse(tree);
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId(treeUri, doc));
        String[] cols = { DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED };
        Cursor c = activity.getContentResolver().query(children, cols, null, null, null);
        if (c == null) throw new IllegalStateException("query returned null cursor");
        return SESSIONS.add(c);
    }
    public static String safListPage(long session, int limit) {
        return SESSIONS.use(session, c -> {
            StringBuilder out = new StringBuilder();
            int n = 0;
            while (n++ < limit && c.moveToNext()) {
                String name = c.isNull(0) ? "" : c.getString(0), mime = c.isNull(1) ? "" : c.getString(1);
                boolean dir = DocumentsContract.Document.MIME_TYPE_DIR.equals(mime);
                long size = c.isNull(2) ? 0 : c.getLong(2), modified = c.isNull(3) ? 0 : c.getLong(3);
                out.append(rec(name, dir ? "d" : "f", Long.toString(size), Long.toString(modified), mime));
            }
            return (c.getPosition() >= c.getCount() - 1 ? "D\n" : "M\n") + out;
        });
    }
    public static void safListClose(long session) { SESSIONS.close(session); }
    public static String safStat(String tree, String doc) throws IOException {
        Uri uri = documentUri(tree, doc);
        String[] cols = { DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED };
        try (Cursor c = activity.getContentResolver().query(uri, cols, null, null, null)) {
            if (c == null || !c.moveToFirst()) throw new FileNotFoundException("ENOENT: " + doc);
            String mime = c.isNull(0) ? "" : c.getString(0);
            return rec(DocumentsContract.Document.MIME_TYPE_DIR.equals(mime) ? "d" : "f", Long.toString(c.isNull(1) ? 0 : c.getLong(1)), Long.toString(c.isNull(2) ? 0 : c.getLong(2)), mime);
        }
    }
    public static int safOpenFd(String uri, String mode) throws IOException {
        Uri target = Uri.parse(uri);
        if (!"content".equals(target.getScheme())) throw new FileNotFoundException("ENOENT: not a content URI: " + uri);
        if (DocumentsContract.isDocumentUri(activity, target) && target.getPathSegments().contains("tree")) {
            Uri tree = DocumentsContract.buildTreeDocumentUri(target.getAuthority(), DocumentsContract.getTreeDocumentId(target));
            target = DocumentsContract.buildDocumentUriUsingTree(tree, docId(tree, DocumentsContract.getDocumentId(target)));
        }
        ParcelFileDescriptor p = activity.getContentResolver().openFileDescriptor(target, mode);
        if (p == null) throw new FileNotFoundException(uri);
        try { return p.detachFd(); } finally { p.close(); }
    }
    public static String safCreate(String tree, String parent, String name, boolean dir) throws IOException {
        Uri parentUri = documentUri(tree, parent);
        String mime = DocumentsContract.Document.MIME_TYPE_DIR;
        if (!dir) {
            mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT));
            if (mime == null) mime = "application/octet-stream";
        }
        Uri created = DocumentsContract.createDocument(activity.getContentResolver(), parentUri, mime, name);
        if (created == null) throw new IOException("createDocument returned null"); return created.toString();
    }
    public static String safRename(String tree, String doc, String newName) throws IOException {
        Uri renamed = DocumentsContract.renameDocument(activity.getContentResolver(), documentUri(tree, doc), newName);
        if (renamed == null) throw new IOException("renameDocument returned null"); return renamed.toString();
    }
    public static void safRemove(String tree, String doc) throws IOException {
        if (!DocumentsContract.deleteDocument(activity.getContentResolver(), documentUri(tree, doc))) throw new IOException("deleteDocument failed");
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
        try {
            activity.getContentResolver().releasePersistableUriPermission(Uri.parse(uri), Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            nativeOnTreeRevoked(uri);
            return true;
        } catch (SecurityException e) { return false; }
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
    private static Uri openUri(String path) {
        try {
            File openDir = new File(activity.getCacheDir(), "open").getCanonicalFile(), file = new File(path).getCanonicalFile();
            if (!openDir.equals(file.getParentFile()) || !file.isFile()) return null;
            return new Uri.Builder().scheme("content").authority(activity.getPackageName() + ".files").appendPath("open").appendPath(file.getName()).build();
        } catch (IOException e) { return null; }
    }
    public static boolean openFile(String path, String mime) {
        Uri uri = openUri(path);
        if (uri == null) return false;
        activity.startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        return true;
    }
    private Bridge() {}
}
