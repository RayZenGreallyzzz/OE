package com.phoenix.studio;

import java.io.*;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.regex.*;
import java.util.zip.GZIPInputStream;

/** Parsers for explicitly supplied, public client captures. No network or code execution. */
final class RecoveryArchive {
    static final int HEADER_LIMIT=65536, MAX_RECORDS=100000, MHTML_LIMIT=32*1024*1024;
    interface Sink {void accept(String url,String name,String mime,String date,InputStream body,long length)throws Exception;}
    interface Check {void run()throws IOException;}
    static final class Stats {int accepted,skipped;}
    static final class Limited extends InputStream {
        final InputStream in;long left;
        Limited(InputStream in,long left){this.in=in;this.left=left;}
        @Override public int read()throws IOException{if(left==0)return -1;int x=in.read();if(x<0)throw new EOFException("Truncated record");left--;return x;}
        @Override public int read(byte[] b,int o,int n)throws IOException{if(n==0)return 0;if(left==0)return -1;int k=in.read(b,o,(int)Math.min(n,left));if(k<0)throw new EOFException("Truncated record");left-=k;return k;}
        void drain(Check check)throws IOException{byte[] b=new byte[65536];while(left>0){check.run();read(b,0,b.length);}}
    }
    static String line(InputStream in)throws IOException{
        ByteArrayOutputStream b=new ByteArrayOutputStream();int x;
        while((x=in.read())!=-1){if(x==10)break;if(b.size()>=HEADER_LIMIT)throw new IOException("Header line too long");b.write(x);}
        if(x<0&&b.size()==0)return null;
        byte[] a=b.toByteArray();int n=a.length;if(n>0&&a[n-1]==13)n--;
        return new String(a,0,n,StandardCharsets.ISO_8859_1);
    }
    static Map<String,String> headers(InputStream in)throws IOException{
        Map<String,String> h=new LinkedHashMap<>();int count=0;String key=null;
        while(true){String l=line(in);if(l==null)throw new EOFException("Missing headers");if(l.isEmpty())return h;
            count+=l.length()+2;if(count>HEADER_LIMIT)throw new IOException("Headers too large");
            if((l.startsWith(" ")||l.startsWith("\t"))&&key!=null){h.put(key,h.get(key)+" "+l.trim());continue;}
            int at=l.indexOf(':');if(at<=0)throw new IOException("Invalid header");
            key=l.substring(0,at).trim().toLowerCase(Locale.ROOT);String val=l.substring(at+1).trim();
            if(h.containsKey(key)){if(key.equals("content-length")||key.equals("warc-target-uri")||key.equals("content-type"))throw new IOException("Duplicate critical header");h.put(key,h.get(key)+","+val);}
            else h.put(key,val);
        }
    }
    static long length(String s)throws IOException{
        if(s==null||!s.matches("[0-9]{1,19}"))throw new IOException("Invalid record length");
        try{return Long.parseLong(s);}catch(NumberFormatException e){throw new IOException("Invalid record length");}
    }
    static boolean privateHeaders(Map<String,String> h){
        for(String k:h.keySet())if(k.equals("authorization")||k.equals("proxy-authorization")||k.equals("cookie")||k.equals("set-cookie")||k.contains("token")||k.contains("api-key"))return true;
        String c=h.getOrDefault("cache-control","").toLowerCase(Locale.ROOT);return c.contains("private")||c.contains("no-store");
    }
    static String publicUrl(String value,String base)throws Exception{
        URI u=base==null?new URI(value):new URI(base).resolve(value);
        String s=u.toString();if(s.startsWith("http://"))s="https://"+s.substring(7);
        String result=RecoveryPolicy.url(s,null);
        if(RecoverySources.local(result)||RecoverySources.original(result)!=null||RecoverySources.PRIVATE.matcher(URI.create(result).getPath()).find())throw new IllegalArgumentException("Not a public resource");
        // Keep original HTTP provenance for archive-only data, while validating through HTTPS policy.
        return "http".equals(u.getScheme())?"http://"+result.substring(8):result;
    }
    static String media(String s){return s==null?"application/octet-stream":s.split(";",2)[0].trim().toLowerCase(Locale.ROOT);}
    static String name(String u,String mime){
        String path=URI.create(u).getPath();String leaf=path.endsWith("/")?"index.html":RecoverySources.safeLeaf(path);
        if(mime.equals("text/html")&&!leaf.contains("."))leaf+=".html";
        return RecoverySources.entry(leaf,false)?leaf:null;
    }
    static boolean staticAsset(String u,String mime,String name){
        if(name==null)return false;
        if(mime.equals("text/html"))return true;
        String path=URI.create(u).getPath().toLowerCase(Locale.ROOT);
        return RecoverySources.entry(path.replaceFirst("^/",""),false)&&(!mime.contains("json")||path.matches(".+\\.(json|map|gltf)$"));
    }
    static Stats warc(InputStream raw,boolean gz,Sink sink,Check check)throws Exception{
        Stats stats=new Stats();
        try(InputStream in=new BufferedInputStream(gz?new GZIPInputStream(raw,65536):raw,65536)){
            for(int records=0;;records++){
                check.run();String first;do{first=line(in);}while("".equals(first));
                if(first==null)return stats;if(records>=MAX_RECORDS)throw new IOException("WARC record limit");
                if(!first.equals("WARC/1.0")&&!first.equals("WARC/1.1"))throw new IOException("Invalid WARC version");
                Map<String,String> w=headers(in);Limited record=new Limited(in,length(w.get("content-length")));
                if(!"response".equals(w.get("warc-type"))||!w.getOrDefault("content-type","").toLowerCase(Locale.ROOT).startsWith("application/http")||w.containsKey("warc-truncated")){
                    stats.skipped++;record.drain(check);continue;
                }
                String target=w.get("warc-target-uri"),url=null;
                try{if(target!=null)url=publicUrl(target,null);}catch(Exception ignored){}
                if(url==null){stats.skipped++;record.drain(check);continue;}
                String status=line(record);Map<String,String> http=headers(record);String mime=media(http.get("content-type")),name=name(url,mime);
                boolean ok=status!=null&&status.matches("HTTP/1\\.[01] 200(?: .*|$)")&&!privateHeaders(http)&&!http.containsKey("transfer-encoding")&&"identity".equalsIgnoreCase(http.getOrDefault("content-encoding","identity"))&&staticAsset(url,mime,name);
                if(http.containsKey("content-length")&&length(http.get("content-length"))!=record.left)ok=false;
                if(ok){sink.accept(url,name,mime,w.getOrDefault("warc-date",""),record,record.left);stats.accepted++;}
                else stats.skipped++;
                record.drain(check);
            }
        }
    }
    static byte[] small(InputStream in,int limit,Check check)throws IOException{
        ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[65536];int n;
        while((n=in.read(b))!=-1){check.run();if(n>limit-out.size())throw new IOException("MHTML exceeds 32 MiB analysis limit");out.write(b,0,n);}
        return out.toByteArray();
    }
    static byte[] decode(String s,String encoding)throws IOException{
        try{
            if(encoding.equals("base64"))return Base64.getDecoder().decode(s.replaceAll("[\\r\\n\\t ]",""));
            if(encoding.equals("quoted-printable")){
                ByteArrayOutputStream b=new ByteArrayOutputStream();
                for(int i=0;i<s.length();i++){
                    char c=s.charAt(i);if(c!='='){b.write((byte)c);continue;}
                    if(i+1<s.length()&&s.charAt(i+1)=='\n'){i++;continue;}
                    if(i+2<s.length()&&s.charAt(i+1)=='\r'&&s.charAt(i+2)=='\n'){i+=2;continue;}
                    if(i+2>=s.length())throw new IOException("Invalid quoted-printable");
                    int a=Character.digit(s.charAt(i+1),16),d=Character.digit(s.charAt(i+2),16);
                    if(a<0||d<0)throw new IOException("Invalid quoted-printable");b.write(a*16+d);i+=2;
                }return b.toByteArray();
            }
            if(encoding.equals("7bit")||encoding.equals("8bit")||encoding.equals("binary"))return s.getBytes(StandardCharsets.ISO_8859_1);
        }catch(IllegalArgumentException ex){throw new IOException("Invalid MIME encoding");}
        throw new IOException("Unsupported MIME transfer encoding");
    }
    static Stats mhtml(InputStream in,Sink sink,Check check)throws Exception{
        byte[] raw=small(in,MHTML_LIMIT,check);
        ByteArrayInputStream head=new ByteArrayInputStream(raw);Map<String,String> outer=headers(head);
        String type=outer.getOrDefault("content-type","");
        if(!type.toLowerCase(Locale.ROOT).startsWith("multipart/related"))throw new IOException("Expected multipart/related MHTML");
        Matcher b=Pattern.compile("(?i)(?:^|;)\\s*boundary\\s*=\\s*(?:\"([^\"\\r\\n]+)\"|([^;\\s]+))").matcher(type);
        if(!b.find())throw new IOException("MHTML boundary missing");String boundary=b.group(1)!=null?b.group(1):b.group(2);
        if(boundary.isEmpty()||boundary.length()>200)throw new IOException("Invalid MHTML boundary");
        String rest=new String(raw,raw.length-head.available(),head.available(),StandardCharsets.ISO_8859_1);
        Matcher parts=Pattern.compile("(?m)^--"+Pattern.quote(boundary)+"(--)?[ \\t]*(?:\\r?\\n|$)").matcher(rest);
        Stats stats=new Stats();String base=outer.get("snapshot-content-location");if(base==null)base=outer.get("content-location");
        int start=-1,records=0;boolean end=false;
        while(parts.find()){
            check.run();
            if(start>=0){
                if(++records>MAX_RECORDS)throw new IOException("MHTML part limit");
                String part=rest.substring(start,parts.start());if(part.endsWith("\r\n"))part=part.substring(0,part.length()-2);else if(part.endsWith("\n"))part=part.substring(0,part.length()-1);
                byte[] bytes=part.getBytes(StandardCharsets.ISO_8859_1);ByteArrayInputStream bin=new ByteArrayInputStream(bytes);
                Map<String,String> h=headers(bin);String location=h.get("content-location"),url=null;
                try{if(location!=null)url=publicUrl(location,base);}catch(Exception ignored){}
                String mime=media(h.get("content-type")),name=url==null?null:name(url,mime);
                if(url==null||privateHeaders(h)||!staticAsset(url,mime,name)){stats.skipped++;}
                else{
                    byte[] data;try{data=decode(new String(bytes,bytes.length-bin.available(),bin.available(),StandardCharsets.ISO_8859_1),h.getOrDefault("content-transfer-encoding","7bit").toLowerCase(Locale.ROOT));}catch(IOException e){stats.skipped++;data=null;}
                    if(data!=null){if(base==null&&mime.equals("text/html"))base=url;sink.accept(url,name,mime,outer.getOrDefault("date",""),new ByteArrayInputStream(data),data.length);stats.accepted++;}
                }
            }
            if(parts.group(1)!=null){end=true;break;}start=parts.end();
        }
        if(!end)throw new IOException("MHTML closing boundary missing");return stats;
    }
}
