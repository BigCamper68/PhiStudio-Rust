package com.phistudio.webprobe;

import android.app.Activity;
import android.content.*;
import android.graphics.Color;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import org.json.*;
import quad_native.QuadNative;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

public final class Benchmark extends Activity implements SurfaceHolder.Callback {
    static { System.loadLibrary("web_preview_android"); }
    private static native int nativeStat(int command);
    private static native void nativeTransport(int ms, boolean playing);
    private static final String[] MODES = {
        "Native", "Canvas 30 Hz", "Interpolated 30 Hz", "Interpolated 10 Hz"
    };
    private final Handler timer = new Handler(Looper.getMainLooper());
    private final JSONArray runs = new JSONArray();
    private final JSONObject report = new JSONObject();
    private FrameLayout root;
    private SurfaceView surface;
    private TextView status;
    private WebView web;
    private PowerManager power;
    private int mode = -1, thermal;
    private double refresh;
    private boolean interactive, resumed, playing;
    private long started, deadline;
    private boolean done;
    private String panel;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        power = getSystemService(PowerManager.class);
        root = new FrameLayout(this);
        surface = new SurfaceView(this);
        surface.getHolder().addCallback(this);
        root.addView(surface, -1, -1);
        status = new TextView(this);
        status.setTextColor(Color.WHITE);
        status.setTextSize(15);
        status.setBackgroundColor(0xe6141b2a);
        status.setPadding(24, 10, 24, 10);
        status.setText("Preparing native Preview…");
        root.addView(status, new FrameLayout.LayoutParams(-2,-2,Gravity.TOP|Gravity.CENTER_HORIZONTAL));
        QuadNative.initializeContext(this);
        QuadNative.activityOnCreate(this);
        setContentView(root);
        setFullScreen(true);
        deadline = SystemClock.uptimeMillis() + 30000;
        timer.postDelayed(this::prepare, 500);
    }

    public void setFullScreen(boolean enabled) {
        runOnUiThread(() -> getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION |
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY));
    }

    private void prepare() {
        int clock = nativeStat(-1);
        if (clock == -1 && SystemClock.uptimeMillis() < deadline) {
            timer.postDelayed(this::prepare, 250);
            return;
        }
        if (clock < 0) { fail("Preview could not start"); return; }
        try (InputStream input = getAssets().open("panel.html");
             BufferedReader reader = new BufferedReader(new InputStreamReader(input, StandardCharsets.UTF_8))) {
            StringBuilder html = new StringBuilder();
            String line;
            while ((line = reader.readLine()) != null) html.append(line).append('\n');
            panel = html.toString();
            report.put("version", 2).put("notes", nativeStat(-5)).put("lines", 4).put("model", Build.MODEL).put("android", Build.VERSION.RELEASE)
                .put("width", surface.getWidth()).put("height", surface.getHeight())
                .put("target", "1280x720").put("runs", runs);
            nextMode();
        } catch (Exception e) { fail(e.toString()); }
    }

    private void nextMode() {
        if (++mode == MODES.length) { save(); return; }
        status.setText((mode+1) + "/4   " + MODES[mode] + "   ·   Warmup");
        if (mode == 0) { warmup(); return; }
        if (web == null) {
            web = new WebView(this);
            web.setBackgroundColor(Color.TRANSPARENT);
            web.addJavascriptInterface(new Controls(), "Probe");
            web.getSettings().setJavaScriptEnabled(true);
            web.getSettings().setBlockNetworkLoads(true);
            web.getSettings().setAllowFileAccess(false);
            web.getSettings().setAllowContentAccess(false);
            root.addView(web, 1, new FrameLayout.LayoutParams(-1,-1));
            try {
                report.put("webview", WebView.getCurrentWebViewPackage().versionName);
            } catch (Exception e) { fail(e.toString()); return; }
            web.setWebViewClient(new WebViewClient() {
                @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                    return true;
                }
                @Override public void onPageFinished(WebView view, String url) {
                    if (done || mode != 1) return;
                    int length = nativeStat(-5);
                    if (length != 2400) { fail("Unexpected chart"); return; }
                    JSONArray notes = new JSONArray();
                    for (int i = 0; i < length; i++) notes.put(nativeStat(30000 + i));
                    view.evaluateJavascript("setup(" + notes + ")", result -> {
                        if (done) return;
                        if (!Integer.toString(length).equals(result)) { fail("Web panel did not load"); return; }
                        timer.removeCallbacksAndMessages(null);
                        warmup();
                    });
                }
            });
            timer.postDelayed(() -> fail("WebView timeout"), 20000);
            web.loadDataWithBaseURL(null, panel, "text/html", "UTF-8", null);
        } else warmup();
    }

    private final class Controls {
        @JavascriptInterface public void transport(int ms, boolean play) {
            runOnUiThread(() -> {
                if (!interactive || !resumed || ms < 0 || ms >= 60000) return;
                nativeTransport(ms, play);
                playing = play;
                timer.removeCallbacksAndMessages(null);
                if (play) timer.postDelayed(Benchmark.this::tick, 70);
            });
        }
    }

    private void tick() {
        if (done && !(interactive && resumed && playing)) return;
        int ms = nativeStat(-1);
        if (ms < 0) { fail("Preview stopped"); return; }
        web.evaluateJavascript("tick(" + ms + ")", null);
        timer.postDelayed(this::tick, mode == 3 ? 100 : 33);
    }

    private void warmup() {
        if (web != null) {
            web.evaluateJavascript("configure(" + mode + ")", null);
            tick();
        }
        timer.postDelayed(this::begin, 5000);
    }

    private void begin() {
        if (done) return;
        thermal = power.getCurrentThermalStatus();
        refresh = surface.getDisplay().getRefreshRate();
        nativeStat(-2);
        started = SystemClock.uptimeMillis();
        if (web != null) web.evaluateJavascript("begin()", null);
        countdown();
    }

    private void countdown() {
        long left = 60000 - (SystemClock.uptimeMillis() - started);
        if (left > 0) {
            status.setText((mode+1) + "/4   " + MODES[mode] + "   ·   " + ((left+999)/1000) + " s");
            timer.postDelayed(this::countdown, Math.min(1000, left));
            return;
        }
        int frames = nativeStat(-3);
        timer.removeCallbacksAndMessages(null);
        long duration = SystemClock.uptimeMillis() - started;
        if (frames < 1 || frames >= 30000) { fail("Invalid native frame count"); return; }
        if (web == null) record(frames, duration, "{}");
        else {
            timer.postDelayed(() -> fail("WebView metrics timeout"), 5000);
            web.evaluateJavascript("finish()", result -> record(frames, duration, result));
        }
    }

    private void record(int frames, long duration, String metrics) {
        if (done) return;
        try {
            timer.removeCallbacksAndMessages(null);
            JSONObject webStats = new JSONObject(metrics);
            int updates = webStats.optInt("updates");
            if (mode > 0 && (updates == 0 || webStats.optInt("draws") == 0)) {
                throw new IOException("No WebView updates");
            }
            int[] us = new int[frames];
            int slow = 0, overBudget = 0, longFrames = 0;
            double budget = 1_000_000.0 / refresh;
            for (int i = 0; i < frames; i++) {
                int value = nativeStat(i);
                if (value < 0) throw new IOException("Missing sample");
                us[i] = value;
                if (value > 16667) slow++;
                if (value > budget) overBudget++;
                if (value > 1.5 * budget) longFrames++;
            }
            Arrays.sort(us);
            int n = us.length;
            runs.put(new JSONObject().put("mode", MODES[mode]).put("duration_ms",duration)
                .put("frames",n).put("fps",n * 1000.0 / duration)
                .put("p50_ms",us[(n-1)/2]/1000.0).put("p95_ms",us[(95*n-1)/100]/1000.0)
                .put("p99_ms",us[(99*n-1)/100]/1000.0).put("max_ms",us[n-1]/1000.0)
                .put("display_hz_start", refresh).put("over_refresh_period", overBudget)
                .put("over_1_5_periods", longFrames).put("web", webStats)
                .put("over_16_67_ms",slow).put("web_updates",updates)
                .put("app_pss_kib",Debug.getPss()).put("thermal_start",thermal)
                .put("thermal_end",power.getCurrentThermalStatus())
                .put("display_hz_end",surface.getDisplay().getRefreshRate()));
            nextMode();
        } catch (Exception e) { fail(e.toString()); }
    }

    private void save() {
        done = true;
        nativeStat(-4);
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        interactive = true;
        web.evaluateJavascript("configure(4)", null);
        String name = "PhiStudio-Probe-v2-" + System.currentTimeMillis() + ".json";
        ContentValues meta = new ContentValues();
        meta.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        meta.put(MediaStore.MediaColumns.MIME_TYPE, "application/json");
        meta.put(MediaStore.MediaColumns.IS_PENDING, 1);
        ContentResolver resolver = getContentResolver();
        Uri file = null;
        try {
            file = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, meta);
            if (file == null) throw new IOException("Downloads unavailable");
            try (OutputStream out = resolver.openOutputStream(file)) {
                out.write(report.toString(2).getBytes(StandardCharsets.UTF_8));
            }
            meta.clear();
            meta.put(MediaStore.MediaColumns.IS_PENDING, 0);
            if (resolver.update(file,meta,null,null) != 1) throw new IOException("Publish failed");
            status.setText("Saved in Downloads • " + name + "\nTap here to share JSON");
            Uri saved = file;
            status.setOnClickListener(v -> startActivity(Intent.createChooser(
                new Intent(Intent.ACTION_SEND).setType("application/json")
                    .putExtra(Intent.EXTRA_STREAM,saved).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
                "Share benchmark")));
        } catch (Exception e) {
            if (file != null) resolver.delete(file,null,null);
            status.setText("Could not save. Tap here to copy JSON");
            status.setOnClickListener(v -> getSystemService(ClipboardManager.class)
                .setPrimaryClip(ClipData.newPlainText("PhiStudio", report.toString())));
        }
    }

    private void fail(String message) {
        if (done) return;
        done = true;
        nativeStat(-4);
        timer.removeCallbacksAndMessages(null);
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        status.setText(message + "\nClose the app and reopen to restart.");
    }

    @Override public void surfaceCreated(SurfaceHolder h) { QuadNative.surfaceOnSurfaceCreated(h.getSurface()); }
    @Override public void surfaceChanged(SurfaceHolder h,int format,int w,int height) {
        QuadNative.surfaceOnSurfaceChanged(h.getSurface(), w, height);
    }
    @Override public void surfaceDestroyed(SurfaceHolder h) { QuadNative.surfaceOnSurfaceDestroyed(h.getSurface()); }
    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        QuadNative.activityOnResume();
        if (interactive && playing) timer.postDelayed(this::tick, 100);
    }
    @Override protected void onPause() {
        resumed = false;
        timer.removeCallbacksAndMessages(null);
        fail("Benchmark interrupted");
        QuadNative.activityOnPause();
        super.onPause();
    }
    @Override protected void onDestroy() {
        timer.removeCallbacksAndMessages(null);
        interactive = false;
        if (web != null) {
            web.removeJavascriptInterface("Probe");
            root.removeView(web);
            web.destroy();
        }
        QuadNative.activityOnDestroy();
        QuadNative.releaseContext();
        super.onDestroy();
    }
}
