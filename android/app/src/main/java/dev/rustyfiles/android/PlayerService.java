package dev.rustyfiles.android;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.media.MediaPlayer;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;
import android.view.View;

/**
 * Foreground media playback service skeleton with MediaSession notification controls.
 * Actual playback orchestration and UI state stay in Rust; this service only keeps a
 * MediaPlayer alive with a mediaPlayback foreground notification.
 */
public class PlayerService extends Service {
    private static final String CHANNEL_ID = "rfa_playback";
    private static final int NOTIFICATION_ID = 42;
    private MediaPlayer player;
    private MediaSession session;
    private String title = "Playback";

    @Override
    public void onCreate() {
        super.onCreate();
        createChannel();
        session = new MediaSession(this, "RustyFiles");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                if (player != null && !player.isPlaying()) {
                    player.start();
                    updateState(PlaybackState.STATE_PLAYING);
                }
            }

            @Override
            public void onPause() {
                if (player != null && player.isPlaying()) {
                    player.pause();
                    updateState(PlaybackState.STATE_PAUSED);
                }
            }

            @Override
            public void onStop() {
                stopSelf();
            }
        });
        session.setActive(true);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String uri = intent == null ? null : intent.getStringExtra(PlayerActivity.EXTRA_URI);
        if (intent != null && intent.getStringExtra(PlayerActivity.EXTRA_TITLE) != null) {
            title = intent.getStringExtra(PlayerActivity.EXTRA_TITLE);
        }
        // API 34+ requires explicit foreground service type when calling startForeground
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKES) {
            Notification notification = new Notification.Builder(this, CHANNEL_ID)
                    .setForegroundServiceType(Notification.FOREGROUND_SERVICE_MEDIA_PLAYBACK)
                    .setContentTitle(title)
                    .setSmallIcon(android.R.drawable.ic_media_play)
                    .setContentIntent(buildNotificationContentIntent())
                    .setOngoing(true)
                    .setVisibility(Notification.VISIBILITY_PUBLIC)
                    .build();
            startForeground(NOTIFICATION_ID, notification);
        } else {
            startForeground(NOTIFICATION_ID, buildNotification());
        }
        if (uri != null) {
            prepare(Uri.parse(uri));
        }
        return START_NOT_STICKY;
    }

    private PendingIntent buildNotificationContentIntent() {
        Intent open = new Intent(this, PlayerActivity.class);
        open.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        return PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE);
    }

    private void prepare(Uri uri) {
        releasePlayer();
        try {
            player = new MediaPlayer();
            player.setDataSource(this, uri);
            player.setOnPreparedListener(mp -> {
                mp.start();
                updateState(PlaybackState.STATE_PLAYING);
                updateNotification();
            });
            player.setOnCompletionListener(mp -> stopSelf());
            player.prepareAsync();
            updateState(PlaybackState.STATE_BUFFERING);
        } catch (Exception e) {
            releasePlayer();
        }
    }

    private void updateState(int state) {
        if (session != null) {
            session.setPlaybackState(new PlaybackState.Builder()
                    .setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1.0f)
                    .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                            | PlaybackState.ACTION_STOP)
                    .build());
        }
        updateNotification();
    }

    private void createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationChannel channel = new NotificationChannel(
                    CHANNEL_ID, "Media playback", NotificationManager.IMPORTANCE_LOW);
            NotificationManager nm = getSystemService(NotificationManager.class);
            if (nm != null) {
                nm.createNotificationChannel(channel);
            }
        }
    }

    private Notification buildNotification() {
        Intent open = new Intent(this, PlayerActivity.class);
        PendingIntent content = PendingIntent.getActivity(
                this, 0, open, PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder builder = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                ? new Notification.Builder(this, CHANNEL_ID)
                : new Notification.Builder(this);
        return builder
                .setContentTitle(title)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentIntent(content)
                .setOngoing(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .build();
    }

    private void updateNotification() {
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (nm != null) {
            nm.notify(NOTIFICATION_ID, buildNotification());
        }
    }

    private void releasePlayer() {
        if (player != null) {
            try {
                player.release();
            } catch (Exception ignored) {
            }
            player = null;
        }
    }

    @Override
    public void onDestroy() {
        releasePlayer();
        if (session != null) {
            session.setActive(false);
            session.release();
            session = null;
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
