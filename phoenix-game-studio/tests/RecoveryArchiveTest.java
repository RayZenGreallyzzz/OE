package com.phoenix.studio;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.zip.GZIPOutputStream;

public class RecoveryArchiveTest {
    static int n;
    static void check(boolean yes){if(!yes)throw new AssertionError("check "+(++n));n++;}
    static byte[] bytes(String s){return s.getBytes(StandardCharsets.ISO_8859_1);}
    static ByteArrayInputStream input(String s){return new ByteArrayInputStream(bytes(s));}
    static String record(String url,String http){return "WARC/1.1\r\nWARC-Type: response\r\nWARC-Target-URI: "+url+"\r\nWARC-Date: 2020-01-01T00:00:00Z\r\nContent-Type: application/http; msgtype=response\r\nContent-Length: "+bytes(http).length+"\r\n\r\n"+http+"\r\n\r\n";}
    static String http(String extra,String body){return "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: "+bytes(body).length+"\r\n"+extra+"\r\n"+body;}
    public static void main(String[] args)throws Exception{
        List<String> found=new ArrayList<>();
        RecoveryArchive.Sink sink=(url,name,mime,date,body,length)->{byte[] b=body.readAllBytes();check(b.length==length);found.add(url+"="+new String(b,StandardCharsets.ISO_8859_1));};
        String warc=record("https://example.com/a.png",http("","abc"))+record("https://example.com/private.png",http("Set-Cookie: x=y\r\n","bad"))+record("https://example.com/api/state",http("","bad"))+record("http://example.com/b.png",http("","def"));
        RecoveryArchive.Stats s=RecoveryArchive.warc(input(warc),false,sink,()->{});
        check(s.accepted==2&&s.skipped==2);check(found.contains("https://example.com/a.png=abc"));check(found.contains("http://example.com/b.png=def"));
        ByteArrayOutputStream gz=new ByteArrayOutputStream();try(GZIPOutputStream z=new GZIPOutputStream(gz)){z.write(bytes(warc));}
        check(RecoveryArchive.warc(new ByteArrayInputStream(gz.toByteArray()),true,sink,()->{}).accepted==2);
        try{RecoveryArchive.warc(input(warc.substring(0,warc.lastIndexOf("def")+1)),false,sink,()->{});throw new AssertionError("truncated accepted");}catch(EOFException e){n++;}
        String m="MIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n boundary=\"abc\"\r\nSnapshot-Content-Location: https://example.com/index.html\r\n\r\n--abc\r\nContent-Location: https://example.com/index.html\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<img src=3D\"a.png\">\r\n--abc\r\nContent-Location: a.png\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\n\r\nYWJj\r\n--abc--\r\n";
        found.clear();s=RecoveryArchive.mhtml(input(m),sink,()->{});check(s.accepted==2);check(found.contains("https://example.com/index.html=<img src=\"a.png\">"));check(found.contains("https://example.com/a.png=abc"));
        check(RecoveryLayout.relative("/maps/../a.png").startsWith("maps/resource-"));
        String path=RecoveryLayout.proposed("id","https://example.com/maps/world.json","web","x","world.json","");
        check(path.equals("editable-client/live/example.com/maps/world.json"));
        check(!RecoveryLayout.proposed("id","https://example.com/maps/world.json?v=2","web","x","world.json","").equals(path));
        Set<String> used=new HashSet<>();check(RecoveryLayout.unique(path,"a",used).equals(path));check(!RecoveryLayout.unique(path.toUpperCase(Locale.ROOT),"b",used).equalsIgnoreCase(path));
        System.out.println("Recovery archives/layout: "+n+" checks passed");
    }
}
