package dev.rustyfiles.android;
import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.view.ViewGroup;
import android.widget.TextView;
/** WP-8 harness activity; WP-9 replaces this with the Rust UI shell. */
public class MainActivity extends Activity {
    static final int REQUEST_TREE = 4001;
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state); Bridge.attach(this);
        TextView text = new TextView(this);
        int pad = (int) (16 * getResources().getDisplayMetrics().density);
        text.setPadding(pad, pad, pad, pad);
        text.setText(Bridge.nativeSelfTest());
        setContentView(text, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }
    @Override public void onTrimMemory(int level) { super.onTrimMemory(level); if (level >= TRIM_MEMORY_RUNNING_LOW) Bridge.lowMemory(); }
    @Override public void onLowMemory() { super.onLowMemory(); Bridge.lowMemory(); }
    @Override protected void onActivityResult(int request, int result, Intent data) { super.onActivityResult(request, result, data); if (request == REQUEST_TREE) Bridge.onTreeResult(result, data); }
}
