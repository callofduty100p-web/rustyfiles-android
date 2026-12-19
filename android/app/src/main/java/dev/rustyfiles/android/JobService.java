package dev.rustyfiles.android;
import android.app.*;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
/** Foreground service showing one aggregate progress notification for jobs. */
public class JobService extends Service {
    static final String ACTION_START = "dev.rustyfiles.action.JOB_START";
    static final String ACTION_PROGRESS = "dev.rustyfiles.action.JOB_PROGRESS";
    static final String ACTION_FINISH = "dev.rustyfiles.action.JOB_FINISH";
    private static final String CHANNEL = "jobs";
    private String title = "";
    @Override public IBinder onBind(Intent intent) { return null; }
    @Override public void onCreate() {
        super.onCreate();
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel(CHANNEL, getString(R.string.jobs_channel), NotificationManager.IMPORTANCE_LOW));
    }
    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? ACTION_FINISH : String.valueOf(intent.getAction());
        if (intent != null && intent.hasExtra("title")) title = intent.getStringExtra("title");
        long done = intent == null ? 0 : intent.getLongExtra("done", 0);
        long total = intent == null ? 0 : intent.getLongExtra("total", 0);
        boolean ongoing = !ACTION_FINISH.equals(action);
        Notification.Builder b = new Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.stat_sys_download).setContentTitle(title.isEmpty() ? getString(R.string.app_name) : title).setOnlyAlertOnce(true).setOngoing(ongoing);
        if (total > 0) b.setProgress(100, (int) Math.min(100, done * 100 / total), false);
        startForeground(1, b.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        if (!ongoing) { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(); }
        return START_NOT_STICKY;
    }
}
