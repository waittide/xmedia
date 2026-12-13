package app.xmedia.client;

import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import dev.cpui.CpuiActivity;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;

public final class MainActivity extends CpuiActivity {
    // NativeActivity loads the shared object for ANativeActivity_onCreate. Load it
    // through the app class loader too so ART resolves our Java native methods.
    static { System.loadLibrary("xmedia_app_lib"); }
    private static final int OPEN_MEDIA = 41;
    private static final int OPEN_FONT = 42;
    private static final int OPEN_FOLDER = 43;
    private static native void selectedFolder(String path, String error);

    public void pickFolder() {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                    | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
            try { startActivityForResult(intent, OPEN_FOLDER); }
            catch (RuntimeException e) { selectedFolder("", "无法打开系统文件管理器"); }
        });
    }

    public String writeMedia(String tree, String path, String relative) {
        return MediaFolder.write(getContentResolver(), Uri.parse(tree), new File(path), relative);
    }
    private static native void selectedFont(String path, String error);

    public String storageRoots() {
        StringBuilder dirs = new StringBuilder();
        for (File root : getExternalFilesDirs(null)) {
            if (root != null && root.canWrite()) dirs.append(root.getAbsolutePath()).append('\n');
        }
        return dirs.toString();
    }

    public boolean reduceMotion() { return !android.animation.ValueAnimator.areAnimatorsEnabled(); }

    public String systemFonts() {
        if (android.os.Build.VERSION.SDK_INT < 31) return "";
        try {
            android.text.TextPaint paint = new android.text.TextPaint();
            paint.setTypeface(android.graphics.Typeface.DEFAULT);
            paint.setTextSize(16);
            android.graphics.text.PositionedGlyphs glyphs = android.graphics.text.TextRunShaper.shapeTextRun(
                    "A书", 0, 2, 0, 2, 0, 0, false, paint);
            java.util.LinkedHashSet<String> paths = new java.util.LinkedHashSet<>();
            for (int i = 0; i < glyphs.glyphCount(); i++) {
                android.graphics.fonts.Font font = glyphs.getFont(i);
                File file = font.getFile();
                // CPUI chooses the locale-specific face in a system TTC on its own.
                if (file != null && file.canRead() && font.getTtcIndex() == 0) paths.add(file.getPath());
            }
            return String.join("\n", paths);
        } catch (RuntimeException ignored) { return ""; }
    }
    private static native void selected(String path, String error);

    private static native boolean goBack();
    @Override protected void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        if (state == null) openShared(getIntent());
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                () -> { if (!goBack()) moveTaskToBack(true); });
        }
    }

    private volatile boolean popupOpen;
    @Override public void setBackHandled(boolean on) {
        popupOpen = on;
        super.setBackHandled(on);
    }

    @Override @SuppressWarnings("deprecation") public void onBackPressed() {
        if (popupOpen || !goBack()) super.onBackPressed();
    }

    private void openShared(Intent intent) {
        if (!Intent.ACTION_VIEW.equals(intent.getAction())) return;
        Uri uri = intent.getData();
        if (uri != null && "content".equals(uri.getScheme())) {
            new android.app.AlertDialog.Builder(this).setTitle("导入到 XMedia 本机媒体库？")
                .setNegativeButton("取消", null)
                .setPositiveButton("导入", (dialog, which) -> new Thread(() -> copyDocument(uri), "media-import").start())
                .show();
        }
    }
    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        openShared(intent);
    }

    private android.speech.tts.TextToSpeech voice;
    private String pendingText;
    private float speechRate;
    private boolean ready;
    public void speak(String text, float rate) {
        runOnUiThread(() -> {
            pendingText = text;
            speechRate = rate;
            if (text.isEmpty()) { if (voice != null) voice.stop(); return; }
            if (voice == null) {
                voice = new android.speech.tts.TextToSpeech(this, status -> runOnUiThread(() -> {
                    ready = status == android.speech.tts.TextToSpeech.SUCCESS;
                    if (ready) readPending();
                    else {
                        android.widget.Toast.makeText(this, "系统语音引擎不可用", android.widget.Toast.LENGTH_SHORT).show();
                        if (voice != null) voice.shutdown();
                        voice = null;
                    }
                }));
            } else if (ready) readPending();
        });
    }
    private void readPending() {
        if (voice == null || pendingText.isEmpty()) return;
        voice.stop();
        voice.setSpeechRate(speechRate);
        if (pendingText.codePoints().anyMatch(c -> c >= 0x4e00 && c <= 0x9fff)) voice.setLanguage(java.util.Locale.SIMPLIFIED_CHINESE);
        else voice.setLanguage(java.util.Locale.getDefault());
        int limit = android.speech.tts.TextToSpeech.getMaxSpeechInputLength();
        for (int start = 0; start < pendingText.length();) {
            int end = Math.min(start + limit, pendingText.length());
            if (Character.isHighSurrogate(pendingText.charAt(end - 1)) && end < pendingText.length()) end--;
            voice.speak(pendingText.substring(start, end), android.speech.tts.TextToSpeech.QUEUE_ADD, null, "chapter-" + start);
            start = end;
        }
    }
    @Override protected void onDestroy() {
        if (voice != null) { voice.shutdown(); voice = null; }
        stopService(new Intent(this, PlaybackService.class));
        super.onDestroy();
    }

    public void mediaState(String title, String artist, byte[] cover, boolean playing, long position, long duration) {
        Intent service = new Intent(this, PlaybackService.class);
        if (title.isEmpty()) { stopService(service); return; }
        if (cover != null) service.putExtra("cover", cover);
        service.putExtra("artist", artist).putExtra("title", title).putExtra("playing", playing)
            .putExtra("position", position).putExtra("duration", duration);
        startForegroundService(service);
    }

    public void pickFont() { pickDocument(OPEN_FONT); }
    public void pickMedia() { pickDocument(OPEN_MEDIA); }
    private void pickDocument(int request) {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
            try { startActivityForResult(intent, request); }
            catch (Exception e) { deliver(request, "", e.toString()); }
        });
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == OPEN_FOLDER) {
            if (result != RESULT_OK || data == null || data.getData() == null) {
                selectedFolder("", "");
                return;
            }
            Uri tree = data.getData();
            new Thread(() -> {
                String error = MediaFolder.authorize(getContentResolver(), tree);
                selectedFolder(error.isEmpty() ? tree.toString() : "", error);
            }, "xmedia-folder").start();
            return;
        }
        if (request != OPEN_MEDIA && request != OPEN_FONT) return;
        if (result != RESULT_OK || data == null || data.getData() == null) {
            selected("", "");
            return;
        }
        Uri uri = data.getData();
        new Thread(() -> copyDocument(uri, request), "xmedia-import").start();
    }

    private static void deliver(int request, String path, String error) {
        if (request == OPEN_FONT) selectedFont(path, error);
        else selected(path, error);
    }

    private void copyDocument(Uri uri) { copyDocument(uri, OPEN_MEDIA); }
    private void copyDocument(Uri uri, int request) {
        File destination = null;
        try {
            String name = null;
            try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                if (c != null && c.moveToFirst()) name = c.getString(0);
            }
            if (name == null || name.isEmpty() || name.contains("/") || name.equals("..") || name.equals(".")) {
                throw new IllegalArgumentException("无法获取文件名");
            }
            File dir = new File(getCacheDir(), "media-" + java.util.UUID.randomUUID());
            if (!dir.mkdir()) throw new java.io.IOException("无法创建导入目录");
            destination = new File(dir, name);
            try (InputStream input = getContentResolver().openInputStream(uri);
                 FileOutputStream output = new FileOutputStream(destination)) {
                byte[] block = new byte[65536];
                int n;
                long total = 0;
                while ((n = input.read(block)) != -1) {
                    total += n;
                    if (request == OPEN_FONT && total > 64L * 1024 * 1024) throw new java.io.IOException("字体超过 64 MiB");
                    output.write(block, 0, n);
                }
            }
            deliver(request, destination.getAbsolutePath(), "");
        } catch (Exception e) {
            if (destination != null) destination.delete();
            deliver(request, "", e.toString());
        }
    }
}
