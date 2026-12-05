'use strict';
(function(root){
const E=root.PhoenixEngine;
const fail=s=>{throw Error(s)},int=(v,min,max)=>Number.isInteger(v)&&v>=min&&v<=max;
const props=o=>Object.fromEntries((Array.isArray(o?.properties)?o.properties:[]).filter(p=>p&&typeof p.name==='string').slice(0,128).map(p=>[p.name,p.value]));
const name=(v,d)=>typeof v==='string'&&v.trim()?v.trim().slice(0,64):d;
function dimensions(w,h){if(!int(w,8,512)||!int(h,8,512))fail('Размер карты 8–512 клеток по каждой стороне')}
function array(v,n,min,max,label){if(!Array.isArray(v)||v.length!==n||v.some(x=>!int(x,min,max)))fail('Неверный массив '+label);return v}
function scale(v){if(!Number.isFinite(v)||v<.05||v>5)fail('Масштаб 0,05–5 м/клетка');return v}
function report(kind){return {format:kind,warnings:[],layers:[],unmappedTiles:0,flippedTiles:0,collisionCells:0,objects:0,npcs:0,enemies:0,skippedObjects:0,spawnAdjusted:false}}
function finish(m,r,npcs,points){
  E.validate(m);const s=E.spawn(m);if(!s)fail('Нет доступной точки старта: проверьте коллизии');
  if(s.x!==m.spawn.x||s.y!==m.spawn.y){m.spawn=s;r.spawnAdjusted=true;r.warnings.push('Точка старта перенесена на ближайшую свободную клетку')}
  r.collisionCells=m.collision.reduce((n,v)=>n+v,0);r.npcs=npcs.length;r.enemies=points.length;
  return {map:m,local:{npcs},points,report:r};
}
function addMarker(m,r,npcs,points,o,x,y){
  const t=String(o.type||o.class||'').toLowerCase(),valid=Number.isFinite(x)&&Number.isFinite(y)&&x>=0&&y>=0&&x<m.width&&y<m.height;
  if(!valid){r.skippedObjects++;return}
  if(t==='spawn'){m.spawn={x:Math.floor(x)+.5,y:Math.floor(y)+.5};return}
  if(t==='npc'&&npcs.length<12){npcs.push({id:'n'+(npcs.length+1),name:name(o.name,'NPC '+(npcs.length+1)),x:Math.floor(x),y:Math.floor(y),dialog:name(o.dialog,'Привет, путник!')});return}
  if(['enemy','normal','elite','boss'].includes(t)&&points.length<12){points.push({x:Math.floor(x)+.5,y:Math.floor(y)+.5,type:['elite','boss'].includes(t)?t:'normal'});return}
  r.skippedObjects++;
}
function grid(raw,meters){
  const w=raw.width,h=raw.height;dimensions(w,h);if(!['top','iso','side'].includes(raw.projection))fail('Неверная проекция');
  const m=E.makeMap(w,h,raw.projection,scale(meters??raw.cellMeters??1)),r=report('phoenix-recovery-grid-1'),npcs=[],points=[];
  m.terrain=array(raw.terrain,w*h,0,7,'terrain').slice();
  if(raw.collision!==undefined)m.collision=array(raw.collision,w*h,0,1,'collision').slice();
  if(raw.objects!==undefined)m.objects=array(raw.objects,w*h,0,4,'objects').slice();
  if(raw.heightmap!==undefined)m.heightmap=array(raw.heightmap,(w+1)*(h+1),-20000,50000,'heightmap').slice();
  if(raw.spawn!==undefined){if(!raw.spawn||!Number.isFinite(raw.spawn.x)||!Number.isFinite(raw.spawn.y)||raw.spawn.x<0||raw.spawn.y<0||raw.spawn.x>=w||raw.spawn.y>=h)fail('Неверный spawn');m.spawn={x:raw.spawn.x,y:raw.spawn.y}}
  if(raw.markers!==undefined){if(!Array.isArray(raw.markers)||raw.markers.length>10000)fail('Неверные markers');for(const o of raw.markers){if(!o||typeof o!=='object'){r.skippedObjects++;continue}addMarker(m,r,npcs,points,o,o.x,o.y)}}
  return finish(m,r,npcs,points);
}
function tiled(raw,meters,art=new Map()){
 if(!(art instanceof Map)||[...art.values()].some(v=>!int(v,8,39)))fail('Неверная таблица материалов');
  const w=raw.width,h=raw.height;dimensions(w,h);if(raw.infinite||!['orthogonal','isometric'].includes(raw.orientation))fail('Поддерживаются конечные orthogonal/isometric карты Tiled');
  if(!int(raw.tilewidth,1,8192)||!int(raw.tileheight,1,8192)||!Array.isArray(raw.layers)||raw.layers.length>128)fail('Неверная структура Tiled');
  const m=E.makeMap(w,h,raw.orientation==='isometric'?'iso':'top',scale(meters??props(raw).phoenixCellMeters??1)),r=report('tiled-json'),npcs=[],points=[],materials=new Map(),tilesets=raw.tilesets||[];
  if(!Array.isArray(tilesets)||tilesets.length>128)fail('Неверные tilesets');
  for(const ts of tilesets){
    if(!ts||!int(ts.firstgid,1,0x0fffffff))fail('Неверный firstgid');
    if(ts.source){r.warnings.push('Внешний tileset не прочитан: '+name(ts.source,'tileset'));continue}
    if(ts.tiles!==undefined&&(!Array.isArray(ts.tiles)||ts.tiles.length>100000))fail('Неверные tiles');
    for(const tile of ts.tiles||[]){if(!tile||!int(tile.id,0,0x0ffffffe)||ts.firstgid+tile.id>0x0fffffff)continue;const p=props(tile);if(int(p.phoenixMaterial,0,7))materials.set(ts.firstgid+tile.id,p.phoenixMaterial)}
  }
  let layers=0,recognized=0;
  function walk(list,depth=0){
    if(depth>8||!Array.isArray(list))fail('Слишком глубокие группы');
    for(const l of list){
      if(++layers>128)fail('Лимит слоёв 128');
      if(!l||typeof l!=='object')fail('Неверный слой');
      const label=name(l.name,'Слой '+layers),p=props(l),n=label.toLowerCase().trim();
      if((l.x||0)!==0||(l.y||0)!==0||(l.offsetx||0)!==0||(l.offsety||0)!==0){r.warnings.push(label+': смещённый слой пропущен');continue}
      if(l.type==='group'){walk(l.layers,depth+1);continue}
      if(l.type==='tilelayer'){
        let role=p.phoenixRole||(['collision','collisions','blocked','walls','коллизии'].includes(n)?'collision':['terrain','ground','floor','земля','ландшафт'].includes(n)?'terrain':'');
        if(!['terrain','collision'].includes(role)){r.warnings.push(label+': назначение не определено, укажите phoenixRole');continue}
        if(l.width!==w||l.height!==h||l.encoding||l.compression||l.chunks)fail(label+': поддерживается только массив GID конечного слоя');
        const data=array(l.data,w*h,0,0xffffffff,label);recognized++;let count=0;
        for(let i=0;i<data.length;i++){const gid=(data[i]>>>0)&0x0fffffff;if(!gid)continue;count++;if((data[i]>>>0)!==gid)r.flippedTiles++;if(role==='collision')m.collision[i]=1;else if(art.has(gid))m.terrain[i]=art.get(gid);else if(materials.has(gid))m.terrain[i]=materials.get(gid);else if(int(p.phoenixMaterial,0,7))m.terrain[i]=p.phoenixMaterial;else r.unmappedTiles++}
        r.layers.push({name:label,role,cells:count});continue;
      }
      if(l.type==='objectgroup'){
        if(!Array.isArray(l.objects)||l.objects.length>10000)fail('Неверные объекты Tiled');
        if(raw.orientation!=='orthogonal'){r.skippedObjects+=l.objects.length;r.warnings.push(label+': координаты объектов isometric требуют отдельного адаптера');continue}
        recognized++;
        for(const o of l.objects){
          if(!o||typeof o!=='object'){r.skippedObjects++;continue}
          const p=props(o),type=String(p.phoenixRole||o.type||o.class||'').toLowerCase();
          if(type==='collision'&&!o.gid&&!o.polygon&&!o.polyline&&!o.ellipse&&!o.point&&!o.template&&!o.rotation&&Number.isFinite(o.x)&&Number.isFinite(o.y)&&Number.isFinite(o.width)&&Number.isFinite(o.height)&&o.width>0&&o.height>0){
            const x0=Math.max(0,Math.floor(o.x/raw.tilewidth)),y0=Math.max(0,Math.floor(o.y/raw.tileheight)),x1=Math.min(w,Math.ceil((o.x+o.width)/raw.tilewidth)),y1=Math.min(h,Math.ceil((o.y+o.height)/raw.tileheight));
            if(x0>=x1||y0>=y1){r.skippedObjects++;continue}
            for(let y=y0;y<y1;y++)for(let x=x0;x<x1;x++)m.collision[y*w+x]=1;r.objects++;continue;
          }
          if(o.point===true&&!o.template&&!o.rotation&&!o.gid){addMarker(m,r,npcs,points,{...o,type,dialog:p.dialog},o.x/raw.tilewidth,o.y/raw.tileheight);continue}
          r.skippedObjects++;
        }
        continue;
      }
      r.warnings.push(label+': тип слоя не поддерживается');
    }
  }
  walk(raw.layers);if(!recognized)fail('Не найдено поддерживаемых слоёв terrain/collision или objectgroup');
  if(r.unmappedTiles)r.warnings.push('Неизвестные GID: '+r.unmappedTiles+' клеток без точной текстуры');
  if(r.flippedTiles)r.warnings.push('Повороты/отражения тайлов не перенесены: '+r.flippedTiles);
  if(r.skippedObjects)r.warnings.push('Неподдерживаемые или лишние объекты: '+r.skippedObjects);
  r.warnings.push('Многослойная графика, скрипты, свойства квестов и оригинальная игровая логика не импортируются');
  return finish(m,r,npcs,points);
}
function usedTiles(raw){
 const counts=new Map();dimensions(raw.width,raw.height);let n=0;
 function walk(ls,d=0){if(d>8||!Array.isArray(ls))fail('Неверная группа слоёв');
 for(const l of ls){if(++n>128||!l||typeof l!=='object')fail('Неверные слои');
 if(l.x||l.y||l.offsetx||l.offsety)continue;if(l.type==='group'){walk(l.layers,d+1);continue}
 const role=props(l).phoenixRole||(['terrain','ground','floor','земля','ландшафт'].includes(String(l.name||'').trim().toLowerCase())?'terrain':'');
 if(l.type!=='tilelayer'||role!=='terrain'||l.encoding||l.compression||l.chunks||l.width!==raw.width||l.height!==raw.height)continue;
 for(const v of array(l.data,raw.width*raw.height,0,0xffffffff,'GID')){const id=(v>>>0)&0x0fffffff;if(id)counts.set(id,(counts.get(id)||0)+1)}
 }}walk(raw.layers);return [...counts].sort((a,b)=>b[1]-a[1]||a[0]-b[0]);
}
function tileRect(ts,gid){
 if(!ts||!int(ts.firstgid,1,0x0fffffff)||!int(gid,ts.firstgid,0x0fffffff))return null;
 const id=gid-ts.firstgid;if(int(ts.tilecount,0,0x0fffffff)&&id>=ts.tilecount)return null;
 const tile=Array.isArray(ts.tiles)?ts.tiles.find(t=>t&&t.id===id):null;
 if(typeof tile?.image==='string')return {image:tile.image,x:0,y:0,whole:true};
 const w=ts.tilewidth,h=ts.tileheight,c=ts.columns,s=ts.spacing??0,m=ts.margin??0;
 if(typeof ts.image!=='string'||!int(w,1,8192)||!int(h,1,8192)||!int(c,1,65536)||!int(s,0,8192)||!int(m,0,8192))return null;
 return {image:ts.image,x:m+id%c*(w+s),y:m+Math.floor(id/c)*(h+s),w,h,whole:false};
}
function decodeBits(s,n){
 if(s.length!==4*Math.ceil(n/3)||!/^[A-Za-z0-9+/]+={0,2}$/.test(s))fail('Неверная длина Base64 PPA');
 const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/',b=new Uint8Array(n);
 let k=0,acc=0,used=0;
 for(const c of s){if(c==='=')break;acc=(acc<<6)|alphabet.indexOf(c);used+=6;if(used>=8){used-=8;if(k>=n)fail('Лишние данные Base64');b[k++]=(acc>>used)&255}}
 if(k!==n||s.endsWith('==')!==(n%3===1)||((n%3===2)!==(s.endsWith('=')&&!s.endsWith('=='))))fail('Неверная маска Base64');return b;
}
// Known literal DG_WALK schema from the PPA build script; never execute source.
function ppaArray(text,key){
 const match=new RegExp('\\bconst\\s+'+key+'\\s*=\\s*(\\[[\\s\\S]*?\\])\\s*;').exec(text);
 if(!match)return null;if(match[1].length>2*1024*1024)fail('Слишком большой блок '+key);
 try{const v=JSON.parse(match[1]);return Array.isArray(v)?v:null}catch{return null}
}
function ppaMarkers(text,m,aw,ah,r){
 const rows=ppaArray(text,'DG_ACTIVE_SPAWNS')||[],rooms=ppaArray(text,'DG_ROOM_META')||[],boss=ppaArray(text,'DG_BOSS_IMG'),exit=ppaArray(text,'DG_EXIT_PORTAL_IMG');
 if(rows.length>20000||rooms.length>512)fail('Слишком много маркеров PPA');
 const project=v=>{if(!Array.isArray(v)||v.length<2||!Number.isFinite(v[0])||!Number.isFinite(v[1])||v[0]<0||v[0]>=aw||v[1]<0||v[1]>=ah)return null;return {x:Math.floor(v[0]*m.width/aw)+.5,y:Math.floor(v[1]*m.height/ah)+.5}};
 const seen=new Set(),points=[],groups=new Map();let invalid=0,valid=0;
 for(const v of rows){const q=project(v);if(!q||!int(v[2],0,511)||!int(v[3],0,1000000)||!E.walkable(m,q.x,q.y)){invalid++;continue}
 const k=q.x+','+q.y;if(seen.has(k)){invalid++;continue}seen.add(k);valid++;
 if(!groups.has(v[2]))groups.set(v[2],[]);groups.get(v[2]).push(q)}
 const b=project(boss);if(b&&E.walkable(m,b.x,b.y))points.push({...b,type:'boss'});
 const queues=[...groups.values()];for(let i=0;points.length<12&&queues.some(q=>q.length>i);i++)for(const queue of queues){const q=queue[i];if(q&&points.length<12&&!points.some(v=>v.x===q.x&&v.y===q.y))points.push({...q,type:'normal'})}
 const x=project(exit),portal=x&&E.walkable(m,x.x,x.y)?{x:Math.floor(x.x),y:Math.floor(x.y),name:'Выход PPA'}:null;
 r.ppa={sourceSpawns:rows.length,validSpawns:valid,invalidSpawns:invalid,importedSpawns:points.length,sourceBranches:rooms.length,bossImported:points.some(q=>q.type==='boss'),exit:portal,exitBlocked:!!x&&!portal};
 if(rows.length||boss)r.warnings.push('PPA: '+points.length+' активных точек из '+rows.length+' обычных + босс; пропущено/совпало '+invalid+', лимит 12. Уровни и AI оригинала не перенесены.');
 if(exit)r.warnings.push(portal?'Найден выход PPA; выберите целевую сцену.':'Выход PPA заблокирован после уменьшения сетки.');
 return {points,portal};
}
function ppaDungeon(text,meters=1){
 if(typeof text!=='string'||text.length>32*1024*1024)fail('Исходник PPA больше 32 МиБ');
 const dg=text.match(/\bconst\s+DG\s*=\s*\{\s*gw\s*:\s*(\d+)\s*,\s*gh\s*:\s*(\d+)\s*,\s*cellX\s*:\s*DG_W\s*\/\s*\d+\s*,\s*cellY\s*:\s*DG_H\s*\/\s*\d+\s*\}\s*;/);
 const art=text.match(/\bconst\s+DG_ART_W\s*=\s*(\d+)\s*,\s*DG_ART_H\s*=\s*(\d+)\s*;/);
 const bits=text.match(/\bconst\s+DG_WALK\s*=\s*new\s+Uint8Array\(DG\.gw\*DG\.gh\);\s*\(function\(\)\{const bin=atob\('([A-Za-z0-9+/=]+)'\);/);
 if(!dg||!art||!bits)fail('Не найден известный блок DG_WALK PPA');
 const sw=+dg[1],sh=+dg[2],aw=+art[1],ah=+art[2];if(!int(sw,8,8192)||!int(sh,8,8192)||sw*sh>16777216||!int(aw,1,32768)||!int(ah,1,32768))fail('Неверные размеры PPA');
 const bin=decodeBits(bits[1],Math.ceil(sw*sh/8)),walk=i=>(bin[i>>3]>>(7-(i&7)))&1;
 let sourceWalk=0;for(let i=0;i<sw*sh;i++)sourceWalk+=walk(i);
 if(!sourceWalk||sourceWalk===sw*sh)fail('Однородная маска PPA');
 const ratio=Math.min(1,512/Math.max(sw,sh)),w=Math.max(8,Math.round(sw*ratio)),h=Math.max(8,Math.round(sh*ratio)),m=E.makeMap(w,h,'top',scale(meters)),r=report('ppa-dungeon-dg-walk');
 for(let y=0;y<h;y++)for(let x=0;x<w;x++){
 let ok=true;for(let sy=Math.floor(y*sh/h);sy<Math.ceil((y+1)*sh/h)&&ok;sy++)for(let sx=Math.floor(x*sw/w);sx<Math.ceil((x+1)*sw/w);sx++)if(!walk(sy*sw+sx)){ok=false;break}
 m.collision[y*w+x]=ok?0:1;m.terrain[y*w+x]=ok?2:0;
 }
 const spawn=text.match(/\bconst\s+DG_RESPAWN_IMG\s*=\s*\[\s*(\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)\s*\]\s*;/);
 if(spawn&&+spawn[1]<aw&&+spawn[2]<ah)m.spawn={x:Math.floor(+spawn[1]*w/aw)+.5,y:Math.floor(+spawn[2]*h/ah)+.5};
 r.sourceSize=[sw,sh];r.sourceWalk=sourceWalk;r.warnings.push('PPA: '+sw+'×'+sh+' → '+w+'×'+h+'; уменьшение может закрыть узкие проходы','Геометрия DG_WALK; оригинальный масштаб, комнаты и механики не перенесены.');
 const markers=ppaMarkers(text,m,aw,ah,r),result=finish(m,r,[],markers.points);result.portal=markers.portal;return result;
}
function convert(raw,meters,art){if(!raw||typeof raw!=='object')fail('Ожидается JSON карты');if(raw.format==='phoenix-recovery-grid-1')return grid(raw,meters);if(raw.type==='map'&&Array.isArray(raw.layers))return tiled(raw,meters,art);fail('Формат не распознан: нужен Tiled JSON или phoenix-recovery-grid-1')}
// Decorations are non-solid, reusable raster assets and per-scene placements.
const DECOR_ASSETS=24,DECOR_PLACEMENTS=128;
const decorAssetId=v=>typeof v==='string'&&/^d(?:[1-9]|1[0-9]|2[0-4])$/.test(v);
const decorPointId=v=>typeof v==='string'&&/^v(?:[1-9]|[1-9][0-9]|1[01][0-9]|12[0-8])$/.test(v);
function decorPlacement(v,w,h,assets){
 if(!v||!decorPointId(v.id)||!assets.includes(v.asset)||!['ground','depth','above'].includes(v.layer)||typeof v.visible!=='boolean')fail('Неверная декорация');
 for(const [k,min,max] of [['x',0,w],['y',0,h],['w',.1,32],['h',.1,32],['angle',-180,180],['opacity',.1,1]])if(typeof v[k]!=='number'||!Number.isFinite(v[k])||v[k]<min||v[k]>max||((k==='x'||k==='y')&&v[k]===max))fail('Неверное поле декорации '+k);
 return {id:v.id,asset:v.asset,x:v.x,y:v.y,w:v.w,h:v.h,angle:v.angle,opacity:v.opacity,layer:v.layer,visible:v.visible,flipX:v.flipX===true,flipY:v.flipY===true};
}
function decorManifest(raw,worlds){
 if(raw===undefined)return {assets:[],scenes:{}};
 if(!raw||!Array.isArray(raw.assets)||raw.assets.length>DECOR_ASSETS||!raw.scenes||typeof raw.scenes!=='object'||Array.isArray(raw.scenes))fail('Неверная библиотека декораций');
 const ids=[],assets=[],scenes={};
 for(const a of raw.assets){if(!a||!decorAssetId(a.id)||ids.includes(a.id)||a.path!=='decor/'+a.id+'.png')fail('Неверный ресурс декорации');ids.push(a.id);assets.push({id:a.id,name:name(a.name,'Декорация'),path:a.path})}
 for(const [id,list] of Object.entries(raw.scenes)){const m=worlds[id];if(!/^s[1-4]$/.test(id)||!m||!Array.isArray(list)||list.length>DECOR_PLACEMENTS)fail('Неверная сцена декораций');
 const seen=new Set();scenes[id]=list.map(v=>{const q=decorPlacement(v,m.width,m.height,ids);if(seen.has(q.id))fail('Повтор декорации');seen.add(q.id);return q})}
 return {assets,scenes};
}
function tiledDecor(raw){
 const out=[],notes=[];if(raw?.type!=='map'||raw.orientation!=='orthogonal')return {objects:out,notes:['Декорации Tiled: поддерживается только orthogonal']};
 dimensions(raw.width,raw.height);if(!int(raw.tilewidth,1,8192)||!int(raw.tileheight,1,8192))fail('Неверный размер тайла');
 let n=0,skipped=0;
 function walk(ls,depth=0){if(depth>8||!Array.isArray(ls))fail('Неверные группы');
 for(const l of ls){if(++n>128||!l||typeof l!=='object')fail('Неверные слои');if(l.visible===false||l.x||l.y||l.offsetx||l.offsety)continue;
 if(l.type==='group'){walk(l.layers,depth+1);continue}if(l.type!=='objectgroup')continue;
 if(!Array.isArray(l.objects)||l.objects.length>10000)fail('Неверные объекты');
 for(const o of l.objects){
 if(!o||o.visible===false||!int(o.gid,1,0xffffffff))continue;
 const prop=props(o),role=String(prop.phoenixRole||o.type||o.class||'').toLowerCase();
 if(role&&!['decoration','decor','prop','sprite'].includes(role))continue;
 const bits=o.gid>>>0,gid=bits&0x0fffffff;
 if(!gid||bits&0x30000000||o.template||o.rotation||out.length>=DECOR_PLACEMENTS){skipped++;continue}
 const w=o.width/raw.tilewidth,h=o.height/raw.tileheight,x=o.x/raw.tilewidth+w/2,y=o.y/raw.tileheight;
 if(![x,y,w,h].every(Number.isFinite)||x<0||x>=raw.width||y<0||y>=raw.height||w<.1||w>32||h<.1||h>32){skipped++;continue}
 out.push({gid,x,y,w,h,angle:0,opacity:typeof l.opacity==='number'?Math.max(.1,Math.min(1,l.opacity)):1,visible:true,flipX:!!(bits&0x80000000),flipY:!!(bits&0x40000000),layer:['ground','depth','above'].includes(prop.phoenixLayer)?prop.phoenixLayer:'depth'});
 }}}
 walk(raw.layers);if(skipped)notes.push('Неподдерживаемые тайловые декорации: '+skipped);return {objects:out,notes};
}
const TILE_LAYERS=4,TILE_CELLS=8192;
function tiledLayers(raw){
 const layers=[],notes=[];if(raw?.type!=='map'||raw.orientation!=='orthogonal')return {layers,notes};
 dimensions(raw.width,raw.height);let n=0,total=0,skipped=0;
 function walk(ls,depth=0,alpha=1){if(depth>8||!Array.isArray(ls))fail('Неверная группа');
 for(const l of ls){if(++n>128||!l||typeof l!=='object')fail('Неверный слой');
 if(l.visible===false||l.x||l.y||l.offsetx||l.offsety)continue;
 const opacity=alpha*(Number.isFinite(l.opacity)?Math.max(0,Math.min(1,l.opacity)):1);
 if(l.type==='group'){walk(l.layers,depth+1,opacity);continue}if(l.type!=='tilelayer')continue;
 const role=props(l).phoenixRole;if(!['overlay','above','underlay'].includes(role))continue;
 if(l.width!==raw.width||l.height!==raw.height||l.encoding||l.compression||l.chunks){notes.push(name(l.name,'Слой')+': неподдерживаемое кодирование');continue}
 const cells=[];for(const [i,v] of array(l.data,raw.width*raw.height,0,0xffffffff,'overlay').entries()){
 const gid=(v>>>0)&0x0fffffff;if(!gid)continue;if((v>>>0)&0x30000000||layers.length>=TILE_LAYERS||total>=TILE_CELLS){skipped++;continue}
 cells.push([i,gid,((v>>>0)&0x80000000?1:0)|((v>>>0)&0x40000000?2:0)]);total++;
 }
 if(cells.length)layers.push({id:'l'+(layers.length+1),name:name(l.name,'Слой'),layer:role==='above'?'above':'ground',visible:true,opacity,cells});
 }}
 walk(raw.layers);if(skipped)notes.push('Пропущено клеток дополнительных слоёв: '+skipped);return {layers,notes};
}
function layerManifest(raw,worlds,assets){
 const out={};if(raw===undefined)return out;if(!raw||typeof raw!=='object'||Array.isArray(raw))fail('Неверные тайловые слои');
 for(const [id,list] of Object.entries(raw)){const m=worlds[id];if(!/^s[1-4]$/.test(id)||!m||!Array.isArray(list)||list.length>TILE_LAYERS)fail('Неверная сцена слоёв');
 let total=0;const ids=new Set();out[id]=list.map(l=>{
 if(!l||!/^l[1-4]$/.test(l.id)||ids.has(l.id)||!['ground','above'].includes(l.layer)||typeof l.visible!=='boolean'||!Number.isFinite(l.opacity)||l.opacity<0||l.opacity>1||!Array.isArray(l.cells))fail('Неверный тайловый слой');
 ids.add(l.id);total+=l.cells.length;if(total>TILE_CELLS)fail('Лимит клеток слоёв');
 const seen=new Set(),cells=l.cells.map(v=>{if(!Array.isArray(v)||v.length!==3||!int(v[0],0,m.width*m.height-1)||seen.has(v[0])||!assets.includes(v[1])||!int(v[2],0,3))fail('Неверная клетка слоя');seen.add(v[0]);return v.slice()});
 return {id:l.id,name:name(l.name,'Слой'),layer:l.layer,visible:l.visible,opacity:l.opacity,cells};
 });}return out;
}
// Read-only release preflight. A sampled grid is not a full navigation/physics simulation.
function auditProject(input){
 const records=input.scenes,portals=input.portals||[],maxMaterial=input.maxMaterial,issues=[],scenes=[],edges=[];
 const issue=(severity,code,scene,message,ref='')=>issues.push({severity,code,scene,message,ref});
 if(!Array.isArray(records)||!records.length||records.length>4||!int(maxMaterial,7,39))fail('Неверные данные проверки');
 const ids=records.map(v=>v.id);if(new Set(ids).size!==ids.length||!ids.includes(input.active))fail('Неверный список сцен');
 const worlds=Object.create(null);
 for(const rec of records){
 const id=rec.id;let m;
 try{
 m=E.unpackChunks(rec.packed.world,rec.packed.records,false);worlds[id]={width:m.width,height:m.height};
 E.validateBlend(m,maxMaterial);if(m.terrain.some(v=>v>maxMaterial))throw Error('Отсутствует материал');
 }catch(err){issue('error','map_invalid',id,String(err.message));if(m)E.disposeMap(m);continue}
 try{
 const w=m.width,h=m.height,n=w*h,platform=E.platformActive(m,input.playerPrefs),spawn=E.spawn(m),ok=new Uint8Array(n),reached=new Uint8Array(n),queue=new Int32Array(n);
 if(!spawn)issue('error','no_spawn',id,'Нет проходимой точки появления');
 else if(spawn.x!==m.spawn.x||spawn.y!==m.spawn.y)issue('warning','spawn_adjusted',id,'Движок переместит героя с заданной точки старта');
 let count=0,tail=0;
 // Platformer movement includes gravity/jumps; no false 2D route claims.
 if(!platform){
 for(let i=0;i<n;i++)if(E.walkable(m,i%w+.5,Math.floor(i/w)+.5)){ok[i]=1;count++}
 if(spawn){const x=Math.floor(spawn.x),y=Math.floor(spawn.y),start=y*w+x;
 if(ok[start]){reached[start]=1;queue[tail++]=start;
 for(let head=0;head<tail;head++){
 const i=queue[head],x=i%w,y=Math.floor(i/w);
 for(const [dx,dy]of [[-1,0],[1,0],[0,-1],[0,1]]){const xx=x+dx,yy=y+dy,j=yy*w+xx;if(xx<0||xx>=w||yy<0||yy>=h||!ok[j]||reached[j])continue;
 if(!E.walkable(m,x+.5+dx*.5,y+.5+dy*.5))continue;
 reached[j]=1;queue[tail++]=j}
 }
 }else issue('warning','sample_start',id,'Старт между центрами клеток: связность приблизительна');
 }
 if(count>tail&&tail)issue('warning','disconnected',id,'Связано со стартом '+tail+' из '+count+' проходимых центров клеток');
 }else issue('info','platform_route_skipped',id,'Проверка маршрутов платформера требует физического теста');
 const marker=(kind,key,x,y,cellCenter=false)=>{
 const xx=x+(cellCenter?.5:0),yy=y+(cellCenter?.5:0);
 if(!Number.isFinite(xx)||!Number.isFinite(yy)||xx<0||yy<0||xx>=w||yy>=h){issue('warning',kind+'_outside',id,'Точка вне карты: '+key,key);return 'outside'}
 if(!E.walkable(m,xx,yy)){issue('warning',kind+'_blocked',id,'Точка непроходима: '+key,key);return 'blocked'}
 if(!platform&&tail&&!reached[Math.floor(yy)*w+Math.floor(xx)]){issue('warning',kind+'_route',id,'Нет маршрута по центрам клеток к '+key,key);return 'unverified'}
 return platform||!tail?'unverified':'sampled';
 };
 for(const [i,q] of (rec.points||[]).entries())marker('enemy',String(i+1),q.x,q.y);
 if(rec.points?.length&&(!rec.enemyEnabled||!E.platformCombatEnabled(input.playerPrefs,input.arenaPrefs)))issue('warning','combat_disabled',id,'Точки врагов есть, но бой выключен');
 for(const kind of ['npcs','pickups','chests'])for(const q of rec.local?.[kind]||[])marker(kind,q.name||q.id,q.x,q.y,true);
 if((rec.local?.npcs?.length||rec.local?.rules?.length||rec.local?.pickups?.length||rec.local?.chests?.length)&&!input.logicEnabled)issue('warning','logic_disabled',id,'Объекты логики есть, но логика выключена');
 for(const q of portals.filter(v=>v.from===id)){
 if(!ids.includes(q.to)||q.to===id){issue('error','portal_target',id,'Недопустимая цель портала: '+q.name,q.id);continue}
 const state=marker('portal',q.name||q.id,q.x,q.y,true);edges.push({id:q.id,from:id,to:q.to,state});
 }
 const art=input.art?.find(a=>a.id===id);
 if(art?.visible&&m.projection==='iso')issue('warning','art_hidden',id,'Фон скрыт в изометрии');
 if(input.decor?.layers?.[id]?.some(l=>l.visible&&l.cells.length)&&m.projection==='iso')issue('warning','layers_hidden',id,'Дополнительные тайлы скрыты в изометрии');
 scenes.push({id,name:rec.name,width:w,height:h,projection:m.projection,spawn:spawn||null,walkableCenters:platform?null:count,reachableCenters:platform?null:tail,enemyPoints:rec.points?.length||0,portals:edges.filter(v=>v.from===id).length});
 }finally{E.disposeMap(m)}
 }
 for(const q of portals)if(!ids.includes(q.from))issue('error','portal_source','', 'Недопустимая исходная сцена',q.id);
 try{const d=decorManifest(input.decor,worlds);layerManifest(input.decor?.layers,worlds,d.assets.map(a=>a.id));for(const a of d.assets)if(!input.decorIds?.includes(a.id))issue('error','decor_missing','', 'Нет изображения '+a.id,a.id)}catch(err){issue('error','decor_invalid','',String(err.message))}
 for(const a of input.art||[])if(!worlds[a.id]||!input.artIds?.includes(a.id))issue('error','art_missing',a.id,'Нет фона сцены');
 const visited=new Set([input.active]);for(let i=0;i<ids.length;i++)for(const q of edges)if(visited.has(q.from)&&!['blocked','outside'].includes(q.state))visited.add(q.to);
 for(const id of ids)if(!visited.has(id))issue('warning','scene_unlinked',id,'Сцена не связана доступным порталом со стартовой');
 if(!input.hero)issue('info','hero_placeholder',input.active,'Герой без импортированной анимации: используется стандартный маркер');
 return {format:'phoenix-preflight-1',active:input.active,scenes,portals:edges,issues,errors:issues.filter(v=>v.severity==='error').length,warnings:issues.filter(v=>v.severity==='warning').length,note:'Статическая проверка центров и промежуточных точек клеток. Не доказывает доступность узких проходов, прыжков, динамических ворот, NPC взаимодействий или оригинального игрового сервера.'};
}
const api={convert,usedTiles,tileRect,ppaDungeon,decorManifest,decorPlacement,tiledDecor,tiledLayers,layerManifest,auditProject,DECOR_ASSETS,DECOR_PLACEMENTS,TILE_LAYERS,TILE_CELLS};root.PhoenixReconstruction=api;if(typeof module!=='undefined'&&module.exports)module.exports=api;
})(globalThis);
