package com.phoenix.studio;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.webkit.*;
import android.widget.Toast;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.view.View;
import java.io.*;

public class MainActivity extends Activity {
    private static final String HOME = "https://appassets.androidplatform.net/assets/index.html";
    private static final int PICK = 101, SAVE = 102;
    private WebView web;
    private ImageView startupArtwork;
    private FrameLayout root;
    private ValueCallback<Uri[]> picker;
    private File pending;
    private final ExportBridge exporter = new ExportBridge();
    private final ChunkDisk chunkDisk = new ChunkDisk();

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        root = new FrameLayout(this);
        root.setBackgroundColor(Color.rgb(11, 9, 25));
        web.setBackgroundColor(Color.rgb(11, 9, 25));
        web.setOnLongClickListener(v -> { WebView.HitTestResult hit = web.getHitTestResult(); return hit == null || hit.getType() != WebView.HitTestResult.EDIT_TEXT_TYPE; });
        root.addView(web, new FrameLayout.LayoutParams(-1, -1));
        try (InputStream in = getAssets().open("branding/splash.jpg")) {
            startupArtwork = new ImageView(this);
            startupArtwork.setScaleType(ImageView.ScaleType.FIT_CENTER);
            startupArtwork.setBackgroundColor(Color.rgb(11, 9, 25));
            startupArtwork.setImageBitmap(BitmapFactory.decodeStream(in));
            root.addView(startupArtwork, new FrameLayout.LayoutParams(-1, -1));
            root.postDelayed(this::dismissStartupArtwork, 6000);
        } catch (IOException ignored) {}
        setContentView(root);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setJavaScriptCanOpenWindowsAutomatically(false);
        s.setAllowContentAccess(true);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        chunkDisk.init();
        web.addJavascriptInterface(chunkDisk, "PhoenixChunkDisk");
        web.addJavascriptInterface(exporter, "PhoenixAndroid");
        web.addJavascriptInterface(new RecoveryBridge(), "PhoenixRecovery");
        web.setWebViewClient(new WebViewClient() {
            @Override public void onPageFinished(WebView v, String url) {
                if (HOME.equals(url)) v.postVisualStateCallback(1L, new WebView.VisualStateCallback() {
                    @Override public void onComplete(long requestId) { dismissStartupArtwork(); }
                });
            }
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return !HOME.equals(r.getUrl().toString());
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                Uri uri=r.getUrl();
                String scheme=uri.getScheme(), path=uri.getPath();
                if ("https".equals(scheme) && "appassets.androidplatform.net".equals(uri.getHost())
                    && path!=null && path.startsWith("/assets/") && !path.contains("..")) {
                    String asset=path.substring("/assets/".length());
                    if (!asset.equals("index.html") && !asset.equals("engine.js") && !asset.equals("reconstruction.js") && !asset.equals("studio.js") && !asset.equals("clicker-core.js") && !asset.equals("clicker-ui.js") && !asset.equals("storage.js") && !asset.equals("arena.js") && !asset.equals("arena-gear.webp") && !asset.equals("branding/splash.jpg") && !asset.startsWith("vendor/"))
                        return blocked();
                    String mime=asset.endsWith(".js")||asset.endsWith(".mjs")?"application/javascript":
                        asset.endsWith(".wasm")?"application/wasm":
                        asset.endsWith(".json")?"application/json":
                        asset.endsWith(".webp")?"image/webp":asset.endsWith(".jpg")?"image/jpeg":
                        asset.endsWith(".html")?"text/html":"application/octet-stream";
                    try { return new WebResourceResponse(mime,mime.startsWith("text/")||mime.equals("application/javascript")||mime.equals("application/json")?"UTF-8":null,getAssets().open(asset)); }
                    catch (IOException ex) { return blocked(); }
                }
                if ("data".equals(scheme)||"blob".equals(scheme)||"content".equals(scheme)) return null;
                return blocked();
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> cb, FileChooserParams params) {
                if (picker != null) picker.onReceiveValue(null);
                picker = cb;
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                String[] types=params.getAcceptTypes();
                boolean imageOnly=types!=null && types.length==1 && "image/*".equals(types[0]);
                i.setType(imageOnly?"image/*":"*/*");
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, !imageOnly && params.getMode()==WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE);
                try { startActivityForResult(i, PICK); }
                catch (Exception ex) { picker.onReceiveValue(null); picker=null; toast("Не удалось открыть выбор файла"); }
                return true;
            }
        });
        web.loadUrl(HOME);
    }
    private void dismissStartupArtwork() {
        if (startupArtwork != null) {
            root.removeView(startupArtwork);
            startupArtwork.setImageDrawable(null);
            startupArtwork = null;
        }
    }
    private WebResourceResponse blocked() {
        return new WebResourceResponse("text/plain","UTF-8",403,"Forbidden",
                java.util.Collections.emptyMap(),new ByteArrayInputStream(new byte[0]));
    }
    private void toast(String s) { runOnUiThread(() -> Toast.makeText(this,s,Toast.LENGTH_LONG).show()); }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request,result,data);
        if (request == PICK && picker != null) {
            Uri[] uris = null;
            if (result == RESULT_OK && data != null) {
                if(data.getClipData()!=null) {
                    uris = new Uri[data.getClipData().getItemCount()];
                    for(int n=0;n<uris.length;n++) uris[n]=data.getClipData().getItemAt(n).getUri();
                } else if(data.getData()!=null) uris=new Uri[]{data.getData()};
            }
            picker.onReceiveValue(uris); picker=null;
        }
        if (request == SAVE) {
            final File file;
            synchronized(exporter) { file=pending; pending=null; }
            if(file==null)return;
            if(result != RESULT_OK || data==null || data.getData()==null) { file.delete(); toast("Сохранение отменено"); return; }
            final Uri uri=data.getData();
            new Thread(() -> {
                try(InputStream in=new FileInputStream(file); OutputStream out=getContentResolver().openOutputStream(uri,"w")) {
                    if(out==null)throw new IOException("Не удалось открыть место сохранения");
                    byte[] buf=new byte[65536]; int n;
                    while((n=in.read(buf))!=-1)out.write(buf,0,n);
                    toast("Экспорт сохранён");
                } catch(Exception ex){toast("Ошибка сохранения: "+ex.getMessage());}
                finally{file.delete();}
            }).start();
        }
    }
    public class RecoveryBridge {
        @JavascriptInterface public void open(){runOnUiThread(()->startActivity(new Intent(MainActivity.this,RecoveryActivity.class)));}
    }
    public class ChunkDisk {
        private File dir;
        private long bytes;
        private final long LIMIT = 256L * 1024 * 1024;
        synchronized void init() {
            File parent = new File(getFilesDir(), "chunk-scratch");
            if (!parent.exists()) parent.mkdirs();
            // Scratch files are not the durable project; remove abandoned sessions.
            File[] old = parent.listFiles();
            if (old != null) for (File f : old) {
                File[] children = f.listFiles();
                if (children != null) for (File child : children) child.delete();
                f.delete();
            }
            dir = new File(parent, java.util.UUID.randomUUID().toString());
            if (!dir.mkdirs()) dir = null;
            bytes = 0;
        }
        private File file(String key) throws IOException {
            if (dir == null || key == null || !key.matches("layer_[0-9]+_(terrain|objects|collision|heightmap|blend)_[0-9]+_[0-9]+"))
                throw new IOException("Invalid page key");
            return new File(dir, key + ".json");
        }
        @JavascriptInterface public synchronized boolean put(String key, String data) {
            File tmp = null;
            try {
                File dst = file(key);
                byte[] raw = data.getBytes(java.nio.charset.StandardCharsets.UTF_8);
                long before = dst.length();
                if (raw.length > 8 * 1024 * 1024 || bytes - before + raw.length > LIMIT) return false;
                tmp = File.createTempFile("page-", ".tmp", dir);
                try (FileOutputStream out = new FileOutputStream(tmp)) { out.write(raw); }
                // Same directory rename replaces the prior page atomically on Android/Linux.
                if (!tmp.renameTo(dst)) return false;
                bytes += raw.length - before;
                return true;
            } catch (Exception ex) { return false; }
            finally { if (tmp != null && tmp.exists()) tmp.delete(); }
        }
        @JavascriptInterface public synchronized String get(String key) {
            try {
                File f = file(key);
                if (!f.isFile() || f.length() > 8 * 1024 * 1024) return null;
                try (InputStream in = new FileInputStream(f); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
                    byte[] buf = new byte[65536]; int n;
                    while ((n = in.read(buf)) != -1) out.write(buf, 0, n);
                    return out.toString("UTF-8");
                }
            } catch (Exception ex) { return null; }
        }
        @JavascriptInterface public synchronized void remove(String key) {
            try { File f = file(key); long n = f.length(); if (f.delete()) bytes -= n; } catch (Exception ignored) {}
        }
    }

    public class ExportBridge {
        private File temp;
        private OutputStream stream;
        private String filename,mime;
        private long written;
        @JavascriptInterface public synchronized void begin(String name,String type) throws IOException {
            if(pending!=null || stream!=null)throw new IOException("Другой экспорт ещё не завершён");
            filename=name.replaceAll("[^a-zA-Z0-9._-]","_");
            mime="image/png".equals(type)?"image/png":"application/zip";
            temp=File.createTempFile("phoenix-", ".export", getCacheDir());
            stream=new BufferedOutputStream(new FileOutputStream(temp)); written=0;
        }
        @JavascriptInterface public synchronized void append(String data) throws IOException {
            if(stream==null)throw new IOException("Нет открытого экспорта");
            byte[] bytes=Base64.decode(data,Base64.DEFAULT);
            written+=bytes.length;
            if(written>512L*1024*1024)throw new IOException("Экспорт превышает 512 МБ");
            stream.write(bytes);
        }
        @JavascriptInterface public synchronized void finish() throws IOException {
            if(stream==null)throw new IOException("Нет открытого экспорта");
            stream.close(); stream=null; pending=temp; temp=null;
            final String name=filename,type=mime;
            runOnUiThread(() -> {
                Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType(type); i.putExtra(Intent.EXTRA_TITLE,name);
                try{ startActivityForResult(i,SAVE); }
                catch(Exception ex){ synchronized(this){if(pending!=null)pending.delete();pending=null;} toast("Не удалось открыть сохранение"); }
            });
        }
        @JavascriptInterface public synchronized void abort() {
            try{if(stream!=null)stream.close();}catch(IOException ignored){}
            stream=null;
            if(temp!=null)temp.delete(); temp=null;
        }
    }
}
