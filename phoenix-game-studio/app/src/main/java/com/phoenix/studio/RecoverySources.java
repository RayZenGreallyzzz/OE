package com.phoenix.studio;

import java.net.URI;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.regex.*;

/** Untrusted source descriptions only. No archive entry is used as a filesystem path. */
final class RecoverySources {
    static final String LOCAL_HOST="recovery.invalid";
    static final Pattern SNAP=Pattern.compile("^https://web\\.archive\\.org/web/(\\d{14})(?:id_)?/(https?://.+)$");
    static final Pattern DATA=Pattern.compile("(?i)data:([a-z0-9.+-]+/[a-z0-9.+-]+);base64,([A-Za-z0-9+/=\\r\\n]+)");
    static final Pattern PRIVATE=Pattern.compile("(?i)(^|/)(?:\\.git|\\.env[^/]*|\\.ssh|secrets?|credentials?|private|accounts?|sessions?|tokens?|cookies?|passwords?|keystores?)(?:/|$)|\\.(?:pem|p12|pfx|jks|key|sqlite3?|db)$");
    static final Pattern TYPES=Pattern.compile("(?i).+\\.(?:html?|css|m?js|cjs|ts|tsx|jsx|json|map|wasm|bin|dat|png|jpe?g|webp|avif|gif|svg|ico|glb|gltf|ktx2?|dds|atlas|tmx|ogg|mp3|wav|m4a|mp4|webm|woff2?|ttf|otf|txt|xml|csv|pak|pck|unity3d|bundle)$");
    static boolean entry(String name,boolean apk){
        if(name==null||name.isEmpty()||name.length()>2048||name.startsWith("/")||name.indexOf('\\')>=0||name.indexOf(':')>=0||name.chars().anyMatch(c->c<32||c==127))return false;
        for(String s:name.split("/"))if(s.equals(".")||s.equals("..")||s.isEmpty())return false;
        if(PRIVATE.matcher(name).find()||!TYPES.matcher(name).matches())return false;
        return !apk||name.startsWith("assets/")||name.startsWith("res/raw/")||name.startsWith("res/drawable");
    }
    static String mime(String name){
        String s=name.toLowerCase(Locale.ROOT);
        if(s.endsWith(".png"))return "image/png";if(s.endsWith(".webp"))return "image/webp";if(s.endsWith(".jpg")||s.endsWith(".jpeg"))return "image/jpeg";
        if(s.endsWith(".gif"))return "image/gif";if(s.endsWith(".avif"))return "image/avif";if(s.endsWith(".svg"))return "image/svg+xml";
        if(s.endsWith(".html")||s.endsWith(".htm"))return "text/html";if(s.endsWith(".css"))return "text/css";if(s.endsWith(".js")||s.endsWith(".mjs"))return "application/javascript";
        if(s.endsWith(".json")||s.endsWith(".map"))return "application/json";if(s.endsWith(".glb"))return "model/gltf-binary";if(s.endsWith(".gltf"))return "model/gltf+json";
        return "application/octet-stream";
    }
    static String safeLeaf(String name){
        String s=name.substring(name.lastIndexOf('/')+1).replaceAll("[^A-Za-z0-9._-]","_").replaceAll("^\\.+","");
        if(s.isEmpty())s="resource.bin";
        if(s.length()>100){int i=s.lastIndexOf('.');s=s.substring(0,Math.min(70,s.length()))+(i>0&&s.length()-i<=16?s.substring(i):".bin");}
        return s;
    }
    static String key(String name,String sha,String source)throws Exception{
        String id=RecoveryPolicy.hash((source+"\n"+name+"\n"+sha).getBytes(StandardCharsets.UTF_8));
        return "https://"+LOCAL_HOST+"/"+id+"/"+safeLeaf(name);
    }
    static boolean local(String u){return LOCAL_HOST.equals(URI.create(u).getHost());}
    static boolean saved(String status){return status.equals("original")||status.equals("recovered")||status.equals("derived");}
    static String snapshot(String timestamp,String original)throws Exception{
        if(!timestamp.matches("\\d{14}"))throw new IllegalArgumentException("Неверная дата снимка");
        // Validate the original address too. HTTP captures are permitted only inside HTTPS Wayback.
        String u=original.startsWith("http://")?"https://"+original.substring(7):original;
        RecoveryPolicy.url(u,null);
        if(local(u)||"web.archive.org".equals(URI.create(u).getHost())||"archive.org".equals(URI.create(u).getHost()))throw new IllegalArgumentException("Неверный исходный адрес");
        URI raw=new URI(original);
        String clean=raw.getScheme()+"://"+raw.getRawAuthority()+(raw.getRawPath()==null||raw.getRawPath().isEmpty()?"/":raw.getRawPath())+(raw.getRawQuery()==null?"":"?"+raw.getRawQuery());
        return "https://web.archive.org/web/"+timestamp+"id_/"+clean;
    }
    static String archiveUrl(String u)throws Exception{
        Matcher m=SNAP.matcher(u);if(!m.matches())throw new IllegalArgumentException("Нужен URL снимка Wayback с точной датой");
        return snapshot(m.group(1),m.group(2));
    }
    static String original(String u){Matcher m=SNAP.matcher(u);return m.matches()?m.group(2):null;}
    static String stamp(String u){Matcher m=SNAP.matcher(u);return m.matches()?m.group(1):"";}
    static String lookup(String u,String timestamp)throws Exception{
        String target=RecoveryPolicy.url(u,null);
        if(local(target)||original(target)!=null)throw new IllegalArgumentException("Введите исходный адрес игры");
        if(!timestamp.isEmpty()&&!timestamp.matches("\\d{4}(?:\\d{2}){0,5}"))throw new IllegalArgumentException("Дата: ГГГГММДД или пусто");
        return "https://archive.org/wayback/available?url="+URLEncoder.encode(target,"UTF-8")+(timestamp.isEmpty()?"":"&timestamp="+timestamp);
    }
    static List<String> archiveLinks(String text,String capture){
        String orig=original(capture);if(orig==null)return Collections.emptyList();
        // Resolve relative dependencies against the original site, never fetch live fallback.
        String base=orig.startsWith("http://")?"https://"+orig.substring(7):orig;
        Set<String> out=new LinkedHashSet<>();
        for(String u:RecoveryPolicy.links(text,base)){
            try{if(original(u)!=null)out.add(archiveUrl(u));else out.add(snapshot(stamp(capture),u));}catch(Exception ignored){}
        }
        return new ArrayList<>(out);
    }
    static String dataExtension(String mime){
        switch(mime.toLowerCase(Locale.ROOT)){
            case "image/png":return "png";case "image/jpeg":return "jpg";case "image/webp":return "webp";case "image/gif":return "gif";case "image/avif":return "avif";case "image/svg+xml":return "svg";case "audio/ogg":return "ogg";case "audio/mpeg":return "mp3";case "audio/wav":return "wav";case "font/woff":return "woff";case "font/woff2":return "woff2";case "application/json":return "json";case "application/wasm":return "wasm";case "model/gltf-binary":return "glb";case "application/octet-stream":return "bin";default:return null;
        }
    }
}
