package com.phoenix.studio;
import java.net.InetAddress;
import java.util.List;
public class RecoveryPolicyTest {
    static int n=0;
    static void check(boolean b){n++;if(!b)throw new AssertionError("check "+n);}
    static void rejected(String u){try{RecoveryPolicy.url(u,null);throw new AssertionError("accepted "+u);}catch(AssertionError e){throw e;}catch(Exception e){n++;}}
    public static void main(String[] args)throws Exception{
        String base="https://game.example.com/maps/index.html";
        check(RecoveryPolicy.url("../game.js",base).equals("https://game.example.com/game.js"));
        check(RecoveryPolicy.url("HTTPS://Example.COM:443/a#x",null).equals("https://example.com/a"));
        for(String u:new String[]{"http://example.com","file:///tmp/a","https://u:p@example.com/","https://127.0.0.1/","https://example.com:8080","https://localhost","https://a.local/","https://a.com/api/private","https://a.com/%61uth/x","https://a.com/?access_token=x","https://a.com/?%73ig=x","https://a.com/?X-Amz-Signature=x","https://a.com/a\\b"})rejected(u);
        for(String ip:new String[]{"127.0.0.1","10.0.0.1","100.64.0.1","169.254.1.1","192.168.1.1","172.16.0.1","198.18.1.1","224.1.1.1","::1","fc00::1","fe80::1","2001:db8::1","2002::1"})check(!RecoveryPolicy.publicIp(InetAddress.getByName(ip)));
        for(String ip:new String[]{"8.8.8.8","1.1.1.1","2606:4700:4700::1111"})check(RecoveryPolicy.publicIp(InetAddress.getByName(ip)));
        List<String> links=RecoveryPolicy.links("<script src='../game.js'></script><img src='https://cdn.example.com/a.png'><script src='/api/x'></script> const m='map.json'; /*# sourceMappingURL=b.js.map */ .x{background:url('a.webp')} ",base);
        for(String u:new String[]{"https://game.example.com/game.js","https://cdn.example.com/a.png","https://game.example.com/maps/map.json","https://game.example.com/maps/b.js.map","https://game.example.com/maps/a.webp"})check(links.contains(u));
        check(!links.contains("https://game.example.com/api/x"));
        check(!RecoveryPolicy.path("https://example.com/a.png?v=1").equals(RecoveryPolicy.path("https://example.com/a.png?v=2")));
        check(RecoveryPolicy.path("https://example.com/%2e%2e").startsWith("originals/example.com/"));
        check(RecoveryPolicy.hash("abc".getBytes(java.nio.charset.StandardCharsets.UTF_8)).equals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        check(RecoveryPolicy.rangeRemaining("bytes 3-5/6",3,3)==3);
        check(RecoveryPolicy.rangeRemaining("bytes 3-5/6",3,-1)==3);
        check(RecoveryPolicy.rangeRemaining("bytes 3-4/6",3,2)==-1);
        check(RecoveryPolicy.rangeRemaining("bytes 2-5/6",3,4)==-1);
        check(RecoveryPolicy.rangeRemaining("bytes 3-5/6",3,4)==-1);
        check(RecoveryPolicy.rangeRemaining("bytes 3-9223372036854775807/9223372036854775807",3,-1)==-1);
        check(RecoveryPolicy.rangeRemaining(null,3,3)==-1);
        check(RecoveryPolicy.kind("https://example.com/a.PNG?v=1","")==1);
        check(RecoveryPolicy.kind("https://example.com/a","text/html")==2);
        check(RecoveryPolicy.kind("https://example.com/world.json","application/json")==3);
        check(RecoveryPolicy.kind("https://example.com/mesh.gltf","application/json")==4);
        check(RecoveryPolicy.kind("https://example.com/a.mp3","")==5);
        check(RecoveryPolicy.kind("https://example.com/a.bin","")==6);
        check(RecoveryPolicy.matches(7,"https://example.com/a","", "missing"));
        check(!RecoveryPolicy.matches(7,"https://example.com/a","", "original"));
        check(RecoveryPolicy.matches(8,"https://example.com/a","", "original"));
        check(RecoverySources.entry("assets/hero.glb",true));
        check(!RecoverySources.entry("classes.dex",true));
        check(!RecoverySources.entry("assets/../hero.png",true));
        check(!RecoverySources.entry(".env",false));
        check(!RecoverySources.entry("assets/private/key.json",false));
        check(!RecoverySources.entry("assets/game.p12",false));
        String capture=RecoverySources.snapshot("20200102030405","https://example.com/game/index.html");
        check(RecoveryPolicy.url(capture,null).equals(capture));
        check(RecoverySources.original(capture).equals("https://example.com/game/index.html"));
        check(RecoverySources.archiveLinks("<img src='hero.png'>",capture).contains("https://web.archive.org/web/20200102030405id_/https://example.com/game/hero.png"));
        check(RecoverySources.key("a.png","one","zip").equals(RecoverySources.key("a.png","one","zip")));
        check(!RecoverySources.key("a.png","one","zip").equals(RecoverySources.key("a.png","two","zip")));
        check(RecoverySources.dataExtension("image/png").equals("png"));
        check(RecoverySources.dataExtension("text/html")==null);
        check(RecoverySources.saved("derived")&&!RecoverySources.saved("missing"));
        System.out.println("Recovery policy: "+n+" checks passed");
    }
}
