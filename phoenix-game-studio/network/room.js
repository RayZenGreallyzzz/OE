'use strict';
// Server-owned positions; no client clock, position or speed is accepted.
function createNetwork(E,raw,tokenFactory){
 const world=raw?.packed?.world;
 if(raw?.protocol!==1||!world||world.width>128||world.height>128||!['iso','top'].includes(world.projection))throw Error('Expected protocol 1, top/iso map up to 128×128');
 const map=E.unpackChunks(world,raw.packed.records,true),spawn=E.spawn(map);
 if(!spawn)throw Error('No walkable spawn');
 const roomLimit=8,playerLimit=Math.max(2,Math.min(16,Number.isInteger(raw.capacity)?raw.capacity:8)),rooms=new Map(),sessions=new Map();
 let clock=0,nextId=1;
 const fail=(message,status=400)=>{throw Object.assign(Error(message),{status})};
 const roomName=v=>typeof v==='string'&&/^[a-zA-Z0-9_-]{1,24}$/.test(v);
 const playerName=v=>typeof v==='string'?v.trim().replace(/[\u0000-\u001f\u007f]/g,'').slice(0,24):'';
 function join(room,name){if(!roomName(room)||!playerName(name))fail('Invalid room or name');let r=rooms.get(room);if(!r){if(rooms.size>=roomLimit)fail('Room limit',503);r=new Map();rooms.set(room,r)}if(r.size>=playerLimit)fail('Room full',409);const token=tokenFactory();if(typeof token!=='string'||token.length<16||sessions.has(token))fail('Session creation failed',503);const p={id:nextId++,name:playerName(name),room,x:spawn.x,y:spawn.y,yaw:0,action:'idle',actionTick:Math.round(clock*20),dx:0,dy:0,run:false,seq:-1,lastSeen:clock,lastInput:clock};r.set(p.id,p);sessions.set(token,p);return {token,id:p.id,room,capacity:playerLimit}}
 function session(token){const p=sessions.get(token);if(!p)fail('Session expired',401);return p}
 function snapshot(p){return {tick:Math.round(clock*20),room:p.room,players:[...rooms.get(p.room).values()].map(q=>({id:q.id,name:q.name,x:q.x,y:q.y,yaw:q.yaw,action:q.action,actionTick:q.actionTick}))}}
 function input(token,data){const p=session(token);if(!Number.isSafeInteger(data?.seq)||data.seq<=p.seq||!Number.isFinite(data.x)||!Number.isFinite(data.y)||Math.abs(data.x)>1||Math.abs(data.y)>1||typeof data.run!=='boolean')fail('Invalid or stale input');p.seq=data.seq;const n=Math.max(1,Math.hypot(data.x,data.y));p.dx=data.x/n;p.dy=data.y/n;p.run=data.run;p.lastInput=p.lastSeen=clock;return snapshot(p)}
 function leave(token){const p=sessions.get(token);if(!p)return false;sessions.delete(token);const r=rooms.get(p.room);r.delete(p.id);if(!r.size)rooms.delete(p.room);return true}
 function tick(){clock+=.05;for(const [token,p]of sessions){if(clock-p.lastSeen>15){leave(token);continue}const stale=clock-p.lastInput>.35,dx=stale?0:p.dx,dy=stale?0:p.dy;const q=E.inverse(map,dx,dy),len=Math.hypot(q.x,q.y),power=Math.min(1,Math.hypot(dx,dy)),speed=(p.run?4:2.3)*power,ox=p.x,oy=p.y;if(len>0){E.move(map,p,q.x/len*speed*.05,q.y/len*speed*.05);p.yaw=(Math.atan2(-dx,dy)*180/Math.PI+360)%360}const next=Math.hypot(p.x-ox,p.y-oy)>1e-7?(p.run?'run':'walk'):'idle';if(next!==p.action){p.action=next;p.actionTick=Math.round(clock*20)}}}
 return {join,input,leave,tick,map:()=>raw.packed,stats:()=>({rooms:rooms.size,players:sessions.size}),capacity:playerLimit}
}
if(typeof module!=='undefined')module.exports={createNetwork};