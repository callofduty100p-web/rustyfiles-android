package dev.rustyfiles.android;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.pdf.PdfRenderer;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.ScrollView;

/**
 * Minimal PDF page viewer skeleton using PdfRenderer: renders the visible page (first page
 * initially) into an ImageView inside a ScrollView. Page navigation/search/annotations stay
 * out of scope for this initial code pass.
 */
public class PdfActivity extends Activity {
    public static final String EXTRA_URI = "dev.rustyfiles.android.pdf.uri";

    private ParcelFileDescriptor descriptor;
    private PdfRenderer renderer;
    private ImageView pageView;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        pageView = new ImageView(this);
        pageView.setBackgroundColor(Color.WHITE);
        pageView.setAdjustViewBounds(true);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(pageView, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        setContentView(scroll);
        String uri = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_URI);
        if (uri != null) {
            open(Uri.parse(uri));
        }
    }

    private void open(Uri uri) {
        try {
            descriptor = getContentResolver().openFileDescriptor(uri, "r");
            if (descriptor == null) {
                return;
            }
            renderer = new PdfRenderer(descriptor);
            renderPage(0);
        } catch (Exception e) {
            closeRenderer();
        }
    }

    private void renderPage(int index) {
        if (renderer == null || index < 0 || index >= renderer.getPageCount()) {
            return;
        }
        try (PdfRenderer.Page page = renderer.openPage(index)) {
            int width = Math.max(1, page.getWidth());
            int height = Math.max(1, page.getHeight());
            Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            bitmap.eraseColor(Color.WHITE);
            page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            pageView.setImageBitmap(bitmap);
        } catch (Exception ignored) {
        }
    }

    private void closeRenderer() {
        if (renderer != null) {
            try {
                renderer.close();
            } catch (Exception ignored) {
            }
            renderer = null;
        }
        if (descriptor != null) {
            try {
                descriptor.close();
            } catch (Exception ignored) {
            }
            descriptor = null;
        }
    }

    @Override
    protected void onDestroy() {
        closeRenderer();
        super.onDestroy();
    }
}
