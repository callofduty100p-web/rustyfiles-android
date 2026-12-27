package dev.rustyfiles.android;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.pdf.PdfRenderer;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.view.ViewGroup;
import android.widget.*;
import android.content.Intent;
import android.widget.LinearLayout.LayoutParams;
import android.widget.Gravity;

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

    // Bitmap lifecycle
    private Bitmap currentBitmap;

    private ParcelFileDescriptor descriptor;
    private PdfRenderer renderer;
    private int currentPage = 0;

    // Tag strings for UI lookup (since we don't have R.java resource IDs)
    private static final String TAG_PAGE_INDICATOR = "page_indicator";
    private static final String TAG_BTN_PREV = "btn_prev";
    private static final String TAG_BTN_NEXT = "btn_next";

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

    /** Look up a button by its tag string within the content view. */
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
        // Use direct field references since btnPrev/btnNext are now instance fields
        boolean canPrev = currentPage > 0;
        boolean canNext = renderer != null && currentPage < renderer.getPageCount() - 1;
        if (btnPrev != null) btnPrev.setEnabled(canPrev);
        if (btnNext != null) btnNext.setEnabled(canNext);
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
            // Recycle prior bitmap if any
            if (currentBitmap != null && !currentBitmap.isRecycled()) {
                currentBitmap.recycle();
            }
            currentBitmap = bitmap;
            pageView.setImageBitmap(bitmap);
        } catch (Exception e) {
            // PdfRenderer may throw on password-protected or corrupt files
            Toast.makeText(this, "Error rendering page " + (index + 1) + ": " + e.getMessage(),
                    Toast.LENGTH_LONG).show();
        }
    }

    private void closeRenderer() {
        if (currentBitmap != null && !currentBitmap.isRecycled()) {
            currentBitmap.recycle();
            currentBitmap = null;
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
        updatePageIndicator();
        updateNavButtons();
    }

    @Override
    protected void onDestroy() {
        closeRenderer();
        super.onDestroy();
    }

    /** Take persistable URI permission for content URIs. */
    private void ensureUriPermission(Uri uri) {
        if (uri == null) return;
        ContentResolver resolver = getContentResolver();
        if ("content".equals(uri.getScheme())) {
            try {
                resolver.takePersistableUriPermission(uri,
                        Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (SecurityException e) {
                // If read grant fails, try read+write; but only read is required for PDF rendering.
                // Fall through silently; renderer will handle access error.
            }
        }
    }

    /** Open a PDF URI: take URI permission, open file descriptor, create renderer, render page 0. */
    private void open(Uri uri) {
        ensureUriPermission(uri);
        try {
            // Take persistable URI permission for content URIs (API 19+)
            ContentResolver resolver = getContentResolver();
            if ("content".equals(uri.getScheme())) {
                resolver.takePersistableUriPermission(uri,
                        Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            }
            descriptor = resolver.openFileDescriptor(uri, "r");
            if (descriptor == null) {
                showError("No file descriptor for URI: " + uri);
                return;
            }
            renderer = new PdfRenderer(descriptor);
            renderPage(0);
            updatePageIndicator();
            updateNavButtons();
        } catch (Exception e) {
            // PdfRenderer may throw on password-protected or corrupt files
            closeRenderer();
            showError("Failed to open PDF: " + e.getMessage());
        }
    }

    private void showError(String message) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show();
        finish();
    }
}