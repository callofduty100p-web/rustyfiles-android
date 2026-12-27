package dev.rustyfiles.android;

import android.app.Activity;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Bundle;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/**
 * Minimal video playback shell: MediaPlayer renders to a SurfaceView with audio focus.
 * Playback controls, codec fallbacks and playlist logic will be driven from Rust or the
 * foreground PlayerService; this activity stays a thin platform surface.
 */
public class PlayerActivity extends Activity
        implements SurfaceHolder.Callback, MediaPlayer.OnPreparedListener, MediaPlayer.OnCompletionListener {
    public static final String EXTRA_URI = "dev.rustyfiles.android.uri";
    public static final String EXTRA_TITLE = "dev.rustyfiles.android.title";

    private SurfaceView surfaceView;
    private MediaPlayer player;
    private AudioManager audioManager;
    private AudioFocusRequest focusRequest;
    private Uri pendingUri;
    private boolean prepared;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        surfaceView = new SurfaceView(this);
        surfaceView.getHolder().addCallback(this);
        FrameLayout root = new FrameLayout(this);
        root.addView(surfaceView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(root);
        String uri = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_URI);
        if (uri != null) {
            pendingUri = Uri.parse(uri);
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        startPlayer(holder);
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        releasePlayer();
    }

    private void startPlayer(SurfaceHolder holder) {
        releasePlayer();
        if (pendingUri == null) {
            return;
        }
        try {
            prepared = false;
            player = new MediaPlayer();
            player.setAudioAttributes(new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                    .build());
            player.setSurface(holder.getSurface());
            player.setDataSource(this, pendingUri);
            player.setOnPreparedListener(this);
            player.setOnCompletionListener(this);
            requestAudioFocus();
            player.prepareAsync();
        } catch (Exception e) {
            releasePlayer();
        }
    }

    private void requestAudioFocus() {
        audioManager = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        if (audioManager == null) {
            return;
        }
        focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                        .build())
                .setOnAudioFocusChangeListener(state -> {
                    if (player == null) {
                        return;
                    }
                    if (state == AudioManager.AUDIOFOCUS_LOSS
                            || state == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                        if (player.isPlaying()) {
                            player.pause();
                        }
                    } else if (state == AudioManager.AUDIOFOCUS_GAIN && prepared) {
                        player.start();
                    }
                })
                .build();
        audioManager.requestAudioFocus(focusRequest);
    }

    private void releasePlayer() {
        prepared = false;
        if (player != null) {
            try {
                player.release();
            } catch (Exception ignored) {
            }
            player = null;
        }
        if (audioManager != null && focusRequest != null) {
            audioManager.abandonAudioFocusRequest(focusRequest);
            focusRequest = null;
        }
    }

    @Override
    public void onPrepared(MediaPlayer mp) {
        prepared = true;
        mp.start();
    }

    @Override
    public void onCompletion(MediaPlayer mp) {
        finish();
    }

    @Override
    protected void onPause() {
        if (player != null && player.isPlaying()) {
            player.pause();
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        releasePlayer();
        super.onDestroy();
    }
}
