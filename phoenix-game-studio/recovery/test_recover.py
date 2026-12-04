import io
import json
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch
import recover as R

class Response:
    def __init__(self,data,status=200,headers=None):
        self.data=io.BytesIO(data);self.status=status
        self.headers={'Content-Length':str(len(data)),**(headers or {})}
    def getheader(self,key,default=None): return self.headers.get(key,default)
    def read(self,n): return self.data.read(n)
    def close(self): pass

class Tests(unittest.TestCase):
    def test_url(self):
        self.assertEqual(R.canonical('../a.png','https://Example.COM/x/y'), 'https://example.com/a.png')
        for url in ['file:///tmp/a','https://u:p@a.com/','https://a.com:8080/','https://a.com/?access_token=x','https://a.com/api/profile','https://a.com/\n']:
            with self.assertRaises(ValueError): R.canonical(url)
        with patch('socket.getaddrinfo',return_value=[(2,1,6,'',('127.0.0.1',80))]):
            with self.assertRaises(ValueError): R.public_ips('a.com',80)
        with patch('socket.getaddrinfo',return_value=[(2,1,6,'',('8.8.8.8',80))]):
            self.assertEqual(R.public_ips('a.com',80),['8.8.8.8'])
        self.assertNotEqual(R.location('https://a.com/x.png?v=1'),R.location('https://a.com/x.png?v=2'))
        self.assertNotIn('..',R.location('https://a.com/../%2e%2e/x').parts)
    def test_recovery(self):
        seed='https://game.example/'
        data={seed:(200,b'<script src="game.js"></script><img src="missing.png"><img src="https://cdn.example/x.png"><script src="/api/private"></script>','text/html'),
              seed+'game.js':(200,b'const map="world.json";','application/javascript'),
              seed+'world.json':(200,b'{"map":1}','application/json'),
              seed+'missing.png':(503,b'Unavailable','text/plain')}
        calls=[]
        def transport(url,h,allowed):
            calls.append(url)
            status,body,mime=data[url];r=Response(body,status,{'Content-Type':mime});return r,r,url
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'project';r=R.recover(root,[seed],{'game.example'},workers=2,transport=transport)
            self.assertEqual(r[seed]['status'],'original')
            self.assertEqual(r[seed+'world.json']['status'],'original')
            self.assertEqual(r[seed+'missing.png']['http'],503)
            self.assertEqual(r['https://cdn.example/x.png']['status'],'external')
            self.assertNotIn(seed+'api/private',calls)
            self.assertNotIn('https://cdn.example/x.png',calls)
            calls.clear();R.recover(root,[seed],{'game.example'},transport=transport)
            self.assertEqual(calls,[seed+'missing.png'])
            out=Path(tmp)/'game.zip'
            # Force ZIP64 code paths with tiny test files, not a 9 GiB allocation.
            with patch.object(zipfile,'ZIP64_LIMIT',32): R.export_zip(root,out)
            with zipfile.ZipFile(out) as z:
                self.assertIsNone(z.testzip())
                self.assertIn('recovery-report.json',z.namelist())
                self.assertEqual(z.read(r[seed]['path']),data[seed][1])
                self.assertNotIn('.part',' '.join(z.namelist()))
    def test_resume(self):
        url='https://game.example/a.bin';payload=b'abcdef'
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'originals').mkdir()
            dest=root/R.location(url);dest.parent.mkdir(parents=True)
            part=dest.with_name(dest.name+'.part');part.write_bytes(payload[:3])
            R.write_json(dest.with_name(dest.name+'.resume.json'),{'url':url,'etag':'"one"'})
            def transport(u,h,a):
                self.assertEqual(h,{'Range':'bytes=3-','If-Range':'"one"'})
                r=Response(payload[3:],206,{'ETag':'"one"','Content-Range':'bytes 3-5/6'})
                return r,r,u
            r=R.fetch_one(root,url,{'game.example'},R.Budget(root,100),transport)
            self.assertEqual(r['status'],'original');self.assertEqual(dest.read_bytes(),payload);self.assertFalse(part.exists())
    def test_budget_and_interrupted(self):
        url='https://game.example/huge.bin'
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'originals').mkdir()
            def transport(u,h,a):
                r=Response(b'abcdef',headers={'ETag':'"x"'});return r,r,u
            r=R.fetch_one(root,url,{'game.example'},R.Budget(root,3),transport)
            self.assertEqual(r['status'],'missing');self.assertIn('limit',r['error'])
            self.assertFalse((root/R.location(url)).exists())
            R.STOP.set()
            try:
                r=R.fetch_one(root,url,{'game.example'},R.Budget(root,100),transport)
                self.assertEqual(r['status'],'missing');self.assertIn('Paused',r['error'])
            finally: R.STOP.clear()

if __name__=='__main__': unittest.main()
