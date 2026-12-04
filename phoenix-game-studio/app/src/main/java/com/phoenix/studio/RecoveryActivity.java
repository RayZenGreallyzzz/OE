package com.phoenix.studio;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.util.AtomicFile;
import android.util.SparseBooleanArray;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.regex.*;
import java.util.zip.*;
import okhttp3.*;
import org.json.*;

/** Native, explicit public-file recovery. Never executes remote code. */
public final class RecoveryActivity extends Activity {
    private static final long GIB=1024L*1024*1024,SCAN=8L*1024*1024,MAX_REPORT=32L*1024*1024;
    private static final int BUF=256*1024,SAVE_ZIP=701,IMPORT_FILE=702,IMPORT_TREE=703,EXPORT_ONE=704,MAX_FILES=10000;
    private static final AtomicBoolean ACTIVE=new AtomicBoolean();
    private final AtomicBoolean stop=new AtomicBoolean();
    private final Set<Call> calls=ConcurrentHashMap.newKeySet();
    private final ThreadLocal<Call> current=new ThreadLocal<>();
    private final Object reportLock=new Object();
    private final Set<String> checked=new LinkedHashSet<>();
    private int workers=2;
    private boolean busy=false,editableZip=false;
    private String exportOneId;
    private File root;
    private final LinkedHashMap<String,JSONObject> rows=new LinkedHashMap<>();
    private final List<String> shown=new ArrayList<>();
    private EditText project,url,budget,workerCount,search;private Spinner filter;private ListView list;private TextView status;
    private Button open,add,download,pause,zip,all,clear,sources;
    private long used,limit;
    private final OkHttpClient client=new OkHttpClient.Builder()
        .proxy(Proxy.NO_PROXY).cookieJar(CookieJar.NO_COOKIES)
        .followRedirects(false).followSslRedirects(false).retryOnConnectionFailure(false)
        .connectTimeout(20,TimeUnit.SECONDS).readTimeout(25,TimeUnit.SECONDS)
        .dns(host->{List<InetAddress> a=Arrays.asList(InetAddress.getAllByName(host));for(InetAddress ip:a)if(!RecoveryPolicy.publicIp(ip))throw new UnknownHostException("Непубличный адрес");return a;})
        .build();
    private int dp(int v){return Math.round(v*getResources().getDisplayMetrics().density);}
    private EditText edit(String hint,String text){EditText e=new EditText(this);e.setSingleLine(true);e.setHint(hint);e.setText(text);return e;}
    private Button button(String t,Runnable fn){Button b=new Button(this);b.setAllCaps(false);b.setText(t);b.setOnClickListener(v->fn.run());return b;}
    private void row(LinearLayout parent,View... views){LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.HORIZONTAL);for(View v:views)l.addView(v,new LinearLayout.LayoutParams(0,-2,1));parent.addView(l);}
    @Override public void onCreate(Bundle saved){
        super.onCreate(saved);
        LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);l.setPadding(dp(10),dp(8),dp(10),dp(8));
        TextView title=new TextView(this);title.setText("Phoenix Recovery 0.5 · восстановление");title.setTextSize(19);l.addView(title);
        project=edit("Имя проекта (латиница)",getPreferences(0).getString("project","game"));
        open=button("Открыть",this::openProject);row(l,project,open);
        url=edit("https://адрес-игры","");url.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_VARIATION_URI);l.addView(url);
        add=button("＋ URL",this::addUrl);
        budget=edit("Лимит ГиБ (0 = без лимита)","10");budget.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL);workerCount=edit("Потоки 1–8","2");workerCount.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);row(l,add,budget,workerCount);
        download=button("Скачать выбранные",this::confirmDownload);pause=button("Пауза",this::cancel);row(l,download,pause);
        all=button("Выбрать все",()->selectAll(true));clear=button("Снять выбор",()->selectAll(false));zip=button("ZIP",this::chooseZip);row(l,all,clear,zip);sources=button("Источники / извлечение",this::sourceMenu);l.addView(sources);
        status=new TextView(this);status.setText("Откройте проект, добавьте адрес своей игры.");status.setTextSize(14);l.addView(status);
        filter=new Spinner(this);filter.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,new String[]{"Все типы","Изображения","Код","Карты / JSON","Модели","Звук / видео","Прочее","Ошибки","Скачанные"}));search=edit("Поиск по URL","");row(l,filter,search);
        list=new ListView(this);list.setChoiceMode(ListView.CHOICE_MODE_MULTIPLE);l.addView(list,new LinearLayout.LayoutParams(-1,0,1));
        list.setOnItemClickListener((parent,v,pos,id)->{String u=shown.get(pos);if(list.isItemChecked(pos))checked.add(u);else checked.remove(u);});
        list.setOnItemLongClickListener((parent,v,pos,id)->{if(!busy)preview(shown.get(pos));return true;});
        filter.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){public void onItemSelected(AdapterView<?> p,View v,int i,long id){if(!busy)refresh();}public void onNothingSelected(AdapterView<?> p){}});
        search.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence s,int a,int c,int f){}public void onTextChanged(CharSequence s,int a,int before,int count){if(!busy)refresh();}public void afterTextChanged(android.text.Editable e){}});
        TextView note=new TextView(this);note.setText("HTTPS · долгий тап по скачанному файлу — предпросмотр. Выбор сохраняется при фильтрации. Загружаем только разрешённые публичные ресурсы; серверный код не восстанавливается.");note.setTextSize(12);l.addView(note);
        setContentView(l);openProject();
    }
    private void message(String s){if(!isDestroyed())status.setText(s);}
    private void post(String s){runOnUiThread(()->message(s));}
    private void setBusy(boolean value){busy=value;for(View v:new View[]{project,open,url,add,budget,workerCount,download,zip,all,clear,list,filter,search,sources})v.setEnabled(!value);pause.setEnabled(value);}
    private void selectAll(boolean yes){for(int i=0;i<shown.size();i++){list.setItemChecked(i,yes);if(yes)checked.add(shown.get(i));else checked.remove(shown.get(i));}message("Выбрано всего: "+checked.size());}
    private void refresh(){
        shown.clear();List<String> labels=new ArrayList<>();
        for(Map.Entry<String,JSONObject> e:rows.entrySet()){
            JSONObject r=e.getValue();String u=e.getKey(),q=search.getText().toString().trim().toLowerCase(Locale.ROOT);int type=filter.getSelectedItemPosition();
            if(!(u+" "+r.optString("name")+" "+r.optString("origin")).toLowerCase(Locale.ROOT).contains(q)||!(type==8?RecoverySources.saved(r.optString("status")):RecoveryPolicy.matches(type,u,r.optString("mime"),r.optString("status"))))continue;
            shown.add(u);
            labels.add(r.optString("status","pending")+" · "+r.optString("source","web")+" · "+r.optLong("size",0)/1024+" КиБ\n"+r.optString("name",e.getKey())+(r.has("error")?"\n"+r.optString("error"):""));
        }
        list.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_list_item_multiple_choice,labels));list.clearChoices();for(int i=0;i<shown.size();i++)if(checked.contains(shown.get(i)))list.setItemChecked(i,true);
    }
    private static byte[] readSmall(InputStream in,long max)throws IOException{
        ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[65536];long n=0;int k;
        while((k=in.read(b))!=-1){n+=k;if(n>max)throw new IOException("Лимит анализа/метаданных");out.write(b,0,k);}return out.toByteArray();
    }
    private AtomicFile report(){return new AtomicFile(new File(root,"recovery-report.json"));}
    private void save()throws Exception{synchronized(reportLock){
        JSONArray a=new JSONArray();for(JSONObject r:rows.values())a.put(r);
        JSONObject obj=new JSONObject().put("format","phoenix-recovery-android-1").put("updated",System.currentTimeMillis()).put("files",a);
        byte[] b=obj.toString().getBytes(StandardCharsets.UTF_8);if(b.length>MAX_REPORT)throw new IOException("Отчёт слишком большой");
        AtomicFile af=report();FileOutputStream out=af.startWrite();
        try{out.write(b);af.finishWrite(out);}catch(Exception ex){af.failWrite(out);throw ex;}
    }}
    private void commit(String u,JSONObject r)throws Exception{synchronized(reportLock){rows.put(u,new JSONObject(r.toString()));save();}}
    private void openProject(){
        if(busy||ACTIVE.get())return;
        String name=project.getText().toString().trim();if(!name.matches("[A-Za-z0-9_-]{1,40}")){message("Имя проекта: латиница, цифры, _ и -");return;}
        try{
            File dir=getExternalFilesDir("recovery");if(dir==null)throw new IOException("Хранилище недоступно");
            File candidate=new File(dir,name).getCanonicalFile();if(!candidate.getPath().startsWith(dir.getCanonicalPath()+File.separator))throw new IOException("Недопустимый путь");
            if(!candidate.isDirectory()&&!candidate.mkdirs())throw new IOException("Не удалось создать папку");
            LinkedHashMap<String,JSONObject> loaded=new LinkedHashMap<>();
            AtomicFile af=new AtomicFile(new File(candidate,"recovery-report.json"));
            if(af.getBaseFile().exists()||new File(af.getBaseFile().getPath()+".bak").exists())try(InputStream in=af.openRead()){
                JSONArray files=new JSONObject(new String(readSmall(in,MAX_REPORT),StandardCharsets.UTF_8)).getJSONArray("files");
                if(files.length()>MAX_FILES)throw new IOException("Слишком много файлов");
                for(int i=0;i<files.length();i++){JSONObject r=files.getJSONObject(i);String u=RecoveryPolicy.url(r.getString("url"),null);loaded.put(u,r);}
            }
            root=candidate;checked.clear();rows.clear();rows.putAll(loaded);getPreferences(0).edit().putString("project",name).apply();refresh();
            message("Проект "+name+" · "+rows.size()+" файлов · свободно "+String.format(Locale.US,"%.1f",root.getUsableSpace()/(double)GIB)+" ГиБ");
        }catch(Exception ex){message("Ошибка: "+ex.getMessage());}
        setBusy(false);
    }
    private void addUrl(){
        if(root==null||busy)return;
        try{
            String u=RecoveryPolicy.url(url.getText().toString(),null);putUrl(u);save();checked.add(u);refresh();url.setText("");message("URL добавлен. Выберите файлы и нажмите «Скачать».");
        }catch(Exception ex){message("Ошибка: "+ex.getMessage());}
    }
    private void putUrl(String u)throws Exception{synchronized(reportLock){
        if(rows.containsKey(u))return;if(rows.size()>=MAX_FILES)throw new IOException("Лимит списка 10000 URL; создайте другой проект");
        rows.put(u,new JSONObject().put("url",u).put("status","pending"));
    }}
    private List<String> selection(){return new ArrayList<>(checked); }
    private void confirmDownload(){
        if(root==null||busy)return;List<String> selected=selection();selected.removeIf(RecoverySources::local);if(selected.isEmpty()){message("Выберите хотя бы один файл");return;}
        try{double n=Double.parseDouble(budget.getText().toString());if(!Double.isFinite(n)||n<0||n>100000)throw new Exception();limit=(long)(n*GIB);workers=Integer.parseInt(workerCount.getText().toString());if(workers<1||workers>8)throw new Exception();}catch(Exception ex){message("Проверьте лимит ГиБ и число потоков (1–8)");return;}
        Set<String> hosts=new TreeSet<>();for(String s:selected)hosts.add(RecoveryPolicy.host(s));
        String names=String.join("\n",hosts);if(names.length()>3000){message("Слишком много разных доменов; скачивайте группами");return;}
        new AlertDialog.Builder(this).setTitle("Подтверждение загрузки").setMessage("Скачивать "+selected.size()+" публичных файлов своих игр (или с разрешением) с доменов:\n"+names+"\nБез cookies и авторизации.")
            .setNegativeButton("Отмена",null).setPositiveButton("Скачать",(d,w)->start(()->runDownloads(selected))).show();
    }
    interface Job{void run()throws Exception;}
    private void start(Job job){
        if(busy||!ACTIVE.compareAndSet(false,true)){message("Другой процесс ещё завершается");return;}
        stop.set(false);setBusy(true);
        new Thread(()->{
            try{job.run();}catch(Exception ex){post(stop.get()?"Приостановлено. Выберите файлы для продолжения.":"Ошибка: "+ex.getMessage());}
            finally{calls.clear();ACTIVE.set(false);runOnUiThread(()->{if(!isDestroyed()){refresh();setBusy(false);}});}
        },"phoenix-recovery").start();
    }
    private void cancel(){stop.set(true);for(Call c:calls)c.cancel();if(busy)message("Остановка…");}
    @Override protected void onStop(){if(busy)cancel();super.onStop();}
    @Override public void onBackPressed(){if(busy){cancel();return;}super.onBackPressed();}
    private void checkStop()throws IOException{if(stop.get())throw new InterruptedIOException("Приостановлено");}
    private File local(String path)throws IOException{File f=new File(root,path).getCanonicalFile();if(!f.getPath().startsWith(root.getCanonicalPath()+File.separator))throw new IOException("Небезопасный путь");return f;}
    private long disk(File f){if(f.isFile())return f.length();long n=0;File[] a=f.listFiles();if(a!=null)for(File c:a)n+=disk(c);return n;}
    private String digest(File f)throws Exception{
        MessageDigest m=MessageDigest.getInstance("SHA-256");byte[] b=new byte[BUF];try(InputStream in=new FileInputStream(f)){int n;while((n=in.read(b))!=-1){checkStop();m.update(b,0,n);}}return RecoveryPolicy.hex(m.digest());
    }
    private synchronized void reserve(long n)throws IOException{
        if(limit>0&&n>limit-used)throw new IOException("Лимит проекта; увеличьте ГиБ или установите 0");
        if(root.getUsableSpace()<n+32L*1024*1024)throw new IOException("Недостаточно свободного места");
        used+=n;
    }
    private synchronized void release(long n){used=Math.max(0,used-n);}
    private void runDownloads(List<String> urls)throws Exception{
        used=disk(local("originals"));AtomicInteger next=new AtomicInteger(),done=new AtomicInteger();
        ExecutorService pool=Executors.newFixedThreadPool(Math.min(workers,urls.size()));
        List<Future<?>> jobs=new ArrayList<>();
        for(int i=0;i<Math.min(workers,urls.size());i++)jobs.add(pool.submit(()->{
            while(!stop.get()){
                int index=next.getAndIncrement();if(index>=urls.size())break;
                String u=urls.get(index);JSONObject r;
                synchronized(reportLock){r=new JSONObject(rows.get(u).toString());}
                try{fetch(u,r,index+1,urls.size());}
                catch(Exception ex){if(!RecoverySources.saved(r.optString("status"))){r.put("status",stop.get()?"paused":"missing");r.put("error",stop.get()?"Приостановлено":String.valueOf(ex.getMessage()));}else r.put("note","Анализ не завершён");}
                finally{forgetCall();}
                commit(u,r);int count=done.incrementAndGet();post("Обработано "+count+"/"+urls.size()+" · потоков "+workers);
            }
            return null;
        }));
        pool.shutdown();Exception error=null;
        for(Future<?> f:jobs)try{f.get();}catch(ExecutionException ex){if(error==null)error=new IOException("Ошибка записи отчёта",ex.getCause());stop.set(true);for(Call c:calls)c.cancel();}
        if(error!=null)throw error;
        post((stop.get()?"Приостановлено: ":"Обработано: ")+done.get()+"/"+urls.size()+" · список обновлён.");
    }
    private void forgetCall(){Call old=current.get();if(old!=null)calls.remove(old);current.remove();}
    private Response request(String u,Map<String,String> headers)throws Exception{
        if(RecoverySources.local(u))throw new IOException("Локальный ресурс не загружается из сети");
        Request.Builder b=new Request.Builder().url(u).get().header("User-Agent","Phoenix-Recovery-Android/0.4").header("Accept-Encoding","identity");
        for(Map.Entry<String,String> h:headers.entrySet())b.header(h.getKey(),h.getValue());
        checkStop();forgetCall();Call c=client.newCall(b.build());current.set(c);calls.add(c);if(stop.get())c.cancel();return c.execute();
    }
    private Response follow(String seed,Map<String,String> headers)throws Exception{
        String u=seed;
        for(int i=0;i<6;i++){
            Response r=request(u,headers);int code=r.code();
            if(code!=301&&code!=302&&code!=303&&code!=307&&code!=308)return r;
            String loc=r.header("Location");r.close();
            if(loc==null)throw new IOException("Redirect без Location");
            String next=RecoveryPolicy.url(loc,u);
            if(RecoverySources.original(seed)!=null&&(!RecoverySources.stamp(seed).equals(RecoverySources.stamp(next))||!Objects.equals(RecoverySources.original(seed),RecoverySources.original(next)))){if(RecoverySources.original(next)!=null)putUrl(next);throw new IOException("Другой архивный снимок: подтвердите новый адрес");}
            if(!RecoveryPolicy.host(next).equals(RecoveryPolicy.host(seed))){putUrl(next);throw new IOException("Внешний redirect: новый адрес добавлен в список для подтверждения");}
            u=next;
        }
        throw new IOException("Лимит перенаправлений");
    }
    private static boolean strong(String e){return e!=null&&e.startsWith("\"")&&e.endsWith("\"")&&e.length()<=1024;}
    private void fetch(String u,JSONObject r,int index,int total)throws Exception{
        String path=RecoveryPolicy.path(u);File dest=local(path),part=local(path+".part");
        if(!dest.getParentFile().isDirectory()&&!dest.getParentFile().mkdirs()&&!dest.getParentFile().isDirectory())throw new IOException("Папка недоступна");
        if(RecoverySources.saved(r.optString("status"))&&dest.isFile()&&dest.length()==r.optLong("size")&&digest(dest).equals(r.optString("sha256"))){scan(dest,r);return;}
        r.put("status","pending");r.remove("error");
        long offset=part.isFile()?part.length():0;String tag=r.optString("etag"),previousFinal=r.optString("final_url");
        boolean resume=offset>0&&strong(tag);Map<String,String> headers=new HashMap<>();
        if(resume){headers.put("Range","bytes="+offset+"-");headers.put("If-Range",tag);}
        Response res=follow(u,headers);
        if(resume&&(res.code()==416||res.code()==206&&(!tag.equals(res.header("ETag"))||!previousFinal.equals(res.request().url().toString())||res.body()==null||RecoveryPolicy.rangeRemaining(res.header("Content-Range"),offset,res.body().contentLength())<0))){
            res.close();resume=false;res=follow(u,Collections.emptyMap());
        }
        try(Response response=res){
            int code=response.code();String finalUrl=RecoveryPolicy.url(response.request().url().toString(),null),mime=response.header("Content-Type","application/octet-stream").split(";")[0].toLowerCase(Locale.ROOT);
            r.put("http",code).put("mime",mime);
            if(code!=200&&code!=206)throw new IOException("HTTP "+code);
            if(!"identity".equalsIgnoreCase(response.header("Content-Encoding","identity")))throw new IOException("Неподдерживаемое кодирование");
            ResponseBody body=response.body();if(body==null)throw new IOException("Пустой ответ");
            long expected=body.contentLength();
            if(code==206){
                long rem=RecoveryPolicy.rangeRemaining(response.header("Content-Range"),offset,expected);
                if(!resume||rem<0||!tag.equals(response.header("ETag"))||!previousFinal.equals(finalUrl))throw new IOException("Некорректный Range/ETag");
                expected=rem;
            }else{if(part.exists()){long old=part.length();if(!part.delete())throw new IOException("Не удалось заменить часть");release(old);}offset=0;}
            r.put("etag",response.header("ETag","")).put("final_url",finalUrl).put("status","downloading").put("path",path);commit(u,r);
            long received=0,last=0;byte[] b=new byte[BUF];
            try(InputStream in=body.byteStream();FileOutputStream out=new FileOutputStream(part,offset>0)){
                int n;while((n=in.read(b))!=-1){checkStop();if(expected>=0&&received+n>expected)throw new IOException("Ответ длиннее заявленного");
                    reserve(n);out.write(b,0,n);received+=n;
                    if(System.currentTimeMillis()-last>500){last=System.currentTimeMillis();post(index+"/"+total+" · "+String.format(Locale.US,"%.1f МиБ",(offset+received)/1048576.0)+" · "+u);}
                }out.getFD().sync();
            }
            if(expected>=0&&received!=expected)throw new IOException("Неполный ответ");
            String sha=digest(part);long old=dest.isFile()?dest.length():0;
            java.nio.file.Files.move(part.toPath(),dest.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            release(old);r.put("status",RecoverySources.original(u)==null?"original":"recovered").put("source",RecoverySources.original(u)==null?"web":"wayback").put("origin",RecoverySources.original(u)==null?u:RecoverySources.original(u)).put("snapshot",RecoverySources.stamp(u)).put("path",path).put("size",dest.length()).put("sha256",sha).put("date",System.currentTimeMillis());r.remove("error");commit(u,r);
            scan(dest,r);
        }finally{forgetCall();}
    }
    private void scan(File f,JSONObject r)throws Exception{
        String mime=r.optString("mime");String u=r.optString("final_url",r.getString("url"));
        if(!mime.contains("html")&&!mime.contains("javascript")&&!mime.contains("css")&&!mime.contains("json")&&!URI.create(u).getPath().matches("(?i).*\\.(html?|m?js|css|json|map|gltf)$"))return;
        if(f.length()>SCAN){r.put("note","Текст больше 8 МиБ: анализ пропущен, оригинал сохранён");return;}
        String text;try(InputStream in=new FileInputStream(f)){text=new String(readSmall(in,SCAN),StandardCharsets.UTF_8);}
        for(String link:(RecoverySources.original(u)!=null?RecoverySources.archiveLinks(text,u):RecoveryPolicy.links(text,u))){checkStop();try{putUrl(link);}catch(IOException ex){r.put("note","Лимит списка 10000 URL");break;}}
    }
    private boolean readBudget(){
        try{double n=Double.parseDouble(budget.getText().toString());if(!Double.isFinite(n)||n<0||n>100000)throw new Exception();limit=(long)(n*GIB);return true;}catch(Exception e){message("Неверный бюджет ГиБ");return false;}
    }
    private void sourceMenu(){
        if(root==null||busy)return;
        String[] labels={"Wayback: найти снимок по URL","Импорт ZIP / APK / HAR / MHTML / WARC / файла","Извлечь Base64 / Source Maps из выбранных","Импорт папки с ресурсами / выгрузки кеша","Сохранить один выбранный ресурс"};
        new AlertDialog.Builder(this).setTitle("Источники восстановления").setItems(labels,(d,i)->{
            if(i==0)waybackDialog();else if(i==1){
                if(!readBudget())return;
                new AlertDialog.Builder(this).setTitle("Локальная копия своей игры").setMessage("Импортируйте только свои или разрешённые ресурсы. HAR должен быть обезличен и содержать тела публичных ответов. ZIP/APK временно копируется на диск: нужно свободное место для копии и извлечённых файлов. Секреты внутри произвольных файлов не могут быть автоматически исключены полностью.")
                    .setNegativeButton("Отмена",null).setPositiveButton("Выбрать файл",(a,b)->{Intent intent=new Intent(Intent.ACTION_OPEN_DOCUMENT);intent.addCategory(Intent.CATEGORY_OPENABLE);intent.setType("*/*");startActivityForResult(intent,IMPORT_FILE);}).show();
            }else if(i==4){chooseOne();
            }else if(i==3){
                if(!readBudget())return;
                new AlertDialog.Builder(this).setTitle("Папка своей игры").setMessage("Выберите сохранённую папку или вручную выгруженный кеш. Читаются только поддерживаемые клиентские файлы; секреты внутри произвольного файла требуют ручной проверки.").setNegativeButton("Отмена",null).setPositiveButton("Выбрать",(a,b)->startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE),IMPORT_TREE)).show();
            }else{
                if(!readBudget())return;List<String> selected=selection();if(selected.isEmpty()){message("Выберите скачанные файлы");return;}start(()->extractSelected(selected));
            }
        }).show();
    }
    private void waybackDialog(){
        LinearLayout panel=new LinearLayout(this);panel.setOrientation(LinearLayout.VERTICAL);panel.setPadding(dp(12),dp(8),dp(12),dp(8));
        EditText address=edit("Исходный HTTPS URL",url.getText().toString());List<String> selected=selection();if(address.getText().length()==0&&selected.size()==1&&!RecoverySources.local(selected.get(0)))address.setText(selected.get(0));
        EditText date=edit("Дата ГГГГММДД или пусто","");panel.addView(address);panel.addView(date);
        new AlertDialog.Builder(this).setTitle("Wayback Machine").setMessage("Проверка публичного снимка собственной игры. Адрес будет передан Internet Archive. Найденный снимок нужно выбрать для скачивания.").setView(panel).setNegativeButton("Отмена",null).setPositiveButton("Найти",(d,w)->{
            try{String original=RecoveryPolicy.url(address.getText().toString(),null),lookup=RecoverySources.lookup(original,date.getText().toString().trim());start(()->findSnapshot(lookup,original));}
            catch(Exception ex){message("Wayback: "+ex.getMessage());}
        }).show();
    }
    private void findSnapshot(String lookup,String original)throws Exception{
        try(Response r=follow(lookup,Collections.emptyMap())){
            if(r.code()!=200||r.body()==null)throw new IOException("Wayback HTTP "+r.code());
            JSONObject j=new JSONObject(new String(readSmall(r.body().byteStream(),1024*1024),StandardCharsets.UTF_8));
            JSONObject snapshots=j.optJSONObject("archived_snapshots"),closest=snapshots==null?null:snapshots.optJSONObject("closest");
            if(closest==null||!closest.optBoolean("available")||!"200".equals(closest.optString("status"))){post("Wayback: доступный снимок не найден");return;}
            String candidate=closest.optString("url");if(candidate.startsWith("http://web.archive.org/"))candidate="https://"+candidate.substring(7);
            String capture=RecoverySources.archiveUrl(candidate);
            if(!closest.optString("timestamp").equals(RecoverySources.stamp(capture)))throw new IOException("Дата ответа не совпадает");
            String origin=RecoverySources.original(capture);
            if(!RecoveryPolicy.url(origin.startsWith("http://")?"https://"+origin.substring(7):origin,null).equals(original))throw new IOException("Снимок другого адреса");
            putUrl(capture);synchronized(reportLock){JSONObject row=rows.get(capture);row.put("source","wayback").put("origin",origin).put("snapshot",RecoverySources.stamp(capture));save();}
            post("Wayback: найден "+RecoverySources.stamp(capture)+". Выберите новый адрес в списке.");
        }finally{forgetCall();}
    }
    private String documentName(Uri uri){
        try(android.database.Cursor c=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(c!=null&&c.moveToFirst())return c.getString(0);}catch(Exception ignored){}
        return "resource.bin";
    }
    private InputStream document(Uri uri)throws IOException{InputStream in=getContentResolver().openInputStream(uri);if(in==null)throw new IOException("Файл недоступен");return in;}
    private void importFile(Uri uri)throws Exception{
        used=disk(local("originals"));String name=RecoverySources.safeLeaf(documentName(uri));String lower=name.toLowerCase(Locale.ROOT);
        if(lower.endsWith(".zip")||lower.endsWith(".apk"))importArchive(uri,name,lower.endsWith(".apk"));
        else if(lower.endsWith(".mhtml")||lower.endsWith(".mht")||lower.endsWith(".warc")||lower.endsWith(".warc.gz")){importCapture(uri,name,lower);return;}
        else if(lower.endsWith(".har")){try(InputStream in=document(uri)){importHar(new JSONObject(new String(readSmall(in,MAX_REPORT),StandardCharsets.UTF_8)),name);}}
        else{
            if(!RecoverySources.entry(name,false))throw new IOException("Неподдерживаемый тип локального ресурса");
            try(InputStream in=document(uri)){store(in,-1,-1,name,"local",name,RecoverySources.mime(name),"original");}
        }
        if(!lower.endsWith(".zip")&&!lower.endsWith(".apk")&&!lower.endsWith(".har"))post("Импорт завершён. Исходная версия сохранена отдельно.");
    }
    private void importCapture(Uri uri,String name,String lower)throws Exception{
        // No full disk copy needed for WARC. Only MHTML is bounded in-memory.
        String provenance=name+" · import "+System.currentTimeMillis();
        RecoveryArchive.Sink sink=(address,leaf,mime,date,body,length)->{
            checkStop();store(body,length,-1,leaf,lower.endsWith(".mht")||lower.endsWith(".mhtml")?"mhtml":"warc",provenance+" · "+date,mime,"recovered",address);
        };
        RecoveryArchive.Stats stats;
        try(InputStream in=document(uri)){
            stats=lower.endsWith(".mht")||lower.endsWith(".mhtml")?RecoveryArchive.mhtml(in,sink,this::checkStop):RecoveryArchive.warc(in,lower.endsWith(".gz"),sink,this::checkStop);
        }
        post("Архив браузера: восстановлено "+stats.accepted+", пропущено "+stats.skipped);
    }
    private void importTree(Uri tree)throws Exception{
        used=disk(local("originals"));
        String rootId=DocumentsContract.getTreeDocumentId(tree);String group="folder-"+System.currentTimeMillis();int[] counts={0,0,0};
        walkTree(tree,rootId,"",group,0,new HashSet<>(),counts);
        post("Папка: сохранено "+counts[0]+", пропущено "+counts[1]);
    }
    private void walkTree(Uri tree,String id,String prefix,String group,int depth,Set<String> seen,int[] counts)throws Exception{
        checkStop();if(depth>32||!seen.add(id))return;
        Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
        String[] cols={DocumentsContract.Document.COLUMN_DOCUMENT_ID,DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_MIME_TYPE,DocumentsContract.Document.COLUMN_SIZE};
        try(android.database.Cursor c=getContentResolver().query(children,cols,null,null,null)){
            if(c==null)throw new IOException("Папка недоступна");
            while(c.moveToNext()){
                checkStop();if(++counts[2]>100000)throw new IOException("Лимит записей папки");
                String child=c.getString(0),name=c.getString(1),mime=c.getString(2);
                if(name==null||name.isEmpty()||name.equals(".")||name.equals("..")||name.contains("/")||name.contains("\\")||name.contains(":")||name.chars().anyMatch(x->x<32||x==127)){counts[1]++;continue;}
                String path=prefix+name;
                if(path.length()>2048||RecoverySources.PRIVATE.matcher(path).find()){counts[1]++;continue;}
                if(DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)){walkTree(tree,child,path+"/",group,depth+1,seen,counts);continue;}
                if(!RecoverySources.entry(path,false)){counts[1]++;continue;}
                Uri doc=DocumentsContract.buildDocumentUriUsingTree(tree,child);long size=c.isNull(3)?-1:c.getLong(3);
                try(InputStream in=document(doc)){store(in,size,-1,path,"folder",group,RecoverySources.mime(path),"original");}
                counts[0]++;post("Папка: "+counts[0]+" · "+path);
            }
        }
    }
    private void importArchive(Uri uri,String name,boolean apk)throws Exception{
        File tmp=File.createTempFile("archive-",".tmp",root);int imported=0,skipped=0;
        try{
            MessageDigest m=MessageDigest.getInstance("SHA-256");byte[] b=new byte[BUF];
            try(InputStream in=document(uri);FileOutputStream out=new FileOutputStream(tmp)){
                int n;while((n=in.read(b))!=-1){checkStop();if(root.getUsableSpace()<n+32L*1024*1024)throw new IOException("Нет места для временной копии архива");out.write(b,0,n);m.update(b,0,n);}
            }
            String provenance=name+" sha256:"+RecoveryPolicy.hex(m.digest());
            try(ZipFile z=new ZipFile(tmp)){
                if(z.size()>100000)throw new IOException("Слишком много записей архива");
                Enumeration<? extends ZipEntry> entries=z.entries();
                while(entries.hasMoreElements()){
                    checkStop();ZipEntry e=entries.nextElement();
                    if(e.isDirectory()||!RecoverySources.entry(e.getName(),apk)||e.getSize()<0||e.getCrc()<0){skipped++;continue;}
                    try(InputStream in=z.getInputStream(e)){store(in,e.getSize(),e.getCrc(),e.getName(),apk?"apk":"zip",provenance,RecoverySources.mime(e.getName()),"original");}
                    imported++;post("Импорт: "+imported+" · пропущено "+skipped);
                }
            }
            post("Архив: импортировано "+imported+", пропущено "+skipped);
        }finally{tmp.delete();}
    }
    private static boolean privateHeaders(JSONArray headers){
        if(headers==null)return false;
        for(int i=0;i<headers.length();i++){JSONObject h=headers.optJSONObject(i);if(h==null)continue;String n=h.optString("name").toLowerCase(Locale.ROOT);if(n.equals("authorization")||n.equals("proxy-authorization")||n.equals("cookie")||n.equals("set-cookie")||n.contains("token")||n.contains("api-key"))return true;}
        return false;
    }
    private void importHar(JSONObject har,String name)throws Exception{
        JSONObject log=har.optJSONObject("log");JSONArray entries=log==null?null:log.optJSONArray("entries");if(entries==null)throw new IOException("Некорректный HAR");
        int imported=0,skipped=0;
        for(int i=0;i<entries.length();i++){
            checkStop();JSONObject e=entries.optJSONObject(i);if(e==null){skipped++;continue;}
            JSONObject req=e.optJSONObject("request"),res=e.optJSONObject("response");
            if(req==null||res==null||!"GET".equals(req.optString("method"))||res.optInt("status")!=200||privateHeaders(req.optJSONArray("headers"))||privateHeaders(res.optJSONArray("headers"))||(req.optJSONArray("cookies")!=null&&req.optJSONArray("cookies").length()>0)||(res.optJSONArray("cookies")!=null&&res.optJSONArray("cookies").length()>0)){skipped++;continue;}
            String u;try{u=RecoveryPolicy.url(req.optString("url"),null);}catch(Exception ex){skipped++;continue;}
            JSONObject c=res.optJSONObject("content");if(c==null||!c.has("text")||c.isNull("text")||RecoverySources.local(u)){skipped++;continue;}
            String path=URI.create(u).getPath();String leaf=path.endsWith("/")?"index.html":RecoverySources.safeLeaf(path),mime=c.optString("mimeType",RecoverySources.mime(leaf)).split(";")[0];
            // Only named static assets or an HTML entry page; do not preserve arbitrary JSON API response bodies.
            if(!RecoverySources.entry(leaf,false)||(!mime.contains("html")&&(!path.contains(".")||mime.contains("json"))&&!path.matches("(?i).+\\.(json|map|gltf)$"))){skipped++;continue;}
            byte[] data;
            try{data="base64".equals(c.optString("encoding"))?android.util.Base64.decode(c.getString("text"),android.util.Base64.DEFAULT):c.getString("text").getBytes(StandardCharsets.UTF_8);}catch(Exception ex){skipped++;continue;}
            if(data.length>SCAN){skipped++;continue;}
            store(new ByteArrayInputStream(data),data.length,-1,leaf,"har",name+" · "+e.optString("startedDateTime"),mime,"recovered",u);imported++;
        }
        post("HAR: восстановлено "+imported+", пропущено "+skipped);
    }
    private void extractSelected(List<String> selected)throws Exception{
        used=disk(local("originals"));int count=0;
        for(String u:selected){
            checkStop();JSONObject r=rows.get(u);if(r==null||!RecoverySources.saved(r.optString("status")))continue;
            File f=local(RecoveryPolicy.path(u));if(!f.isFile()||f.length()>SCAN)continue;
            String mime=r.optString("mime"),name=r.optString("name",URI.create(u).getPath());
            if(RecoveryPolicy.kind(u,mime)!=2&&RecoveryPolicy.kind(u,mime)!=3)continue;
            String text;try(InputStream in=new FileInputStream(f)){text=new String(readSmall(in,SCAN),StandardCharsets.UTF_8);}
            String provenance=r.optString("origin",u)+" sha256:"+r.optString("sha256");
            Matcher match=RecoverySources.DATA.matcher(text);int seq=0;
            while(match.find()){
                checkStop();String type=match.group(1).toLowerCase(Locale.ROOT),ext=RecoverySources.dataExtension(type);if(ext==null)continue;
                byte[] data;try{data=android.util.Base64.decode(match.group(2),android.util.Base64.DEFAULT);}catch(IllegalArgumentException ex){continue;}
                String n="embedded-"+(++seq)+"."+ext;
                if("application/json".equals(type)&&match.start()>0&&text.substring(Math.max(0,match.start()-80),match.start()).contains("sourceMappingURL")){
                    try{count+=sourceMap(new JSONObject(new String(data,StandardCharsets.UTF_8)),provenance+" inline-map");}catch(JSONException ignored){}
                }
                store(new ByteArrayInputStream(data),data.length,-1,n,"base64",provenance,type,"derived");count++;
            }
            if(name.toLowerCase(Locale.ROOT).endsWith(".map")||URI.create(u).getPath().endsWith(".map")){
                try{count+=sourceMap(new JSONObject(text),provenance);}catch(JSONException ex){post("Source Map не распознана: "+name);}
            }
        }
        post("Извлечено ресурсов / исходников: "+count);
    }
    private int sourceMap(JSONObject map,String provenance)throws Exception{
        if(map.optInt("version")!=3)return 0;JSONArray names=map.optJSONArray("sources"),contents=map.optJSONArray("sourcesContent");if(names==null||contents==null)return 0;
        int count=0;for(int i=0;i<Math.min(names.length(),contents.length());i++){
            checkStop();if(contents.isNull(i)||!(contents.opt(i) instanceof String))continue;
            String name=names.optString(i),leaf=RecoverySources.safeLeaf(name);if(!RecoverySources.entry(leaf,false)||RecoverySources.PRIVATE.matcher(name).find())continue;
            byte[] data=contents.getString(i).getBytes(StandardCharsets.UTF_8);
            store(new ByteArrayInputStream(data),data.length,-1,leaf,"source-map",provenance+" · "+name,RecoverySources.mime(leaf),"derived");count++;
        }return count;
    }
    private void store(InputStream in,long expected,long expectedCrc,String name,String source,String origin,String mime,String status)throws Exception{
        store(in,expected,expectedCrc,name,source,origin,mime,status,"");
    }
    private void store(InputStream in,long expected,long expectedCrc,String name,String source,String origin,String mime,String status,String originalUrl)throws Exception{
        checkStop();if(rows.size()>=MAX_FILES)throw new IOException("Лимит списка 10000 ресурсов");
        if(expected>=0&&limit>0&&expected>limit-used)throw new IOException("Лимит проекта");
        File tmp=File.createTempFile("resource-",".tmp",root);long reserved=0;boolean moved=false;
        try{
            MessageDigest m=MessageDigest.getInstance("SHA-256");CRC32 crc=new CRC32();byte[] b=new byte[BUF];long total=0;
            try(FileOutputStream out=new FileOutputStream(tmp)){
                int n;while((n=in.read(b))!=-1){checkStop();if(expected>=0&&n>expected-total)throw new IOException("Размер ресурса не совпадает");reserve(n);reserved+=n;out.write(b,0,n);m.update(b,0,n);crc.update(b,0,n);total+=n;}out.getFD().sync();
            }
            if(expected>=0&&total!=expected||expectedCrc>=0&&crc.getValue()!=expectedCrc)throw new IOException("Размер/CRC ресурса не совпадает");
            String sha=RecoveryPolicy.hex(m.digest()),u=RecoverySources.key(name,sha,source+" "+origin+" "+originalUrl),path=RecoveryPolicy.path(u);File dest=local(path);
            JSONObject old=rows.get(u);if(old!=null&&dest.isFile()&&dest.length()==total&&digest(dest).equals(sha))return;
            if(!dest.getParentFile().isDirectory()&&!dest.getParentFile().mkdirs())throw new IOException("Папка недоступна");
            long before=dest.isFile()?dest.length():0;
            java.nio.file.Files.move(tmp.toPath(),dest.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);moved=true;release(before);
            JSONObject row=new JSONObject().put("url",u).put("status",status).put("source",source).put("origin",origin).put("original_url",originalUrl).put("name",name).put("path",path).put("mime",mime).put("size",total).put("sha256",sha).put("date",System.currentTimeMillis());
            commit(u,row);
        }finally{if(!moved){tmp.delete();release(reserved);}}
    }
    private void preview(String u){
        JSONObject r=rows.get(u);if(r==null)return;
        String details=r.optString("name",u)+"\nИсточник: "+r.optString("origin",u)+"\n"+r.optString("status")+"\n"+r.optString("mime")+"\n"+r.optLong("size")+" байт\nSHA-256: "+r.optString("sha256","—");
        if(!RecoverySources.saved(r.optString("status"))){new AlertDialog.Builder(this).setTitle("Ресурс").setMessage(details).setPositiveButton("OK",null).show();return;}
        try{
            File f=local(RecoveryPolicy.path(u));if(!f.isFile())throw new IOException("Файл отсутствует");
            LinearLayout panel=new LinearLayout(this);panel.setOrientation(LinearLayout.VERTICAL);panel.setPadding(dp(12),dp(8),dp(12),dp(8));
            TextView meta=new TextView(this);meta.setText(details);panel.addView(meta);
            int kind=RecoveryPolicy.kind(u,r.optString("mime"));
            if(kind==1&&f.length()<=32L*1024*1024){
                BitmapFactory.Options o=new BitmapFactory.Options();o.inJustDecodeBounds=true;BitmapFactory.decodeFile(f.getPath(),o);
                if(o.outWidth>0&&o.outHeight>0&&o.outWidth<=32768&&o.outHeight<=32768){
                    o.inSampleSize=1;while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>1024)o.inSampleSize*=2;o.inJustDecodeBounds=false;
                    Bitmap img=BitmapFactory.decodeFile(f.getPath(),o);
                    if(img!=null){ImageView v=new ImageView(this);v.setImageBitmap(img);v.setScaleType(ImageView.ScaleType.FIT_CENTER);panel.addView(v,new LinearLayout.LayoutParams(-1,dp(240)));}
                }
            }else if(kind==2||kind==3){
                byte[] buf=new byte[16384];int n;try(InputStream in=new FileInputStream(f)){n=in.read(buf);}
                TextView text=new TextView(this);text.setText(n<0?"":new String(buf,0,n,StandardCharsets.UTF_8));text.setTextIsSelectable(true);text.setTypeface(android.graphics.Typeface.MONOSPACE);panel.addView(text);
            }
            ScrollView sc=new ScrollView(this);sc.addView(panel);new AlertDialog.Builder(this).setTitle("Локальный предпросмотр").setView(sc).setPositiveButton("OK",null).show();
        }catch(Exception ex){message("Предпросмотр: "+ex.getMessage());}
    }
    private void chooseOne(){
        List<String> ids=selection();if(ids.size()!=1){message("Выберите один скачанный файл");return;}
        String u=ids.get(0);JSONObject r=rows.get(u);if(r==null||!RecoverySources.saved(r.optString("status"))){message("Файл ещё не скачан");return;}
        exportOneId=u;String name=RecoverySources.safeLeaf(r.optString("name",URI.create(u).getPath()));if(name.equals("resource.bin")&&r.optString("mime").contains("json"))name="map.json";
        Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);i.addCategory(Intent.CATEGORY_OPENABLE);i.setType("application/octet-stream");i.putExtra(Intent.EXTRA_TITLE,name);startActivityForResult(i,EXPORT_ONE);
    }
    private void exportOne(Uri target,String u)throws Exception{
        boolean ok=false;
        try{
            JSONObject r=rows.get(u);if(r==null||!RecoverySources.saved(r.optString("status")))throw new IOException("Ресурс недоступен");
            File f=local(RecoveryPolicy.path(u));if(!f.isFile()||f.length()!=r.optLong("size")||!digest(f).equals(r.optString("sha256")))throw new IOException("Ресурс изменён или отсутствует");
            try(InputStream in=new FileInputStream(f);OutputStream out=getContentResolver().openOutputStream(target,"w")){
                if(out==null)throw new IOException("Нет доступа к файлу");byte[] b=new byte[BUF];int n;while((n=in.read(b))!=-1){checkStop();out.write(b,0,n);}out.flush();checkStop();
            }
            ok=true;post("Ресурс сохранён");
        }finally{if(!ok){try{DocumentsContract.deleteDocument(getContentResolver(),target);}catch(Exception ignored){post("Удалите незавершённый файл вручную");}}}
    }
    private void chooseZip(){
        if(root==null||busy)return;boolean any=false;for(JSONObject r:rows.values())if(RecoverySources.saved(r.optString("status")))any=true;
        if(!any){message("Сначала скачайте файлы");return;}
        new AlertDialog.Builder(this).setTitle("Формат ZIP").setItems(new String[]{"Оригиналы + отчёты","Редактируемая структура + отчёты"},(d,w)->{
            editableZip=w==1;Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);i.addCategory(Intent.CATEGORY_OPENABLE);i.setType("application/zip");i.putExtra(Intent.EXTRA_TITLE,"Phoenix-"+(editableZip?"client-":"recovery-")+root.getName()+".zip");startActivityForResult(i,SAVE_ZIP);
        }).show();
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==EXPORT_ONE){String u=exportOneId;exportOneId=null;if(result==RESULT_OK&&data!=null&&data.getData()!=null&&u!=null){Uri target=data.getData();start(()->exportOne(target,u));}return;}
        if(request==IMPORT_TREE&&result==RESULT_OK&&data!=null&&data.getData()!=null){Uri target=data.getData();start(()->importTree(target));return;}
        if(request==IMPORT_FILE&&result==RESULT_OK&&data!=null&&data.getData()!=null){Uri target=data.getData();start(()->importFile(target));return;}
        if(request==SAVE_ZIP&&result==RESULT_OK&&data!=null&&data.getData()!=null){Uri target=data.getData();start(()->export(target));}
    }
    private String originalAddress(JSONObject r){
        String u=r.optString("original_url");if(!u.isEmpty())return u;
        u=r.optString("url");if(!RecoverySources.local(u)){String original=RecoverySources.original(u);return original==null?u:original;}return "";
    }
    private Map<String,String> exportPaths(boolean editable)throws Exception{
        Map<String,String> result=new LinkedHashMap<>();Set<String> usedNames=new HashSet<>();
        for(JSONObject r:rows.values()){
            checkStop();if(!RecoverySources.saved(r.optString("status")))continue;
            String u=r.getString("url"),path=RecoveryPolicy.path(u);
            if(editable){
                String source=r.optString("source","web"),orig=originalAddress(r),name=r.optString("name",RecoverySources.safeLeaf(URI.create(u).getPath()));
                try{path=RecoveryLayout.proposed(u,orig,source,r.optString("origin",u),name,r.optString("snapshot"));}
                catch(Exception ex){path="editable-client/unmapped/"+RecoverySources.safeLeaf(name);}
                path=RecoveryLayout.unique(path,u,usedNames);
            }
            result.put(u,path);
        }return result;
    }
    private JSONObject dependencyIndex(Map<String,String> paths)throws Exception{
        JSONArray entries=new JSONArray();Map<String,List<String>> candidates=new HashMap<>();
        for(JSONObject r:rows.values()){
            String u=r.getString("url"),address=originalAddress(r);
            if(paths.containsKey(u)&&!address.isEmpty())candidates.computeIfAbsent(address,k->new ArrayList<>()).add(u);
        }
        int total=0,missing=0,ambiguous=0,skipped=0;boolean capped=false;
        for(JSONObject r:rows.values()){
            checkStop();String u=r.getString("url");if(!paths.containsKey(u))continue;
            String address=originalAddress(r),mime=r.optString("mime");
            JSONObject entry=new JSONObject().put("id",u).put("file",paths.get(u)).put("original_url",address).put("source",r.optString("source","web")).put("sha256",r.optString("sha256")).put("entrypoint_candidate",mime.contains("html")||URI.create(u).getPath().matches("(?i).*\\.html?$"));
            JSONArray edges=new JSONArray();
            File f=local(RecoveryPolicy.path(u));int kind=RecoveryPolicy.kind(u,mime);
            if((kind==2||kind==3)&&!address.isEmpty()&&f.isFile()&&f.length()<=SCAN&&!capped){
                String text;try(InputStream in=new FileInputStream(f)){text=new String(readSmall(in,SCAN),StandardCharsets.UTF_8);}
                boolean archive=RecoverySources.original(u)!=null;
                String base=address.startsWith("http://")?"https://"+address.substring(7):address;
                List<String> links=archive?RecoverySources.archiveLinks(text,u):RecoveryPolicy.links(text,base);
                for(String link:links){
                    checkStop();if(total>=50000){capped=true;break;}total++;
                    List<String> found=new ArrayList<>();
                    if(paths.containsKey(link))found.add(link);
                    String original=RecoverySources.original(link);if(original==null)original=link;
                    for(String candidate:candidates.getOrDefault(original,Collections.emptyList()))if(!found.contains(candidate)&&found.size()<16)found.add(candidate);
                    JSONArray choices=new JSONArray();for(String candidate:found)choices.put(paths.get(candidate));
                    String state=found.isEmpty()?"missing":found.size()>1?"multiple_versions":found.get(0).equals(link)?"exact":"alternate_version";
                    if(found.isEmpty())missing++;else if(found.size()>1||!found.get(0).equals(link))ambiguous++;
                    edges.put(new JSONObject().put("requested",link).put("status",state).put("candidates",choices));
                }
            }else if(kind==2||kind==3){skipped++;entry.put("analysis","skipped: no public base URL, large text or edge budget");}
            entry.put("dependencies",edges);entries.put(entry);
        }
        return new JSONObject().put("format","phoenix-client-index-1").put("files",entries).put("edges",total).put("missing",missing).put("alternate_or_multiple",ambiguous).put("skipped_texts",skipped).put("edge_limit_reached",capped).put("note","Static heuristic only. Versions are not automatically merged; imports and URLs are not rewritten. Dynamic/API requests are not captured. Do not execute untrusted files.");
    }
    private void export(Uri target)throws Exception{
        save();Map<String,String> paths=exportPaths(editableZip);post("Анализ зависимостей…");JSONObject dependency=dependencyIndex(paths);byte[] b=new byte[BUF];boolean ok=false;
        try(OutputStream out=getContentResolver().openOutputStream(target,"w")){
            if(out==null)throw new IOException("Не удалось открыть ZIP");
            try(ZipOutputStream z=new ZipOutputStream(new BufferedOutputStream(out,BUF))){
                z.setLevel(0);
                for(JSONObject r:rows.values()){
                    checkStop();if(!RecoverySources.saved(r.optString("status")))continue;
                    String path=RecoveryPolicy.path(r.getString("url"));File f=local(path);
                    if(!f.isFile()||f.length()!=r.optLong("size"))throw new IOException("Файл отсутствует/изменён: "+path);
                    MessageDigest m=MessageDigest.getInstance("SHA-256");z.putNextEntry(new ZipEntry(paths.get(r.getString("url"))));
                    try(InputStream in=new FileInputStream(f)){int n;while((n=in.read(b))!=-1){checkStop();m.update(b,0,n);z.write(b,0,n);}}
                    if(!RecoveryPolicy.hex(m.digest()).equals(r.optString("sha256")))throw new IOException("SHA-256 не совпал: "+path);
                    z.closeEntry();post("ZIP: "+path);
                }
                z.putNextEntry(new ZipEntry("recovery-report.json"));try(InputStream in=report().openRead()){int n;while((n=in.read(b))!=-1){checkStop();z.write(b,0,n);}}z.closeEntry();
                z.putNextEntry(new ZipEntry("client-index.json"));z.write(dependency.toString().getBytes(StandardCharsets.UTF_8));z.closeEntry();
                z.putNextEntry(new ZipEntry("README.txt"));z.write("Phoenix Recovery: see recovery-report.json for provenance and client-index.json for actual ZIP paths, static dependencies, missing files and alternate versions. Editable export preserves source bytes; URLs are not rewritten. Not a runnable game; no backend. Review files before sharing.".getBytes(StandardCharsets.UTF_8));z.closeEntry();checkStop();
            }
            ok=true;post("ZIP сохранён. Оригиналы и отчёт сохранены в проекте.");
        }finally{
            if(!ok){boolean deleted=false;try{deleted=DocumentsContract.deleteDocument(getContentResolver(),target);}catch(Exception ignored){}if(!deleted)runOnUiThread(()->{if(!isDestroyed())Toast.makeText(this,"ZIP не завершён; удалите частичный файл вручную.",Toast.LENGTH_LONG).show();});}
        }
    }
}
