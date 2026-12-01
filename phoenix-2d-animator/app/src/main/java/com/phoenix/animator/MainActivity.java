package com.phoenix.animator;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.webkit.*;
import android.widget.Toast;
import java.io.*;

public class MainActivity extends Activity {
    private static final String HOME = "https://appassets.androidplatform.net/assets/index.html";
    private static final int PICK = 101, SAVE = 102;
    private WebView web;
    private ValueCallback<Uri[]> picker;
    private File pending;
    private final ExportBridge exporter = new ExportBridge();

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        setContentView(web);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(true);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        web.addJavascriptInterface(exporter, "PhoenixAndroid");
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return !HOME.equals(r.getUrl().toString());
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                if (HOME.equals(r.getUrl().toString())) {
                    try { return new WebResourceResponse("text/html", "UTF-8", getAssets().open("index.html")); }
                    catch (IOException ex) { return null; }
                }
                return null;
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> cb, FileChooserParams params) {
                if (picker != null) picker.onReceiveValue(null);
                picker = cb;
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                try { startActivityForResult(i, PICK); }
                catch (Exception ex) { picker.onReceiveValue(null); picker=null; toast("File picker unavailable"); }
                return true;
            }
        });
        web.loadUrl(HOME);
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
            if(result != RESULT_OK || data==null || data.getData()==null) { file.delete(); toast("Save cancelled"); return; }
            final Uri uri=data.getData();
            new Thread(() -> {
                try(InputStream in=new FileInputStream(file); OutputStream out=getContentResolver().openOutputStream(uri,"w")) {
                    if(out==null)throw new IOException("Unable to open destination");
                    byte[] buf=new byte[65536]; int n;
                    while((n=in.read(buf))!=-1)out.write(buf,0,n);
                    toast("Export saved");
                } catch(Exception ex){toast("Save failed: "+ex.getMessage());}
                finally{file.delete();}
            }).start();
        }
    }
    public class ExportBridge {
        private File temp;
        private OutputStream stream;
        private String filename,mime;
        private long written;
        @JavascriptInterface public synchronized void begin(String name,String type) throws IOException {
            if(pending!=null || stream!=null)throw new IOException("Another export is pending");
            filename=name.replaceAll("[^a-zA-Z0-9._-]","_");
            mime="image/png".equals(type)?"image/png":"application/zip";
            temp=File.createTempFile("phoenix-", ".export", getCacheDir());
            stream=new BufferedOutputStream(new FileOutputStream(temp)); written=0;
        }
        @JavascriptInterface public synchronized void append(String data) throws IOException {
            if(stream==null)throw new IOException("No export open");
            byte[] bytes=Base64.decode(data,Base64.DEFAULT);
            written+=bytes.length;
            if(written>512L*1024*1024)throw new IOException("Export exceeds 512 MB");
            stream.write(bytes);
        }
        @JavascriptInterface public synchronized void finish() throws IOException {
            if(stream==null)throw new IOException("No export open");
            stream.close(); stream=null; pending=temp; temp=null;
            final String name=filename,type=mime;
            runOnUiThread(() -> {
                Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType(type); i.putExtra(Intent.EXTRA_TITLE,name);
                try{ startActivityForResult(i,SAVE); }
                catch(Exception ex){ synchronized(this){if(pending!=null)pending.delete();pending=null;} toast("Save dialog unavailable"); }
            });
        }
        @JavascriptInterface public synchronized void abort() {
            try{if(stream!=null)stream.close();}catch(IOException ignored){}
            stream=null;
            if(temp!=null)temp.delete(); temp=null;
        }
    }
}
