package com.phistudio.alpha;

import android.app.Activity;
import android.content.*;
import android.database.Cursor;
import android.provider.OpenableColumns;
import android.graphics.Color;
import android.graphics.SurfaceTexture;
import android.graphics.Rect;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;
import org.json.JSONObject;
import quad_native.QuadNative;

public final class Studio extends Activity implements TextureView.SurfaceTextureListener {
    static { System.loadLibrary("phi_alpha"); }
    private static native String command(String root, String json);
    private static native void transport(int ms, boolean play, float rate);
    private static native void layout(float x, float y, float width, float height);
    private static native int clock();
    private static native String media();
    private static native void levels(float music, float hits);
    private static native void suspend();

    private static final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Handler timer = new Handler(Looper.getMainLooper());
    private WebView web;
    private TextureView preview;
    private Surface target;
    private FrameLayout root;
    private String pendingImport;
    private boolean resumed;
    private int lastTime = -1;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        root = new FrameLayout(this);
        QuadNative.initializeContext(this);
        QuadNative.activityOnCreate(this);
        web = new WebView(this);
        web.setBackgroundColor(Color.rgb(25,26,28));
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setBlockNetworkLoads(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setDomStorageEnabled(false);
        web.setWebViewClient(new WebViewClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                if ("https://alpha.invalid/studio.ttf".equals(r.getUrl().toString())) {
                    try {
                        return new WebResourceResponse("font/ttf", null, getAssets().open("fonts/phira.ttf"));
                    } catch (IOException ignored) { /* CSS falls back to the device font. */ }
                }
                return null;
            }
            @Override public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
                return true;
            }
        });
        web.addJavascriptInterface(new Bridge(), "Phi");
        root.addView(web, -1, -1);
        // Composite native frames above the opaque WebView. Keep the GL
        // surface alive for audio, even when the editor covers the preview.
        preview = new TextureView(this);
        preview.setSurfaceTextureListener(this);
        preview.setClipBounds(new Rect(0,0,1,1));
        preview.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        root.addView(preview, -1, -1);
        if (Build.VERSION.SDK_INT >= 30) {
            root.setOnApplyWindowInsetsListener((v, insets) -> {
                android.graphics.Insets edges = insets.getInsets(WindowInsets.Type.displayCutout()
                    | WindowInsets.Type.systemBars() | WindowInsets.Type.ime());
                v.setPadding(edges.left, edges.top, edges.right, edges.bottom);
                return insets;
            });
        }
        setContentView(root);
        setFullScreen(true);
        try (InputStream stream = getAssets().open("index.html")) {
            String html = new String(read(stream, 2 * 1024 * 1024), StandardCharsets.UTF_8);
            web.loadDataWithBaseURL("https://alpha.invalid/", html, "text/html", "UTF-8", null);
        } catch (IOException e) {
            Toast.makeText(this, "Cannot load Alpha", Toast.LENGTH_LONG).show();
            finish();
        }
    }

    private static byte[] read(InputStream stream, int limit) throws IOException {
        if (stream == null) throw new IOException("Cannot read document");
        ByteArrayOutputStream data = new ByteArrayOutputStream();
        byte[] block = new byte[16384];
        int n;
        while ((n = stream.read(block)) != -1) {
            if (data.size() + n > limit) throw new IOException("File exceeds the Alpha size limit");
            data.write(block, 0, n);
        }
        return data.toByteArray();
    }

    private void script(String js) {
        if (web != null) web.evaluateJavascript(js, null);
    }

    private void reply(String json) {
        runOnUiThread(() -> script("window.receive?.(" + JSONObject.quote(json) + ")"));
    }

    private void error(String reason) {
        reply("{\"error\":" + JSONObject.quote(reason) + "}");
    }

    private final class Bridge {
        @JavascriptInterface public void post(String message) {
            // Mixed selections can contain up to 20,000 note indices and channel/event pairs.
            if (message.length() > 320 * 1024) { error("Command too long"); return; }
            try {
                String op = new JSONObject(message).getString("op");
                if ("import".equals(op) || "archive".equals(op) || "audio".equals(op) || "image".equals(op)) {
                    runOnUiThread(() -> {
                        if (pendingImport != null) return;
                        pendingImport = message;
                        Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                            .addCategory(Intent.CATEGORY_OPENABLE)
                            .setType("audio".equals(op) ? "audio/*" : "image".equals(op) ? "image/*" : "*/*");
                        try { startActivityForResult(picker, 14); }
                        catch (ActivityNotFoundException e) {
                            pendingImport = null;
                            error("Document picker unavailable");
                        }
                    });
                } else {
                    execute(message, null);
                }
            } catch (Exception e) { error("Invalid editor command"); }
        }

        @JavascriptInterface public void viewport(float x, float y, float w, float h) {
            runOnUiThread(() -> {
                if (web == null) return;
                int width = preview.getWidth(), height = preview.getHeight();
                if (w <= 0 || h <= 0) {
                    preview.setClipBounds(new Rect(0,0,1,1));
                    layout(0,0,0,0);
                    return;
                }
                preview.setClipBounds(new Rect(Math.round(width*x), Math.round(height*y),
                        Math.round(width*(x+w)), Math.round(height*(y+h))));
                layout(x,y,Math.min(w,1f),Math.min(h,1f));
                preview.setAlpha(1f);
            });
        }

        @JavascriptInterface public void move(int ms, boolean play, float rate) {
            runOnUiThread(() -> {
                if (resumed) {
                    transport(ms, play, rate);
                    if (play) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                    else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                }
            });
        }

        @JavascriptInterface public void configure(String settings) {
            if (settings.length() > 16384) return;
            worker.execute(() -> {
                try {
                    JSONObject action = new JSONObject(settings);
                    action.put("op", "configure").put("revision", 0);
                    String result = command(getFilesDir().getAbsolutePath(), action.toString());
                    if (result != null && new JSONObject(result).optBoolean("configured")) return;
                } catch (Exception ignored) { /* Report independently of any edit in flight. */ }
                runOnUiThread(() -> script("window.preferenceError?.()"));
            });
        }

        @JavascriptInterface public void volume(float music, float hits) {
            levels(music, hits);
        }

        @JavascriptInterface public void close() {
            runOnUiThread(() -> finish());
        }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 14 || pendingImport == null) return;
        String action = pendingImport;
        pendingImport = null;
        if (result != RESULT_OK || data == null || data.getData() == null) {
            error("Import cancelled");
            return;
        }
        execute(action, data.getData());
    }

    private String displayName(Uri uri) {
        try (Cursor cursor = getContentResolver().query(uri,
                new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) return cursor.getString(0);
        } catch (RuntimeException ignored) { /* Generic name on providers without metadata. */ }
        return null;
    }

    private void execute(String json, Uri input) {
        worker.execute(() -> {
            File incoming = null, outgoing = null;
            try {
                JSONObject request = new JSONObject(json);
                String op = request.getString("op");
                if (input != null) {
                    if (!"content".equals(input.getScheme())) throw new IOException("Choose a local document");
                    boolean zip = "archive".equals(op);
                    boolean audio = "audio".equals(op), picture = "image".equals(op);
                    if (zip || audio || picture) request.put("name", displayName(input));
                    incoming = new File(getFilesDir(), audio || picture ? "incoming.media" : zip ? "incoming.zip" : "incoming.json");
                    int limit = audio ? 64 : picture ? 32 : zip ? 256 : 8;
                    int remaining = limit * 1024 * 1024;
                    try (InputStream stream = getContentResolver().openInputStream(input);
                         FileOutputStream out = new FileOutputStream(incoming)) {
                        if (stream == null) throw new IOException("Cannot read document");
                        byte[] block = new byte[65536];
                        int n;
                        while ((n = stream.read(block)) != -1) {
                            if (n > remaining) throw new IOException("File exceeds " + limit + " MiB");
                            out.write(block, 0, n);
                            remaining -= n;
                        }
                    }
                }
                boolean pack = "pack".equals(op);
                if (pack || "export".equals(op)) {
                    outgoing = new File(getFilesDir(), pack ? "outgoing.zip" : "outgoing.json");
                }
                String result = command(getFilesDir().getAbsolutePath(), input == null ? json : request.toString());
                if (result == null) throw new IOException("Editor unavailable");
                if (outgoing != null && !new JSONObject(result).has("error")) publish(outgoing, pack);
                reply(result);
            } catch (Exception e) {
                error("Could not complete action: " + e.getMessage());
            } finally {
                if (incoming != null) incoming.delete();
                if (outgoing != null) outgoing.delete();
            }
        });
    }

    private void publish(File file, boolean pack) throws IOException {
        ContentValues meta = new ContentValues();
        meta.put(MediaStore.MediaColumns.DISPLAY_NAME, "PhiStudio-" + System.currentTimeMillis() + (pack ? ".zip" : ".rpe.json"));
        meta.put(MediaStore.MediaColumns.MIME_TYPE, pack ? "application/zip" : "application/json");
        meta.put(MediaStore.MediaColumns.IS_PENDING, 1);
        ContentResolver resolver = getContentResolver();
        Uri uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, meta);
        if (uri == null) throw new IOException("Downloads unavailable");
        boolean published = false;
        try {
            try (InputStream in = new FileInputStream(file); OutputStream out = resolver.openOutputStream(uri)) {
                if (out == null) throw new IOException("Cannot write to Downloads");
                byte[] block = new byte[16384];
                int n;
                while ((n = in.read(block)) != -1) out.write(block,0,n);
            }
            meta.clear();
            meta.put(MediaStore.MediaColumns.IS_PENDING, 0);
            if (resolver.update(uri,meta,null,null) != 1) throw new IOException("Export failed");
            published = true;
        } finally {
            if (!published) resolver.delete(uri,null,null);
        }
    }

    public void setFullScreen(boolean enabled) {
        runOnUiThread(() -> getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION |
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY));
    }

    private void tick() {
        if (!resumed) return;
        int ms = clock();
        String report = media();
        if (report != null) script("window.mediaReady?.(" + JSONObject.quote(report) + ")");
        if (lastTime != ms) {
            script("window.clockTick?.(" + ms + ")");
            lastTime = ms;
        }
        timer.postDelayed(this::tick, 33);
    }
    @Override public void onSurfaceTextureAvailable(SurfaceTexture texture, int w, int h) {
        target = new Surface(texture);
        QuadNative.surfaceOnSurfaceCreated(target);
        QuadNative.surfaceOnSurfaceChanged(target, w, h);
    }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture texture, int w, int h) {
        QuadNative.surfaceOnSurfaceChanged(target, w, h);
    }
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture texture) {
        QuadNative.surfaceOnSurfaceDestroyed(target);
        target.release();
        target = null;
        return true;
    }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture texture) {}
    @Override public void onBackPressed() { script("window.back?.()"); }
    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        QuadNative.activityOnResume();
        tick();
    }
    @Override protected void onPause() {
        resumed = false;
        timer.removeCallbacksAndMessages(null);
        int ms = clock();
        transport(Math.max(ms,0), false, 1f);
        suspend();
        script("window.suspendPlayback?.()");
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        QuadNative.activityOnPause();
        super.onPause();
    }
    @Override protected void onDestroy() {
        if (web != null) {
            web.removeJavascriptInterface("Phi");
            root.removeView(web);
            web.destroy();
            web = null;
        }
        QuadNative.activityOnDestroy();
        QuadNative.releaseContext();
        super.onDestroy();
    }
}
