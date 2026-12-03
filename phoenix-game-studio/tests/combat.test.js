'use strict';
require('../app/src/main/assets/arena.js');
const assert=require('node:assert/strict'),A=PhoenixArena;
const actor={x:0,y:0},env={cellMeters:1,clear:()=>true,dash:()=>{},chase:()=>{},enemySpawn:()=>({x:1,y:0})},step=(p,n=6)=>{for(let i=0;i<n;i++)A.advance(p,actor,env,.1,()=>.99)};
for(const cls of Object.keys(A.DATA.classes)){const p=A.create({classKey:cls});assert(A.openChest(p));for(const id of A.DATA.skills[cls]){assert(A.skillInfo(p,id).name);assert(A.learn(p,id,()=>0));assert.equal(p.ranks[id],1)}}
const p=A.create({classKey:'tank'});A.placeEnemy(p,{x:1,y:0},{enemyHp:10,enemyAttack:0});assert(A.begin(p,'basic',actor,env,.5));assert.equal(p.enemy.hp,10);assert(!A.begin(p,'basic',actor,env,.5));step(p);assert.equal(p.enemy.hp,0);assert.equal(p.kills,1);assert.equal(p.gold,10);assert.equal(p.stones.normal,1);assert.equal(p.bag.length,1);step(p,60);assert(p.enemy.hp>0);assert.equal(p.kills,1);
A.placeEnemy(p,{x:100,y:0},{});assert(!A.begin(p,'basic',actor,env,.5));assert.equal(p.pending,null);
A.placeEnemy(p,{x:1,y:0},{enemyHp:100,enemyAttack:0});assert(A.openChest(p));const skill=A.DATA.skills.tank[0];assert(!A.begin(p,skill,actor,env,.5));assert(A.learn(p,skill,()=>0));const mp=p.mp;assert(A.begin(p,skill,actor,env,.5));assert(p.mp<mp);step(p);assert(p.enemy.hp<100);assert(A.remaining(p,skill)>0);assert(!A.begin(p,skill,actor,env,.5));
const it=p.bag.find(x=>x.slot==='weapon');p.stones.normal=10;p.stones.premium=10;p.stones.rune=10;
for(let i=1;i<=5;i++){assert(A.enhance(p,it.id,'normal',()=>0).ok);assert.equal(it.enh,i)}
assert(!A.enhancementInfo(p,it.id,'normal').ok);assert(A.enhance(p,it.id,'premium_rune',()=>0).ok);assert.equal(it.enh,6);assert(A.enhance(p,it.id,'premium',()=>0).ok);assert.equal(it.enh,7);assert(!A.enhancementInfo(p,it.id,'premium').ok);assert.equal(it.stats.atk,Math.round(it.enhBaseStats.atk*1.9));
const q=p.bag.find(x=>x!==it);assert.equal(A.enhance(p,q.id,'premium',()=>.99).result,'protected');assert(p.bag.includes(q));assert.equal(A.enhance(p,q.id,'normal',()=>.99).result,'destroyed');assert(!p.bag.includes(q));
p.hp=1;A.placeEnemy(p,{x:1,y:0},{enemyAttack:999});step(p,1);assert.equal(p.hp,0);assert(!A.begin(p,'basic',actor,env,.5));A.revive(p);assert.equal(p.hp,A.stats(p).hp);
console.log('Combat and enhancement tests passed');