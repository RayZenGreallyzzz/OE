package com.phoenix.studio;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import java.util.regex.*;

/** Pure Java URL/path policy shared by the native recovery screen and its tests. */
final class RecoveryPolicy {
    static final int MAX_LINKS=10000;
    static final Pattern SECRET=Pattern.compile("(^|[-_])(token|auth|authorization|session|secret|password|credential|signature|sig|key|code)([-_]|$)",Pattern.CASE_INSENSITIVE);
    static final Pattern ACCOUNT=Pattern.compile("(^|/)(api|auth|login|logout|account|admin)(/|$)",Pattern.CASE_INSENSITIVE);
    static final String EXT="(?:html?|css|m?js|json|map|wasm|bin|dat|png|jpe?g|webp|avif|gif|svg|ico|glb|gltf|ktx2?|dds|atlas|tmx|tsx|ogg|mp3|wav|m4a|mp4|webm|woff2?|ttf|otf)";
    static final Pattern SRC=Pattern.compile("(?i)\\b(?:src|poster)\\s*=\\s*([\"'])([^\"'<>]{1,2048})\\1");
    static final Pattern QUOTED=Pattern.compile("(?i)[\"']([^\"'<>\\s]{1,2048}\\."+EXT+"(?:\\?[^\"'<>\\s]*)?)[\"']");
    static final Pattern CSS=Pattern.compile("(?i)url\\(\\s*[\"']?([^\"')\\s]{1,2048})|@import\\s+[\"']([^\"']{1,2048})[\"']");
    static final Pattern MAP=Pattern.compile("sourceMappingURL\\s*=\\s*([^\\s*]{1,2048})");
    static String url(String s,String base) throws Exception {
        if(s==null||s.length()>4096||s.indexOf('\\')>=0||s.chars().anyMatch(c->c<32||c==127))throw new IllegalArgumentException("Некорректный URL");
        String trimmed=s.trim();
        if(trimmed.startsWith("https://web.archive.org/web/"))return RecoverySources.archiveUrl(trimmed);
        URI u=base==null?new URI(trimmed):new URI(base).resolve(trimmed);
        if("web.archive.org".equalsIgnoreCase(u.getHost())&&u.getRawPath()!=null&&u.getRawPath().startsWith("/web/"))return RecoverySources.archiveUrl(u.toString());
        if(!"https".equalsIgnoreCase(u.getScheme())||u.getHost()==null||u.getRawUserInfo()!=null||(u.getPort()!=-1&&u.getPort()!=443))throw new IllegalArgumentException("Только публичный HTTPS без логина и нестандартных портов");
        String host=u.getHost().toLowerCase(Locale.ROOT);
        if(!host.matches("[a-z0-9-]+(?:\\.[a-z0-9-]+)+")||host.matches("[0-9.]+")||host.endsWith(".local")||host.endsWith(".internal")||host.endsWith(".localhost"))throw new IllegalArgumentException("Требуется публичное доменное имя");
        String path=u.getRawPath();if(path==null||path.isEmpty())path="/";
        String decoded=URLDecoder.decode(path,"UTF-8");
        if(ACCOUNT.matcher(decoded).find()||decoded.indexOf('\\')>=0||decoded.chars().anyMatch(c->c<32||c==127))throw new IllegalArgumentException("API/аккаунты исключены");
        String q=u.getRawQuery();
        if(q!=null)for(String part:q.split("&")){String k=URLDecoder.decode(part.split("=",2)[0],"UTF-8");if(SECRET.matcher(k).find()||k.toLowerCase(Locale.ROOT).startsWith("x-amz-"))throw new IllegalArgumentException("URL с ключами/токенами исключены");}
        return new URI("https://"+host+path+(q==null?"":"?"+q)).normalize().toASCIIString();
    }
    static String host(String u){return URI.create(u).getHost();}
    static boolean publicIp(InetAddress a){
        if(a.isAnyLocalAddress()||a.isLoopbackAddress()||a.isLinkLocalAddress()||a.isSiteLocalAddress()||a.isMulticastAddress())return false;
        byte[] b=a.getAddress();int x=b[0]&255,y=b[1]&255,z=b[2]&255;
        if(b.length==4)return x!=0&&x!=10&&x!=127&&x<224&&!(x==100&&y>=64&&y<=127)&&!(x==169&&y==254)&&!(x==172&&y>=16&&y<=31)&&!(x==192&&(y==168||y==0||y==2||y==88))&&!(x==198&&(y==18||y==19||y==51&&z==100))&&!(x==203&&y==0&&z==113);
        if(b.length!=16||(x&224)!=32)return false;
        // Exclude special-use, documentation, transition and non-global IPv6.
        return !(x==32&&y==1&&(z<2||z==13&&(b[3]&255)==184))&&!(x==32&&y==2)&&!(x==63&&(y&240)==240);
    }
    static int kind(String u,String mime){
        String path=URI.create(u).getPath().toLowerCase(Locale.ROOT),m=mime==null?"":mime.toLowerCase(Locale.ROOT);
        if(m.startsWith("image/")||path.matches(".*\\.(png|jpe?g|webp|gif|avif|svg|ico|ktx2?|dds)$"))return 1;
        if(path.matches(".*\\.(glb|gltf)$")||m.startsWith("model/"))return 4;
        if(path.matches(".*\\.(json|tmx|tsx|atlas|map)$")||m.contains("json"))return 3;
        if(path.matches(".*\\.(html?|css|m?js|wasm)$")||m.contains("html")||m.contains("javascript")||m.contains("css"))return 2;
        if(m.startsWith("audio/")||m.startsWith("video/")||path.matches(".*\\.(ogg|mp3|wav|m4a|mp4|webm)$"))return 5;
        return 6;
    }
    static boolean matches(int filter,String url,String mime,String status){
        if(filter<=0)return true;if(filter==7)return "missing".equals(status)||"paused".equals(status);if(filter==8)return "original".equals(status);return kind(url,mime)==filter;
    }
    static long rangeRemaining(String range,long offset,long length){
        if(range==null||offset<=0)return -1;
        Matcher m=Pattern.compile("bytes (\\d+)-(\\d+)/(\\d+)").matcher(range);
        try{if(!m.matches())return -1;long start=Long.parseLong(m.group(1)),end=Long.parseLong(m.group(2)),total=Long.parseLong(m.group(3));if(start!=offset||total<=offset||end!=total-1)return -1;long rem=total-offset;return length<0||length==rem?rem:-1;}catch(NumberFormatException e){return -1;}
    }
    static String hash(byte[] b)throws Exception{byte[] d=MessageDigest.getInstance("SHA-256").digest(b);return hex(d);}
    static String hex(byte[] d){StringBuilder s=new StringBuilder();for(byte b:d)s.append(Character.forDigit((b>>>4)&15,16)).append(Character.forDigit(b&15,16));return s.toString();}
    static String path(String u)throws Exception{
        URI uri=URI.create(u);String raw=uri.getRawPath();String leaf=raw.endsWith("/")?"index.html":raw.substring(raw.lastIndexOf('/')+1);
        leaf=leaf.replaceAll("[^a-zA-Z0-9._-]","_").replaceAll("^\\.+","");
        if(leaf.isEmpty())leaf="resource";
        int i=leaf.lastIndexOf('.');String ext=i>0&&leaf.length()-i<=16?leaf.substring(i):"",stem=ext.isEmpty()?leaf:leaf.substring(0,i);
        return "originals/"+uri.getHost()+"/"+stem.substring(0,Math.min(70,stem.length()))+"-"+hash(u.getBytes(StandardCharsets.UTF_8)).substring(0,24)+ext;
    }
    static List<String> links(String text,String base){
        Set<String> result=new LinkedHashSet<>();
        for(Pattern pattern:new Pattern[]{SRC,QUOTED,CSS,MAP}){
            Matcher m=pattern.matcher(text);while(m.find()&&result.size()<MAX_LINKS){
                String s=pattern==SRC?m.group(2):m.group(1);
                if(s==null&&pattern==CSS)s=m.group(2);
                if(s==null||s.startsWith("#")||s.startsWith("data:")||s.startsWith("blob:"))continue;
                try{String u=url(s.replace("&amp;","&"),base);if(!u.equals(base))result.add(u);}catch(Exception ignored){}
            }
        }
        return new ArrayList<>(result);
    }
}
