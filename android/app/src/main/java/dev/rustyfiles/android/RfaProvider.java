package dev.rustyfiles.android;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.webkit.MimeTypeMap;
import java.io.*;
/** Minimal read-only FileProvider for cache/shared (share and open-with). */
public class RfaProvider extends ContentProvider {
    @Override public boolean onCreate() { return true; }
    @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return null; }
    @Override public Uri insert(Uri u, ContentValues v) { return null; } @Override public int delete(Uri u, String s, String[] a) { return 0; } @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
    private File resolve(Uri uri) throws FileNotFoundException {
        File base = new File(getContext().getCacheDir(), "shared");
        String name = uri.getLastPathSegment();
        try {
            File f = name == null ? null : new File(base, name).getCanonicalFile();
            if (f == null || !base.getCanonicalFile().equals(f.getParentFile()) || !f.isFile()) throw new FileNotFoundException(uri.toString());
            return f;
        } catch (IOException e) { throw new FileNotFoundException(uri.toString()); }
    }
    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        // Read-only provider: never hand out write descriptors to share/open-with receivers.
        if (!"r".equals(mode)) {
            throw new SecurityException("RfaProvider is read-only");
        }
        return ParcelFileDescriptor.open(resolve(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }
    @Override public String getType(Uri uri) {
        String name = uri.getLastPathSegment();
        int dot = name == null ? -1 : name.lastIndexOf('.');
        String mime = dot < 0 ? null : MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1).toLowerCase());
        return mime == null ? "application/octet-stream" : mime;
    }
}
