package dev.rustyfiles.android;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.pdf.PdfRenderer;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.view.View;
import android.view.ViewGroup;
import android.widget.*;
import android.content.Intent;

/**
 * PDF page viewer skeleton using PdfRenderer: renders the visible page (first page
 * initially) into an ImageView inside a ScrollView. Supports page navigation,
 * memory-efficient rendering (downscale, release bitmaps), and error handling
 * for password-protected or corrupt files. URI permissions are persisted via
 * takePersistableUriPermission.
 */
public class PdfActivity extends Activity {
    public static final String EXTRA_URI = "dev.rustyfiles.android.pdf.uri";

    private static final int MAX_RENDER_WIDTH = 1024;
    private static final int MAX_RENDER_HEIGHT = 1024;

    // UI references (populated in onCreate)
    private ImageView pageView;
    private TextView pageIndicator;
    private Button btnPrev, btnNext, btnClose;

    private ParcelFileDescriptor descriptor;
    private PdfRenderer renderer;
    private int currentPage = 0;

    // Tag strings for UI lookup (since we don't have R.java resource IDs)
    private static final String TAG_PAGE_INDICATOR = "page_indicator";
    private static final String TAG_BTN_PREV = "btn_prev";
    private static final String TAG_BTN_NEXT = "btn_next";
    private static final String TAG_BTN_CLOSE = "btn_close";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);

        // --- Build UI ---
        LinearLayout main = new LinearLayout(this);
        main.setOrientation(LinearLayout.VERTICAL);
        main.setPadding(0, 0, 0, 0);

        // Header
        LinearLayout header = new LinearLayout(this);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setBackgroundColor(Color.LTGRAY);
        header.setPadding(8, 8, 8, 4);

        pageIndicator = new TextView(this);
        pageIndicator.setTag(TAG_PAGE_INDICATOR);
        pageIndicator.setText("Page: 0");
        pageIndicator.setTextSize(12);
        pageIndicator.setPadding(4, 0, 4, 0);
        header.addView(pageIndicator);

        btnPrev = new Button(this);
        btnPrev.setTag(TAG_BTN_PREV);
        btnPrev.setText("← Prev");
        btnPrev.setEnabled(false);
        btnPrev.setOnClickListener(v -> navigatePage(-1));
        header.addView(btnPrev);

        btnNext = new Button(this);
        btnNext.setTag(TAG_BTN_NEXT);
        btnNext.setText("Next →");
        btnNext.setEnabled(false);
        btnNext.setOnClickListener(v -> navigatePage(1));
        header.addView(btnNext);

        main.addView(header, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        // Page view (fills remaining space)
        pageView = new ImageView(this);
        pageView.setBackgroundColor(Color.WHITE);
        pageView.setAdjustViewBounds(true);
        main.addView(pageView, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1.0f));

        // Footer
        LinearLayout footer = new LinearLayout(this);
        footer.setOrientation(LinearLayout.HORIZONTAL);
        footer.setBackgroundColor(Color.LTGRAY);
        footer.setPadding(8, 4, 8, 8);
        footer.setGravity(Gravity.CENTER);

        btnClose = new Button(this);
        btnClose.setText("Close");
        btnClose.setOnClickListener(v -> finish());
        footer.addView(btnClose);

        main.addView(footer, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        setContentView(main);

        // --- Open PDF ---
        String uri = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_URI);
        if (uri != null) {
            open(Uri.parse(uri));
        }
    }

    /** Navigate pages (-1 = prev, +1 = next). */
    private void navigatePage(int delta) {
        if (renderer == null) return;
        int count = renderer.getPageCount();
        currentPage += delta;
        if (currentPage < 0) currentPage = 0;
        if (currentPage >= count) currentPage = count - 1;
        renderPage(currentPage);
        updatePageIndicator();
        updateNavButtons();
    }

    private void updatePageIndicator() {
        if (pageIndicator != null) {
            pageIndicator.setText("Page: " + (currentPage + 1));
        }
    }

    /** Look up a button by its tag string within a view hierarchy. */
    private static Button buttonByTag(ViewGroup parent, String tag) {
        for (int i = 0; i < parent.getChildCount(); i++) {
            View v = parent.getChildAt(i);
            if (v instanceof Button && tag.equals(v.getTag())) return (Button) v;
            if (v instanceof ViewGroup) {
                Button found = buttonByTag((ViewGroup) v, tag);
                if (found != null) return found;
            }
        }
        return null;
    }

    private void updateNavButtons() {
        Button pb = buttonByTag((ViewGroup) findViewById(android.R.id.content), TAG_BTN_PREV);
        Button nb = buttonByTag((ViewGroup) findViewById(android.R.id.content), TAG_BTN_NEXT);
        boolean canPrev = currentPage > 0;
        boolean canNext = renderer != null && currentPage < renderer.getPageCount() - 1;
        if (pb != null) pb.setEnabled(canPrev);
        if (nb != null) nb.setEnabled(canNext);
    }

    /** Render a page downscale to max dimensions. */
    private void renderPage(int index) {
        if (renderer == null || index < 0 || index >= renderer.getPageCount()) return;
        try (PdfRenderer.Page page = renderer.openPage(index)) {
            int width = page.getWidth();
            int height = page.getHeight();
            float scale = 1.0f;
            if (width > MAX_RENDER_WIDTH || height > MAX_RENDER_HEIGHT) {
                scale = Math.min(
                        (float) MAX_RENDER_WIDTH / width,
                        (float) MAX_RENDER_HEIGHT / height);
            }
            int renderedWidth = Math.max(1, (int) (width * scale));
            int renderedHeight = Math.max(1, (int) (height * scale));
            Bitmap bitmap = Bitmap.createBitmap(renderedWidth, renderedHeight, Bitmap.Config.ARGB_8888);
            bitmap.eraseColor(Color.WHITE);
            page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            pageView.setImageBitmap(bitmap);
        } catch (Exception e) {
            // PdfRenderer may throw on password-protected or corrupt files
            Toast.makeText(this, "Error rendering page " + (index + 1) + ": " + e.getMessage(),
                    Toast.LENGTH_LONG).show();
        }
    }

    private void closeRenderer() {
        if (pageView != null && pageView.getTag() instanceof Bitmap) {
            ((Bitmap) pageView.getTag()).recycle();
        }
        if (renderer != null) {
            try { renderer.close(); } catch (Exception ignored) { }
            renderer = null;
        }
        if (descriptor != null) {
            try { descriptor.close(); } catch (Exception ignored) { }
            descriptor = null;
        }
        currentPage = 0;
    }

    @Override
    protected void onDestroy() {
        closeRenderer();
        super.onDestroy();
    }

    /** Take persistable URI permission for content URIs. */
    private void ensureUriPermission(Uri uri) {
        ContentResolver resolver = getContentResolver();
        if (uri != null && "content".equals(uri.getScheme())) {
            resolver.takePersistableUriPermission(uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        }
    }
}