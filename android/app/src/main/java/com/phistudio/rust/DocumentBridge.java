package com.phistudio.rust;

import android.app.Activity;
import android.content.Intent;
import android.content.ClipData;
import org.json.JSONArray;
import java.util.ArrayList;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;

/** Android URI access only. Rust owns chart parsing and project workspaces. */
final class DocumentBridge {
    private static final int REQUEST = 4101;
    private static final AtomicBoolean CLEANED_CACHE = new AtomicBoolean();
    private final Activity activity;
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private long token;
    private boolean pending;
    private String exportPath;
    private String mediaKind;
    private long snapshotLimit = 256L*1024*1024;
    DocumentBridge(Activity activity, Bundle state) {
        this.activity = activity;
        if (CLEANED_CACHE.compareAndSet(false, true)) io.execute(this::cleanSnapshots);
        if (state != null) {
            token = state.getLong("document.token");
            pending = state.getBoolean("document.pending", false);
            exportPath = state.getString("document.exportPath");
            mediaKind = state.getString("document.mediaKind");
            snapshotLimit = state.getLong("document.limit", 256L*1024*1024);
        }
    }
    private void cleanSnapshots() {
        File[] snapshots = activity.getCacheDir().listFiles((directory, name) ->
            (name.startsWith("phistudio-import-") && name.endsWith(".package"))
            || (name.startsWith("phistudio-media-") && name.endsWith(".media")));
        if (snapshots == null) return;
        for (File snapshot : snapshots) {
            if (!snapshot.delete() && snapshot.exists()) {
                android.util.Log.w("PhiStudio", "Could not remove a temporary document snapshot");
            }
        }
    }
    void saveState(Bundle state) {
        state.putLong("document.token", token);
        state.putBoolean("document.pending", pending);
        state.putString("document.exportPath", exportPath);
        state.putString("document.mediaKind", mediaKind);
        state.putLong("document.limit", snapshotLimit);
    }
    void request(long requestedToken) {
        if (pending) {
            MainActivity.documentResult(requestedToken,-1,"","","Another file picker is still open");
            return;
        }
        token = requestedToken; pending = true; exportPath = null; mediaKind = null; snapshotLimit = 256L*1024*1024;
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        intent.putExtra(Intent.EXTRA_MIME_TYPES,
            new String[]{"application/zip","application/x-zip-compressed","application/octet-stream"});
        try { activity.startActivityForResult(intent,REQUEST); }
        catch (RuntimeException error) { pending=false; MainActivity.documentResult(requestedToken,-1,"","",describe(error)); }
    }
    void requestMedia(String kind, long requestedToken) {
        if (pending) { MainActivity.documentResult(requestedToken,-1,"","","Another file picker is still open"); return; }
        boolean shader = "shader".equals(kind);
        boolean multiple = "resources".equals(kind);
        boolean resource = multiple || "resource".equals(kind);
        boolean plugin = "plugin".equals(kind);
        boolean skin = "skin".equals(kind);
        boolean hitsound = "hitsound".equals(kind);
        boolean audio = "audio".equals(kind) || hitsound;
        if (!shader && !resource && !plugin && !audio && !skin && !"illustration".equals(kind) && !"line-texture".equals(kind)) { MainActivity.documentResult(requestedToken,-1,"","","Unknown media type"); return; }
        token = requestedToken; pending = true; exportPath = null; mediaKind = kind;
        snapshotLimit = (shader ? 1L : skin || plugin ? 256L : hitsound ? 8L : audio || resource ? 128L : 32L)*1024*1024;
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType(shader || audio || skin || resource || plugin ? "*/*" : "image/*");
        if (multiple) intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        if (audio) intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"audio/*","application/ogg","video/mp4","application/octet-stream"});
        try { activity.startActivityForResult(intent, REQUEST); }
        catch (RuntimeException error) { pending=false; mediaKind=null; MainActivity.documentResult(requestedToken,-1,"","",describe(error)); }
    }
    void requestExportVideo(String path, String name, long requestedToken) {
        requestExport(path, name, requestedToken, "video/mp4");
    }
    void requestExport(String path, String name, long requestedToken) {
        requestExport(path, name, requestedToken, name.endsWith(".phisounds.json") ? "application/json" : "application/zip");
    }
    void requestExportFile(String path, String name, long requestedToken) {
        requestExport(path, name, requestedToken, "application/octet-stream");
    }
    private void requestExport(String path, String name, long requestedToken, String mime) {
        if (pending) { MainActivity.documentResult(requestedToken,-1,"","","Another file picker is still open"); return; }
        token = requestedToken; pending = true; exportPath = path; mediaKind = null;
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType(mime);
        intent.putExtra(Intent.EXTRA_TITLE, name);
        try { activity.startActivityForResult(intent, REQUEST); }
        catch (RuntimeException error) { pending=false; exportPath=null; MainActivity.documentResult(requestedToken,-1,"","",describe(error)); }
    }
    boolean accept(int request, int result, Intent data) {
        if (request != REQUEST) return false;
        if (!pending) return true;
        final long currentToken=token;
        pending=false;
        final String exporting = exportPath;
        final boolean readingMedia = mediaKind != null;
        final boolean multiple = "resources".equals(mediaKind);
        final long limit = snapshotLimit;
        mediaKind = null;
        exportPath = null;
        if (result == Activity.RESULT_OK && data != null && multiple) {
            ClipData clips = data.getClipData();
            Uri single = data.getData();
            io.execute(() -> copyResources(currentToken, clips, single, limit));
            return true;
        }
        if (result != Activity.RESULT_OK || data == null || data.getData() == null) {
            MainActivity.documentResult(currentToken,0,"","",""); return true;
        }
        final Uri uri=data.getData();
        io.execute(() -> {
            File copied = null;
            try {
                if (exporting != null) {
                    try (InputStream input = new FileInputStream(exporting);
                         OutputStream output = activity.getContentResolver().openOutputStream(uri, "wt")) {
                        if (output == null) throw new IOException("Could not write the project package");
                        copy(input, output, new File(exporting).length());
                    }
                    MainActivity.documentResult(currentToken,1,"","","");
                    return;
                }
                String name=displayName(uri);
                copied=File.createTempFile(readingMedia ? "phistudio-media-" : "phistudio-import-", readingMedia ? ".media" : ".package",activity.getCacheDir());
                try (InputStream input=activity.getContentResolver().openInputStream(uri);
                     FileOutputStream output=new FileOutputStream(copied)) {
                    if (input==null) throw new IOException("Could not read the file");
                    copy(input,output,limit);
                    output.getFD().sync();
                }
                MainActivity.documentResult(currentToken,1,copied.getAbsolutePath(),name,"");
                copied=null; // Ownership passes to the Rust importer.
            } catch (Exception error) {
                MainActivity.documentResult(currentToken,-1,"","",describe(error));
            } finally { if (copied!=null) copied.delete(); }
        });
        return true;
    }
    private void copyResources(long currentToken, ClipData clips, Uri single, long limit) {
        ArrayList<File> snapshots = new ArrayList<>();
        try {
            int count = clips != null ? clips.getItemCount() : (single == null ? 0 : 1);
            if (count < 1 || count > 2048) throw new IOException("Invalid resource selection");
            long remaining = 1024L * 1024 * 1024;
            JSONArray entries = new JSONArray();
            for (int i = 0; i < count; i++) {
                Uri uri = clips != null ? clips.getItemAt(i).getUri() : single;
                if (uri == null) throw new IOException("Could not read the file");
                File snapshot = File.createTempFile("phistudio-media-", ".media", activity.getCacheDir());
                snapshots.add(snapshot);
                try (InputStream input = activity.getContentResolver().openInputStream(uri);
                     FileOutputStream output = new FileOutputStream(snapshot)) {
                    if (input == null) throw new IOException("Could not read the file");
                    copy(input, output, Math.min(remaining, limit));
                    output.getFD().sync();
                }
                remaining -= snapshot.length();
                entries.put(new JSONArray().put(snapshot.getAbsolutePath()).put(displayName(uri)));
            }
            MainActivity.documentResult(currentToken, 1, "", entries.toString(), "");
            snapshots.clear(); // The Rust batch now owns the snapshots.
        } catch (Exception error) {
            MainActivity.documentResult(currentToken, -1, "", "", describe(error));
        } finally {
            for (File snapshot : snapshots) snapshot.delete();
        }
    }

    private String displayName(Uri uri) {
        try (Cursor cursor=activity.getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)) {
            if (cursor!=null && cursor.moveToFirst() && !cursor.isNull(0)) return cursor.getString(0);
        } catch (RuntimeException ignored) { }
        return "Imported package";
    }
    private static void copy(InputStream input, OutputStream output, long limit) throws IOException {
        byte[] buffer=new byte[64*1024]; long total=0; int count;
        while ((count=input.read(buffer))!=-1) {
            total+=count;
            if (total>limit) throw new IOException("File exceeds the size limit");
            output.write(buffer,0,count);
        }
        output.flush();
    }
    private static String describe(Exception error) {
        return error.getMessage()==null ? error.getClass().getSimpleName() : error.getMessage();
    }
    void close() { io.shutdown(); }
}
