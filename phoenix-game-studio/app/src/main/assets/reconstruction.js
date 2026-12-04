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
function tiled(raw,meters){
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
        for(let i=0;i<data.length;i++){const gid=(data[i]>>>0)&0x0fffffff;if(!gid)continue;count++;if((data[i]>>>0)!==gid)r.flippedTiles++;if(role==='collision')m.collision[i]=1;else if(materials.has(gid))m.terrain[i]=materials.get(gid);else if(int(p.phoenixMaterial,0,7))m.terrain[i]=p.phoenixMaterial;else r.unmappedTiles++}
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
  r.warnings.push('Тайлсеты, изображения, скрипты, свойства квестов и оригинальная игровая логика не импортируются');
  return finish(m,r,npcs,points);
}
function convert(raw,meters){if(!raw||typeof raw!=='object')fail('Ожидается JSON карты');if(raw.format==='phoenix-recovery-grid-1')return grid(raw,meters);if(raw.type==='map'&&Array.isArray(raw.layers))return tiled(raw,meters);fail('Формат не распознан: нужен Tiled JSON или phoenix-recovery-grid-1')}
const api={convert};root.PhoenixReconstruction=api;if(typeof module!=='undefined'&&module.exports)module.exports=api;
})(globalThis);
