(function(g){'use strict';
const clamp=(n,a,b)=>Math.min(b,Math.max(a,n)), terrains=['Трава','Земля','Камень','Вода','Песок','Дорога','Снег','Лава'],colors=['#426e49','#8b6950','#747e89','#347da0','#c3ab71','#aa9780','#d7e8ee','#a33e25'],objects=['Нет','Дерево','Камень','Стена','Кристалл'];
function makeMap(w=24,h=24,projection='iso'){w=clamp(Math.trunc(w)||24,8,96);h=clamp(Math.trunc(h)||24,8,96);return {version:1,width:w,height:h,projection,terrain:Array(w*h).fill(0),objects:Array(w*h).fill(0),collision:Array(w*h).fill(0),spawn:{x:Math.floor(w/2)+.5,y:Math.floor(h/2)+.5}}}
function validate(m){if(!m||m.version!==1||!Number.isInteger(m.width)||!Number.isInteger(m.height)||m.width<8||m.height<8||m.width>96||m.height>96||!['iso','top','side'].includes(m.projection))throw Error('Неверная карта');for(const [k,max] of [['terrain',19],['objects',4],['collision',1]])if(!Array.isArray(m[k])||m[k].length!==m.width*m.height||m[k].some(v=>!Number.isInteger(v)||v<0||v>max))throw Error('Неверный слой '+k);if(!m.spawn||!Number.isFinite(m.spawn.x)||!Number.isFinite(m.spawn.y)||m.spawn.x<0||m.spawn.y<0||m.spawn.x>=m.width||m.spawn.y>=m.height)throw Error('Неверная точка старта');return m}
const cell=(m,x,y)=>x>=0&&y>=0&&x<m.width&&y<m.height?y*m.width+x:-1;
function blocked(m,x,y){const i=cell(m,Math.floor(x),Math.floor(y));return i<0||m.collision[i]===1||[3,7].includes(m.terrain[i])||[1,2,3].includes(m.objects[i])}
function stand(m,x,y){return ![[-.18,-.18],[.18,-.18],[-.18,.18],[.18,.18]].some(([dx,dy])=>blocked(m,x+dx,y+dy))}
function move(m,p,dx,dy){if(stand(m,p.x+dx,p.y))p.x+=dx;if(stand(m,p.x,p.y+dy))p.y+=dy;return p}
function spawn(m){if(stand(m,m.spawn.x,m.spawn.y))return {...m.spawn};let best=null,d=Infinity;for(let y=0;y<m.height;y++)for(let x=0;x<m.width;x++){const s=(x+.5-m.spawn.x)**2+(y+.5-m.spawn.y)**2;if(s<d&&stand(m,x+.5,y+.5)){d=s;best={x:x+.5,y:y+.5}}}return best}
function project(m,x,y){return m.projection==='iso'?{x:(x-y)*32,y:(x+y)*16}:{x:x*48,y:y*48}}
function inverse(m,x,y){return m.projection==='iso'?{x:x/64+y/32,y:y/32-x/64}:{x:x/48,y:y/48}}
function screen(m,c,x,y){const p=project(m,x,y);return {x:p.x*c.zoom+c.x,y:p.y*c.zoom+c.y}}
function world(m,c,x,y){return inverse(m,(x-c.x)/c.zoom,(y-c.y)/c.zoom)}
function zoomAt(c,z,x,y){const old=c.zoom;c.zoom=clamp(z,.2,3);c.x=x-(x-c.x)*c.zoom/old;c.y=y-(y-c.y)*c.zoom/old}
function paint(m,l,x,y,v,n=1){const a=[];for(let dy=0;dy<n;dy++)for(let dx=0;dx<n;dx++){const i=cell(m,x+dx-Math.floor(n/2),y+dy-Math.floor(n/2));if(i>=0&&m[l][i]!==v){a.push([l,i,m[l][i],v]);m[l][i]=v}}return a}
function flood(m,l,x,y,v){const i=cell(m,x,y);if(i<0||m[l][i]===v)return [];const old=m[l][i],q=[i],a=[];m[l][i]=v;for(let k=0;k<q.length;k++){const j=q[k];a.push([l,j,old,v]);for(const [dx,dy] of [[1,0],[-1,0],[0,1],[0,-1]]){const p=cell(m,j%m.width+dx,Math.floor(j/m.width)+dy);if(p>=0&&m[l][p]===old){m[l][p]=v;q.push(p)}}}return a}
function apply(m,a,rev){for(const c of rev?[...a].reverse():a){if(c[0]==='spawn')m.spawn={...(rev?c[2]:c[3])};else m[c[0]][c[1]]=rev?c[2]:c[3]}}
function closest(ds,yaw){return ds.reduce((b,d)=>!b||Math.abs(((d.yaw-yaw+540)%360)-180)<Math.abs(((b.yaw-yaw+540)%360)-180)?d:b,null)}
function kind(n){n=String(n).toLowerCase();return /attack|атак|удар/.test(n)?'attack':/run|бег/.test(n)?'run':/walk|ходьб/.test(n)?'walk':/idle|ожидан|rest/.test(n)?'idle':'other'}
function frameAt(d,t,loop=true){if(!d?.frames?.length)return null;const i=Math.floor(Math.max(0,t)/Math.max(.001,d.frameDuration||.1));return d.frames[loop?i%d.frames.length:Math.min(i,d.frames.length-1)]}
g.PhoenixEngine={clamp,terrains,colors,objects,makeMap,validate,cell,blocked,stand,move,spawn,project,inverse,screen,world,zoomAt,paint,flood,apply,closest,kind,frameAt};
})(globalThis);