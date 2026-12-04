'use strict';
require('../app/src/main/assets/engine.js');require('../app/src/main/assets/arena.js');const assert=require('node:assert/strict'),E=PhoenixEngine,A=PhoenixArena;
const cfg=E.platformSettings({enabled:true,combat:true}),m=E.makeSparseMap(16,16,'side',1);
assert(E.platformCombatEnabled(E.playerSettings({platformer:cfg}),{enabled:true}));assert(!E.platformCombatEnabled(E.playerSettings({platformer:{enabled:true}}),{enabled:true}));assert(E.platformCombatEnabled(E.playerSettings(),{enabled:true}));assert(!E.platformCombatEnabled(E.playerSettings({platformer:cfg}),{enabled:false}));
for(let x=0;x<16;x++)m.collision[10*m.width+x]=1;for(let y=5;y<10;y++)m.collision[y*m.width+8]=1;
const actor={x:4,y:9.8},p=A.create({classKey:'mage'});A.placeEnemies(p,[{x:2,y:4,type:'normal'}],{enemyHp:50,enemyAttack:0,enemySpeed:3});const mob=p.enemies[0],env={cellMeters:1,clear:()=>true,enemySpawn:()=>null,stepMob:(m0,a,dt,chase,time)=>{E.platformMobStep(m,m0,a,cfg,dt,chase,time);return true},chase:()=>{throw Error('2D chase should not run')},mobAction:m=>m.grounded?'idle':'fall',dash:()=>{}};
for(let i=0;i<180;i++){A.advance(p,actor,env,1/60,()=>.99);assert(E.stand(m,mob.x,mob.y))}assert(mob.grounded);assert(Math.abs(mob.y-9.82)<.001);assert(mob.x>2);
actor.x=12;for(let i=0;i<240;i++){A.advance(p,actor,env,1/60,()=>.99);assert(mob.x<7.821);assert(E.stand(m,mob.x,mob.y))}
const body=E.platformBody(m,{x:6,y:9.8}),hero={x:6,y:9.8};E.platformDash(m,hero,body,100,4);assert(hero.x<7.821);assert.equal(hero.x,body.x);assert.equal(hero.y,body.y);
const zones=E.logicSettings({enabled:true,zones:[{id:'z1',x:2,y:2,w:2,h:2,hazardDamage:25,hazardInterval:.5},{id:'z2',x:2,y:2,w:1,h:1,hazardDamage:5,hazardInterval:2}]}).zones,t=Object.create(null),q={x:2.5,y:2.5};
assert.equal(E.hazardHit(zones,q,t,0).damage,30);assert.equal(E.hazardHit(zones,q,t,.1),null);assert.equal(E.hazardHit(zones,q,t,.5).damage,25);assert.equal(E.hazardHit(zones,{x:9,y:9},t,1),null);
const hp=p.hp;assert(A.hazardDamage(p,5));assert.equal(p.hp,hp-5);assert(A.hazardDamage(p,100000));assert.equal(p.hp,0);assert(!A.hazardDamage(p,1));A.revive(p);assert(p.hp>0);

const fighter=A.create({classKey:'mage'}),f={x:2,y:9.8},target={x:3,y:9.8,type:'boss'};A.placeEnemies(fighter,[target],{enemyTemplates:{boss:{enemyHp:10,enemyDefense:0,enemyAttack:0,enemySpeed:0,enemyRespawn:0}}});const combatEnv={...env,clear:()=>true,onKill:(enemy)=>assert.equal(enemy.type,'boss')};assert(A.begin(fighter,'basic',f,combatEnv,.2));for(let i=0;i<30;i++)A.advance(fighter,f,combatEnv,1/60,()=>.99);assert.equal(fighter.kills,1);assert.equal(fighter.bossKills,1);assert.equal(fighter.enemies[0].hp,0);assert.equal(fighter.enemies[0].respawnAt,Infinity);
const speed=E.platformSettings({enabled:true,combat:true});const mob2={x:2,y:9.8,speed:0,slowUntil:0};for(let i=0;i<30;i++)E.platformMobStep(m,mob2,{x:5,y:9.8},speed,1/60,true,i/60);assert.equal(mob2.x,2);assert(mob2.grounded);
console.log('Platform combat and hazard tests passed');