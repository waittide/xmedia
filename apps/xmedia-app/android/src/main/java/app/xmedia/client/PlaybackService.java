package app.xmedia.client;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.IBinder;

/** Owns the system media session while libmpv plays in the native process. */
public final class PlaybackService extends Service {
    private static final String CHANNEL = "playback";
    private static final int ID = 73;
    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private boolean focused;
    private boolean playing;
    private String title;
    private String artist = "";
    private android.graphics.Bitmap cover;
    private boolean metadataChanged;
    private long duration;
    private long basePosition;
    private long lastUpdate;
    private void applyCommand(int action, long position) {
        long now = android.os.SystemClock.elapsedRealtime();
        long current = basePosition + (playing ? now - lastUpdate : 0);
        if (action == 7) current = position;
        transport(action, position);
        if (action == 6) { stopSelf(); return; }
        publish(title, action == 1 || (playing && action != 2), duration, current);
    }
    private static native void transport(int command, long position);

    @Override public void onCreate() {
        super.onCreate();
        getSystemService(NotificationManager.class).createNotificationChannel(
            new NotificationChannel(CHANNEL, "媒体播放", NotificationManager.IMPORTANCE_LOW));
        audio = getSystemService(AudioManager.class);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            .setOnAudioFocusChangeListener(change -> {
                if (change < 0) { focused = false; applyCommand(2, 0); }
            }).build();
        session = new MediaSession(this, "XMedia");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { applyCommand(1, 0); }
            @Override public void onPause() { applyCommand(2, 0); }
            @Override public void onSkipToPrevious() { transport(4, 0); }
            @Override public void onSkipToNext() { transport(5, 0); }
            @Override public void onStop() { applyCommand(6, 0); }
            @Override public void onSeekTo(long position) { applyCommand(7, position); }
        });
        session.setActive(true);
    }

    private Notification.Action action(int id, int icon, String label) {
        Intent intent = new Intent(this, PlaybackService.class).putExtra("transport", id);
        PendingIntent send = PendingIntent.getService(this, id, intent, PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), label, send).build();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null) { stopSelf(); return START_NOT_STICKY; }
        if (intent.hasExtra("transport")) {
            if (title == null) stopSelf();
            else applyCommand(intent.getIntExtra("transport", 2), 0);
            return START_NOT_STICKY;
        }
        String next = intent.getStringExtra("title");
        if (next == null) { stopSelf(); return START_NOT_STICKY; }
        String subtitle = intent.getStringExtra("artist");
        byte[] bytes = intent.getByteArrayExtra("cover");
        metadataChanged = bytes != null || !artist.equals(subtitle);
        artist = subtitle == null ? "" : subtitle;
        if (bytes != null) cover = bytes.length == 0 ? null : android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
        long length = intent.getLongExtra("duration", 0);
        boolean active = intent.getBooleanExtra("playing", false);
        publish(next, active, length, intent.getLongExtra("position", 0));
        return START_NOT_STICKY;
    }

    private void publish(String next, boolean active, long length, long position) {
        if (next == null) return;
        basePosition = position;
        lastUpdate = android.os.SystemClock.elapsedRealtime();
        boolean changed = metadataChanged || !next.equals(title) || duration != length || active != playing;
        metadataChanged = false;
        title = next;
        playing = active;
        duration = length;
        session.setPlaybackState(new PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE |
                        PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS |
                        PlaybackState.ACTION_STOP | PlaybackState.ACTION_SEEK_TO)
            .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                      position, playing ? 1f : 0f).build());
        if (changed) {
            session.setMetadata(new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, duration).build());
            PendingIntent show = PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE);
            session.setSessionActivity(show);
            Notification notification = new Notification.Builder(this, CHANNEL)
                .setContentTitle(title).setContentText(artist).setLargeIcon(cover)
                .setContentIntent(show).setSmallIcon(android.R.drawable.ic_media_play)
                .setVisibility(Notification.VISIBILITY_PUBLIC).setCategory(Notification.CATEGORY_TRANSPORT)
                .addAction(action(4, android.R.drawable.ic_media_previous, "上一首"))
                .addAction(playing ? action(2, android.R.drawable.ic_media_pause, "暂停")
                                   : action(1, android.R.drawable.ic_media_play, "播放"))
                .addAction(action(5, android.R.drawable.ic_media_next, "下一首"))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2))
                .setOngoing(playing).setOnlyAlertOnce(true).build();
            startForeground(ID, notification);
        }
        if (playing && !focused) {
            focused = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focused) transport(2, 0);
        } else if (!playing && focused) {
            audio.abandonAudioFocusRequest(focus);
            focused = false;
        }
    }

    @Override public void onDestroy() {
        audio.abandonAudioFocusRequest(focus);
        session.release();
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
    @Override public IBinder onBind(Intent intent) { return null; }
}
