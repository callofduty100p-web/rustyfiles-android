package dev.rustyfiles.android;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Bundle;

/**
 * Thin launcher activity: hosts the Rust Slint UI (NativeActivity + librfa_ui.so) and
 * forwards SAF folder-picker, permission and view/share activity results to Bridge/events.
 * All application logic remains in Rust.
 */
public class RfaActivity extends NativeActivity {
    private static final String KEY_PENDING_URI = "pending_uri";
    private static final String KEY_PENDING_MIME = "pending_mime";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // Restore pending intent URI/mime across configuration changes, if previously saved.
        Bridge.restorePendingIntent(state);
        Bridge.onIncomingIntent(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        Bridge.onIncomingIntent(intent);
    }

    @Override
    protected void onSaveInstanceState(Bundle outState) {
        super.onSaveInstanceState(outState);
        // Persist pending intent URI/mime so it survives activity recreation.
        Bridge.savePendingIntent(outState);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == MainActivity.REQUEST_TREE) {
            Bridge.onTreeResult(result, data);
        }
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level >= TRIM_MEMORY_RUNNING_LOW) {
            Bridge.lowMemory();
        }
    }

    @Override
    public void onLowMemory() {
        super.onLowMemory();
        Bridge.lowMemory();
    }

    @Override
    protected void onDestroy() {
        Bridge.detach(this);
        super.onDestroy();
    }
}
