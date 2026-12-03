package game.oe.studio;

import android.app.NativeActivity;
import android.content.Intent;
import android.content.ClipData;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.widget.Toast;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;

/** Only a document-picker bridge; engine/UI remain native Rust. */
public final class StudioActivity extends NativeActivity {
    private static final int PICK = 4810, MAX_FILES = 64, MAX_FILE = 4 * 1024 * 1024;
    private static final long MAX_BATCH = 64L * 1024 * 1024;
    private final AtomicBoolean busy = new AtomicBoolean(false);

    public void pickAssets() {
        runOnUiThread(() -> {
            if (!busy.compareAndSet(false, true)) return;
            File ready = new File(new File(getFilesDir(), "imports"), "ready-batch");
            if (ready.exists()) {
                busy.set(false);
                return;
            }
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            try { startActivityForResult(intent, PICK); }
            catch (RuntimeException e) {
                busy.set(false);
                Toast.makeText(this, "Document picker unavailable / Выбор файлов недоступен", Toast.LENGTH_LONG).show();
            }
        });
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK) return;
        if (result != RESULT_OK || data == null) { busy.set(false); return; }
        ArrayList<Uri> uris = new ArrayList<>();
        ClipData clips = data.getClipData();
        int selected = clips != null ? clips.getItemCount() : (data.getData() != null ? 1 : 0);
        if (clips != null) {
            for (int i = 0; i < Math.min(selected, MAX_FILES); i++) {
                Uri uri = clips.getItemAt(i).getUri();
                if (uri != null) uris.add(uri);
            }
        } else if (data.getData() != null) uris.add(data.getData());
        new Thread(() -> stage(uris, selected), "oe-document-copy").start();
    }

    private String displayName(Uri uri, int index) {
        String name = "asset-" + index;
        try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && !c.isNull(0)) name = c.getString(0);
        } catch (RuntimeException ignored) {}
        // Never use provider-controlled names as directory paths.
        name = name.replaceAll("[^\\p{L}\\p{N}._ -]", "_");
        if (name.length() > 100) name = name.substring(0, 100);
        return String.format(java.util.Locale.ROOT, "%03d-%s", index, name);
    }

    private void stage(ArrayList<Uri> uris, int selected) {
        File root = new File(getFilesDir(), "imports");
        File tmp = new File(root, "staging-" + UUID.randomUUID());
        File ready = new File(root, "ready-batch");
        int copied = 0;
        long total = 0;
        StringBuilder errors = new StringBuilder();
        try {
            if (!tmp.mkdirs() || ready.exists()) throw new IOException("Queue unavailable");
            byte[] buffer = new byte[32 * 1024];
            for (int i = 0; i < uris.size(); i++) {
                Uri uri = uris.get(i);
                String name = displayName(uri, i + 1);
                File out = new File(tmp, name);
                long count = 0;
                try {
                    if (!"content".equals(uri.getScheme())) throw new IOException("Unsupported URI");
                    try (InputStream in = getContentResolver().openInputStream(uri);
                         FileOutputStream file = new FileOutputStream(out)) {
                        if (in == null) throw new IOException("Cannot open");
                        int n;
                        while ((n = in.read(buffer)) != -1) {
                            if (n == 0) throw new IOException("Provider returned no data");
                            count += n;
                            if (count > MAX_FILE || total + count > MAX_BATCH) throw new IOException("Size limit");
                            file.write(buffer, 0, n);
                        }
                    }
                    total += count; copied++;
                } catch (IOException | RuntimeException e) {
                    out.delete();
                    if (errors.length() < 3000) errors.append(name).append(": copy failed / ошибка копирования\n");
                }
            }
            String report = "Selected / Выбрано: " + selected + ", queued / в очереди: " + copied
                + ", skipped / пропущено: " + (selected - copied) + "\n" + errors;
            try (FileOutputStream f = new FileOutputStream(new File(tmp, "report.txt"))) {
                f.write(report.getBytes(StandardCharsets.UTF_8));
            }
            if (!tmp.renameTo(ready)) throw new IOException("Cannot publish queue");
        } catch (IOException | RuntimeException e) {
            File[] files = tmp.listFiles();
            if (files != null) for (File f : files) f.delete();
            tmp.delete();
            runOnUiThread(() -> Toast.makeText(this, "Import staging failed / Ошибка подготовки импорта", Toast.LENGTH_LONG).show());
        } finally { busy.set(false); }
    }
}
