#!/usr/bin/env python3
"""Phoenix Recovery 0.1: authorized public client-file recovery, disk-first."""
import argparse
import concurrent.futures
import datetime
import hashlib
import http.client
import ipaddress
import json
import os
import re
import shutil
import socket
import ssl
import threading
import urllib.parse as U
import zipfile
from html.parser import HTMLParser
from pathlib import Path

CHUNK=256*1024
SCAN_MAX=32*1024*1024
GIB=1024**3
EXT=r'(?:html?|css|m?js|json|map|wasm|bin|dat|png|jpe?g|webp|avif|gif|svg|ico|glb|gltf|ktx2?|dds|atlas|tmx|tsx|ogg|mp3|wav|m4a|mp4|webm|woff2?|ttf|otf)'
SECRET=re.compile(r'(^|[-_])(token|auth|authorization|session|secret|password|credential|signature|sig|key|code)([-_]|$)',re.I)
STOP=threading.Event()

def utc():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()

def canonical(value, base=None):
    if not isinstance(value,str) or len(value)>4096 or any(ord(c)<32 or ord(c)==127 for c in value):
        raise ValueError('Invalid URL')
    u=U.urlsplit(U.urljoin(base,value) if base else value)
    if u.scheme not in ('http','https') or not u.hostname or u.username is not None or u.password is not None:
        raise ValueError('Only public HTTP(S) URLs without credentials')
    host=u.hostname.encode('idna').decode('ascii').lower().rstrip('.')
    port=u.port
    if port not in (None,443 if u.scheme=='https' else 80):
        raise ValueError('Only standard HTTP(S) ports')
    if any(SECRET.search(k) or k.lower().startswith('x-amz-') for k,_ in U.parse_qsl(u.query,keep_blank_values=True)):
        raise ValueError('Credential-like query excluded')
    if re.search(r'(^|/)(api|auth|login|logout|account|admin)(/|$)',U.unquote(u.path),re.I):
        raise ValueError('Account/API routes excluded')
    netloc='['+host+']' if ':' in host else host
    return U.urlunsplit((u.scheme,netloc,U.quote(u.path or '/',safe="/%:@!$&'()*+,;=-._~"),u.query,''))

def host_of(url):
    return U.urlsplit(url).hostname

def public_ips(host,port):
    rows=socket.getaddrinfo(host,port,type=socket.SOCK_STREAM)
    ips=list(dict.fromkeys(row[4][0] for row in rows))
    if not ips: raise OSError('DNS returned no addresses')
    for address in ips:
        ip=ipaddress.ip_address(address)
        if not ip.is_global or ip.is_multicast or ip.is_reserved or ip.is_unspecified or getattr(ip,'ipv4_mapped',None):
            raise ValueError('Non-public network address excluded')
    return ips

def request(url,headers,allowed):
    """DNS checked, socket pinned to validated IP; no proxy/cookies/auth."""
    ctx=ssl.create_default_context()
    for _ in range(6):
        if STOP.is_set(): raise InterruptedError('Paused')
        u=U.urlsplit(url)
        if u.hostname not in allowed: raise ValueError('External host requires --allow-host')
        port=443 if u.scheme=='https' else 80
        ips=public_ips(u.hostname,port)
        sock=None
        for ip in ips:
            try:
                sock=socket.create_connection((ip,port),timeout=20)
                break
            except OSError: pass
        if sock is None: raise OSError('Connection failed')
        conn=http.client.HTTPConnection(u.hostname,port,timeout=20)
        try:
            if u.scheme=='https': sock=ctx.wrap_socket(sock,server_hostname=u.hostname)
            conn.sock=sock
            conn.request('GET',U.urlunsplit(('','',u.path,u.query,'')),headers={'User-Agent':'Phoenix-Recovery/0.1','Accept-Encoding':'identity',**headers})
            res=conn.getresponse()
            if res.status not in (301,302,303,307,308): return conn,res,url
            location=res.getheader('Location')
            if not location: raise OSError('Redirect missing location')
            target=canonical(location,url)
            if u.scheme=='https' and U.urlsplit(target).scheme!='https': raise ValueError('HTTPS downgrade excluded')
            url=target
        except BaseException:
            conn.close()
            sock.close()
            raise
        conn.close()
    raise OSError('Redirect limit')

def safe_segment(s):
    out=re.sub(r'[^A-Za-z0-9._-]','_',s)[:100].strip('.')
    if not out or out.upper().split('.')[0] in ('CON','PRN','AUX','NUL',*(f'COM{i}' for i in range(1,10)),*(f'LPT{i}' for i in range(1,10))):
        out='resource_'+out
    if out!=s: out+='~'+hashlib.sha256(s.encode()).hexdigest()[:10]
    return out

def location(url):
    u=U.urlsplit(url); parts=[safe_segment(x) for x in u.path.split('/') if x]
    if not parts or u.path.endswith('/'): parts.append('index.html')
    leaf=Path(parts.pop()); suffix=leaf.suffix[:20]; name=leaf.stem[:75]+'~'+hashlib.sha256(url.encode()).hexdigest()[:20]+suffix
    return Path('originals',safe_segment(u.hostname),*parts,name)

def sha(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        while b:=f.read(CHUNK): h.update(b)
    return h.hexdigest()

def write_json(path,obj):
    tmp=path.with_name(path.name+'.tmp')
    with tmp.open('w',encoding='utf-8') as f:
        json.dump(obj,f,ensure_ascii=False,indent=2);f.flush();os.fsync(f.fileno())
    os.replace(tmp,path)

class Links(HTMLParser):
    def __init__(self): super().__init__(convert_charrefs=True);self.links=[];self.base=None
    def handle_starttag(self,tag,attrs):
        a=dict(attrs)
        if tag=='base' and self.base is None: self.base=a.get('href')
        if tag in ('script','img','audio','video','source','track','embed','input'):
            if a.get('src'): self.links.append(a['src'])
        if tag=='video' and a.get('poster'): self.links.append(a['poster'])
        if tag in ('img','source') and a.get('srcset') and not a['srcset'].lstrip().startswith('data:'):
            self.links.extend(x.strip().split()[0] for x in a['srcset'].split(',') if x.strip())
        if tag=='link' and set((a.get('rel') or '').lower().split()) & {'stylesheet','icon','manifest','preload','modulepreload','apple-touch-icon'} and a.get('href'):
            self.links.append(a['href'])

def discover(path,url,mime):
    if path.stat().st_size>SCAN_MAX: return [],'Text analysis skipped: file exceeds 32 MiB; original retained'
    ext=U.urlsplit(url).path.lower().rsplit('.',1)[-1]
    if not ('html' in mime or 'javascript' in mime or 'css' in mime or 'json' in mime or ext in ('html','htm','js','mjs','css','json','map','gltf')):
        return [],None
    text=path.read_text(encoding='utf-8',errors='replace')
    values=[];base=url
    if 'html' in mime or ext in ('html','htm'):
        parser=Links()
        try: parser.feed(text);values.extend(parser.links)
        except Exception: pass
        if parser.base:
            try: base=canonical(parser.base,url)
            except ValueError: pass
    values.extend(re.findall(r'url\(\s*["\']?([^)"\'\s]+)',text,re.I))
    values.extend(re.findall(r'@import\s+["\']([^"\']+)["\']',text,re.I))
    values.extend(re.findall(r'["\']([^"\'\r\n<>\s]{1,2048}\.'+EXT+r'(?:\?[^"\'\s<>]*)?)["\']',text,re.I))
    values.extend(re.findall(r'sourceMappingURL\s*=\s*([^\s*]+)',text))
    result=[]
    for v in values:
        if v.startswith(('data:','blob:','#','javascript:')): continue
        try: target=canonical(v,base)
        except (ValueError,UnicodeError): continue
        if target not in result: result.append(target)
        if len(result)>=20000: return result,'Dependency analysis capped at 20000 links for this file'
    return result,None

class Budget:
    def __init__(self,root,limit):
        self.root=root;self.limit=limit;self.lock=threading.Lock()
        self.used=sum(p.stat().st_size for p in (root/'originals').rglob('*') if p.is_file() and not p.name.endswith('.resume.json'))
    def add(self,n):
        with self.lock:
            if self.limit and self.used+n>self.limit: raise OSError('Project byte limit; increase --limit-gib or select fewer files')
            if shutil.disk_usage(self.root).free<n+32*1024**2: raise OSError('Insufficient free disk space')
            self.used+=n
    def subtract(self,n):
        with self.lock: self.used=max(0,self.used-n)

def fetch_one(root,url,allowed,budget,transport=request):
    record={'url':url,'date':utc(),'status':'missing'}
    if host_of(url) not in allowed:
        record.update(status='external',error='Add --allow-host to authorize this host')
        return record
    dest=root/location(url)
    part=dest.with_name(dest.name+'.part');meta=dest.with_name(dest.name+'.resume.json')
    conn=None
    try:
        if not dest.resolve().is_relative_to(root.resolve()) or not part.resolve().is_relative_to(root.resolve()) or not meta.resolve().is_relative_to(root.resolve()):
            raise ValueError('Unsafe output path')
        dest.parent.mkdir(parents=True,exist_ok=True)
        n=part.stat().st_size if part.exists() else 0
        old={}
        if n and meta.exists():
            try: old=json.loads(meta.read_text(encoding='utf-8'))
            except (OSError,ValueError): pass
        etag=old.get('etag','')
        resume=bool(n and old.get('url')==url and isinstance(etag,str) and etag.startswith('"') and etag.endswith('"'))
        headers={'Range':f'bytes={n}-','If-Range':etag} if resume else {}
        conn,res,final=transport(url,headers,allowed)
        record.update(http=res.status,final_url=final,mime=(res.getheader('Content-Type') or 'application/octet-stream').split(';')[0].strip().lower())
        if res.status==416 and resume:
            conn.close();conn,res,final=transport(url,{},allowed)
            record.update(http=res.status,final_url=final,mime=(res.getheader('Content-Type') or 'application/octet-stream').split(';')[0].strip().lower())
        if res.status not in (200,206):
            record['error']='HTTP '+str(res.status);return record
        if res.getheader('Content-Encoding','identity').lower() not in ('','identity'):
            raise OSError('Unexpected content encoding')
        expected=res.getheader('Content-Length')
        expected=int(expected) if expected is not None else None
        if expected is not None and expected<0: raise OSError('Invalid content length')
        if res.status==206:
            m=re.fullmatch(r'bytes (\d+)-(\d+)/(\d+)',res.getheader('Content-Range',''))
            if not resume or not m or int(m[1])!=n or int(m[2])+1!=int(m[3]) or int(m[2])<n or res.getheader('ETag')!=etag:
                raise OSError('Invalid partial response; remove .part to restart')
            length=int(m[3])-n
            if expected is not None and expected!=length: raise OSError('Partial size mismatch')
            expected=length
        else:
            if n: part.unlink();budget.subtract(n)
            n=0
        write_json(meta,{'url':url,'etag':res.getheader('ETag') or ''})
        received=0
        with part.open('ab' if n else 'wb') as f:
            while True:
                if STOP.is_set(): raise InterruptedError('Paused; rerun same command')
                block=res.read(CHUNK)
                if not block: break
                if expected is not None and received+len(block)>expected: raise OSError('Response longer than declared')
                budget.add(len(block))
                try: f.write(block)
                except BaseException: budget.subtract(len(block));raise
                received+=len(block)
            f.flush();os.fsync(f.fileno())
        if expected is not None and received!=expected: raise OSError('Incomplete response; rerun to resume')
        digest=sha(part);size=part.stat().st_size
        replaced=dest.stat().st_size if dest.exists() else 0
        os.replace(part,dest);budget.subtract(replaced);meta.unlink(missing_ok=True)
        record.update(status='original',path=dest.relative_to(root).as_posix(),size=size,sha256=digest)
        record['links'],note=discover(dest,final,record['mime'])
        if note: record['note']=note
        return record
    except Exception as e:
        # Avoid echoing arbitrary response content, credentials, or redirect query strings.
        record['error']=str(e)[:240] if isinstance(e,(ValueError,InterruptedError)) or type(e) is OSError else type(e).__name__
        return record
    finally:
        if conn: conn.close()

def recover(root,seeds,allowed,limit=10*GIB,workers=2,depth=3,max_files=100000,transport=request):
    root=Path(root).resolve();root.mkdir(parents=True,exist_ok=True)
    (root/'originals').mkdir(exist_ok=True)
    report=root/'recovery-report.json';old={}
    if report.exists(): old=json.loads(report.read_text(encoding='utf-8'))
    records={r['url']:r for r in old.get('files',[]) if isinstance(r,dict) and 'url' in r}
    queue={canonical(u):0 for u in seeds};done=set();budget=Budget(root,limit)
    def save():
        write_json(report,{'format':'phoenix-recovery-1','updated':utc(),'seeds':seeds,'allowed_hosts':sorted(allowed),'files':list(records.values()),'pending':len(queue),'disk_bytes':budget.used})
    def work(u):
        r=records.get(u)
        if r and r.get('status')=='original':
            p=root/location(u)
            if p.is_file() and p.resolve().is_relative_to(root) and p.stat().st_size==r.get('size') and sha(p)==r.get('sha256'):
                return r
        return fetch_one(root,u,allowed,budget,transport)
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        try:
            while queue and len(done)<max_files and not STOP.is_set():
                batch=list(queue)[:min(workers,max_files-len(done))]
                levels={u:queue.pop(u) for u in batch}
                futures={pool.submit(work,u):u for u in batch}
                for f in concurrent.futures.as_completed(futures):
                    u=futures[f];r=f.result();records[u]=r;done.add(u)
                    if levels[u]<depth:
                        for link in r.get('links',[]):
                            if link not in done and link not in levels and len(done)+len(queue)<max_files:
                                queue.setdefault(link,levels[u]+1)
                    print(r['status'],u,flush=True);save()
        except KeyboardInterrupt:
            STOP.set()
            for f,u in futures.items():
                if f.cancel(): continue
                records[u]=f.result()
            save()
    save()
    return records

def export_zip(root,out):
    root=Path(root).resolve();out=Path(out).resolve()
    if out.exists() or out.is_relative_to(root): raise ValueError('Choose new ZIP outside project directory')
    report=root/'recovery-report.json'
    records=json.loads(report.read_text(encoding='utf-8'))['files']
    files=[]
    for r in records:
        if r.get('status')!='original': continue
        p=root/location(r['url'])
        if not p.resolve().is_relative_to(root) or not p.is_file() or sha(p)!=r['sha256']:
            raise OSError('File missing or modified: '+str(p.name))
        files.append(p)
    if shutil.disk_usage(out.parent).free<sum(p.stat().st_size for p in files)+32*1024**2:
        raise OSError('Insufficient disk for ZIP copy')
    temp=out.with_name(out.name+'.partial')
    try:
        with zipfile.ZipFile(temp,'w',compression=zipfile.ZIP_STORED,allowZip64=True) as z:
            for p in files:
                info=zipfile.ZipInfo.from_file(p,p.relative_to(root).as_posix())
                with p.open('rb') as src,z.open(info,'w',force_zip64=True) as dst: shutil.copyfileobj(src,dst,CHUNK)
            z.write(report,'recovery-report.json')
            z.writestr('README.txt','Phoenix Recovery: original public client bytes. Consult recovery-report.json for URL/path mapping and missing dependencies. Not a runnable reconstructed game. No server/database recovery. Review before redistribution.')
        os.replace(temp,out)
    finally: temp.unlink(missing_ok=True)

def main():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument('urls',nargs='*',help='Entry page and/or known public resource URLs')
    a.add_argument('--dir',required=True,help='Dedicated recovery folder on disk')
    a.add_argument('--allow-host',action='append',default=[],help='Explicitly authorize an additional public CDN hostname')
    a.add_argument('--limit-gib',type=float,default=10,help='Disk budget in GiB; 0 disables total limit')
    a.add_argument('--workers',type=int,choices=range(1,9),default=2)
    a.add_argument('--depth',type=int,choices=range(0,13),default=3)
    a.add_argument('--max-files',type=int,default=100000)
    a.add_argument('--zip',help='Create ZIP64 archive outside working folder')
    a.add_argument('--confirm-owned',action='store_true',help='Confirm permission to recover these files')
    args=a.parse_args()
    if not args.confirm_owned: a.error('Confirm that you own/have permission with --confirm-owned')
    if not 0<=args.limit_gib<=100000 or args.max_files<1: a.error('Invalid limits')
    root=Path(args.dir).resolve();root.mkdir(parents=True,exist_ok=True)
    seeds=[canonical(u) for u in args.urls]
    if not seeds and not args.zip: a.error('Supply at least one URL')
    allowed={host_of(u) for u in seeds}
    allowed.update(host_of(canonical('https://'+h+'/')) for h in args.allow_host)
    lock=root/'.recovery.lock'
    try: fd=os.open(lock,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
    except FileExistsError: a.error('Workspace locked; if previous process crashed, remove .recovery.lock only after confirming it is stopped')
    try:
        os.write(fd,str(os.getpid()).encode());os.close(fd)
        if seeds: recover(root,seeds,allowed,int(args.limit_gib*GIB),args.workers,args.depth,args.max_files)
        if args.zip and not STOP.is_set(): export_zip(root,args.zip)
    finally: lock.unlink(missing_ok=True)

if __name__=='__main__': main()
