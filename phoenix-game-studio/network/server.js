'use strict';
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
require('../app/src/main/assets/engine.js');
const E=globalThis.PhoenixEngine,{createNetwork}=require('./room.js');
function start(raw,{host='127.0.0.1',port=8787,spritePng=null}={}){
 const sprite=E.networkSprite(raw.sprite);if(sprite){if(!Buffer.isBuffer(spritePng)||spritePng.length<33||spritePng.length>8*1024*1024||!spritePng.subarray(0,8).equals(Buffer.from([137,80,78,71,13,10,26,10]))||spritePng.toString('ascii',12,16)!=='IHDR'||spritePng.readUInt32BE(16)!==sprite.width||spritePng.readUInt32BE(20)!==sprite.height)throw Error('Missing or invalid sprite.png')}

 const game=createNetwork(E,raw,()=>crypto.randomBytes(24).toString('hex')),assets=path.join(__dirname,'../app/src/main/assets'),staticFiles={'/':['client.html','text/html; charset=utf-8'],'/client.js':['client.js','application/javascript; charset=utf-8'],'/engine.js':[path.join(assets,'engine.js'),'application/javascript; charset=utf-8']};
 const limits=new Map();let globalWindow=Date.now(),globalCount=0;
 const response=(res,status,value)=>{res.writeHead(status,{'Content-Type':'application/json; charset=utf-8','Cache-Control':'no-store','X-Content-Type-Options':'nosniff'});res.end(JSON.stringify(value))};
 async function body(req){if(!String(req.headers['content-type']||'').startsWith('application/json'))throw Object.assign(Error('JSON required'),{status:415});let data='',size=0;for await(const chunk of req){size+=chunk.length;if(size>2048)throw Object.assign(Error('Body too large'),{status:413});data+=chunk.toString('utf8')}return JSON.parse(data)}
 const server=http.createServer(async(req,res)=>{try{
  const now=Date.now(),ip=req.socket.remoteAddress||'unknown',url=req.url;
  if(now-globalWindow>=1000){globalWindow=now;globalCount=0}if(++globalCount>3000){response(res,429,{error:'Server rate limit'});return}
  let limit=limits.get(ip);if(!limit||now-limit.time>=1000){limit={time:now,count:0};if(limits.size>=1024&&!limits.has(ip)){response(res,429,{error:'Rate limit'});return}limits.set(ip,limit)}if(++limit.count>300){response(res,429,{error:'Rate limit'});return}
  if(req.method==='GET'&&Object.hasOwn(staticFiles,url)){const [file,type]=staticFiles[url];res.writeHead(200,{'Content-Type':type,'X-Content-Type-Options':'nosniff','Content-Security-Policy':"default-src 'self'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; object-src 'none'; frame-ancestors 'none'"});res.end(fs.readFileSync(path.resolve(__dirname,file)));return}
  if(req.method==='GET'&&url==='/map'){response(res,200,{...game.map(),sprite});return}
  if(req.method==='GET'&&url==='/sprite.png'&&sprite){res.writeHead(200,{'Content-Type':'image/png','Content-Length':spritePng.length,'Cache-Control':'no-store','X-Content-Type-Options':'nosniff'});res.end(spritePng);return}
  if(req.method==='GET'&&url==='/health'){response(res,200,{protocol:1,...game.stats()});return}
  if(req.method!=='POST'||!['/join','/input','/leave'].includes(url)){response(res,404,{error:'Not found'});return}
  if(req.headers.origin&&req.headers.origin!=='http://'+req.headers.host&&req.headers.origin!=='https://'+req.headers.host){response(res,403,{error:'Origin denied'});return}
  const data=await body(req);if(!data||typeof data!=='object'){response(res,400,{error:'Invalid JSON'});return}
  if(url==='/join'){response(res,200,game.join(data.room,data.name));return}
  const token=typeof req.headers.authorization==='string'&&req.headers.authorization.startsWith('Bearer ')?req.headers.authorization.slice(7):'';
  response(res,200,url==='/input'?game.input(token,data):{ok:game.leave(token)});
 }catch(err){if(!res.headersSent)response(res,err.status||400,{error:err.message||'Request failed'});else res.end()}});
 server.requestTimeout=5000;server.headersTimeout=5000;server.maxConnections=256;const timer=setInterval(()=>{game.tick();const now=Date.now();if(now-globalWindow>60000)globalCount=0;for(const [ip,v]of limits)if(now-v.time>60000)limits.delete(ip)},50);server.on('close',()=>clearInterval(timer));server.listen(port,host);return server;
}
if(require.main===module){const file=process.argv[2];let raw;if(file){if(fs.statSync(file).size>4*1024*1024)throw Error('Map JSON exceeds 4 MiB');raw=JSON.parse(fs.readFileSync(file,'utf8'))}else{const m=E.makeMap(24,24,'top',1);for(let y=4;y<20;y++)if(y!==12)m.collision[y*24+12]=1;raw={protocol:1,capacity:8,packed:E.packChunks(m)}}const host=process.env.HOST||'127.0.0.1',port=Number(process.env.PORT||8787);let spritePng=null;if(raw.sprite){const asset=path.join(path.dirname(path.resolve(file)),'sprite.png');if(fs.statSync(asset).size>8*1024*1024)throw Error('Sprite PNG exceeds 8 MiB');spritePng=fs.readFileSync(asset)}const srv=start(raw,{host,port,spritePng});srv.on('listening',()=>console.log('Phoenix Network LAN prototype: http://'+host+':'+srv.address().port));}
module.exports={start};