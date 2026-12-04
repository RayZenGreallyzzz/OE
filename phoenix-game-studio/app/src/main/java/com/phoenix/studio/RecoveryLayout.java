package com.phoenix.studio;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.*;

/** Deterministic, portable paths; never writes or executes recovered sources. */
final class RecoveryLayout {
    static String segment(String s)throws Exception{
        String out=s.replaceAll("[^a-zA-Z0-9._-]","_").replaceAll("^\\.+","").replaceAll("\\.+$","");
        if(out.isEmpty())out="resource";
        String upper=out.toUpperCase(Locale.ROOT).split("\\.")[0];
        if(upper.matches("CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]"))out="_"+out;
        if(out.length()>90)out=out.substring(0,70);
        if(!out.equals(s))out+="-"+RecoveryPolicy.hash(s.getBytes(StandardCharsets.UTF_8)).substring(0,12);
        return out;
    }
    static String relative(String path)throws Exception{
        StringBuilder b=new StringBuilder();for(String s:path.split("/")){if(s.isEmpty())continue;if(b.length()>0)b.append('/');b.append(segment(s));if(b.length()>450)throw new IllegalArgumentException("Path too long");}
        return b.length()==0?"index.html":b.toString();
    }
    static String suffix(String path,String hash){
        int slash=path.lastIndexOf('/'),dot=path.lastIndexOf('.');
        if(dot<=slash+1)return path+"-"+hash;return path.substring(0,dot)+"-"+hash+path.substring(dot);
    }
    static String proposed(String key,String original,String source,String origin,String name,String snapshot)throws Exception{
        if(original!=null&&!original.isEmpty()){
            URI u=URI.create(original);if(u.getHost()!=null){
                String path=u.getRawPath();if(path==null||path.isEmpty())path="/";
                if(path.endsWith("/"))path+="index.html";
                else if(!path.substring(path.lastIndexOf('/')+1).contains(".")&&name!=null&&name.endsWith(".html"))path+="/index.html";
                String group=source.equals("web")?"live":source.equals("wayback")?"wayback-"+segment(snapshot):segment(source)+"-"+RecoveryPolicy.hash(origin.getBytes(StandardCharsets.UTF_8)).substring(0,10);
                String result="editable-client/"+group+"/"+segment(u.getHost())+"/"+relative(path);
                if(u.getRawQuery()!=null)result=suffix(result,RecoveryPolicy.hash(u.getRawQuery().getBytes(StandardCharsets.UTF_8)).substring(0,12));
                return result;
            }
        }
        String group=segment(source)+"-"+RecoveryPolicy.hash(origin.getBytes(StandardCharsets.UTF_8)).substring(0,10);
        try{return "editable-client/"+group+"/"+relative(name==null||name.isEmpty()?"resource.bin":name);}
        catch(IllegalArgumentException e){return "editable-client/"+group+"/"+segment(RecoverySources.safeLeaf(name));}
    }
    static String unique(String proposed,String key,Set<String> used)throws Exception{
        String out=proposed;int i=0;
        while(!used.add(out.toLowerCase(Locale.ROOT)))out=suffix(proposed,RecoveryPolicy.hash((key+"#"+(++i)).getBytes(StandardCharsets.UTF_8)).substring(0,16));
        return out;
    }
}
