'use strict';
require('../app/src/main/assets/arena.js');
const assert=require('node:assert/strict'),A=PhoenixArena;
assert.equal(Object.keys(A.DATA.classes).length,8);
for(const key of Object.keys(A.DATA.classes)){const p=A.create({classKey:key});assert.equal(A.stats(p).hp,A.DATA.classes[key].hp);assert(A.openChest(p));assert.equal(p.bag.length,7);assert.equal(Object.keys(p.books).length,4);assert.equal(p.potions.hp,100);assert.equal(p.potions.mp,100);assert.equal(A.openChest(p),false);const it=p.bag[0],atk=A.stats(p).atk;assert(A.equip(p,it.id));assert.equal(A.stats(p).atk,atk+4);assert(A.unequip(p,it.slot));assert.equal(A.stats(p).atk,atk);p.hp=1;assert(A.potion(p,'hp',{hpRestore:30}));assert.equal(p.hp,31);assert.equal(p.potions.hp,99);const skill=A.DATA.skills[key][0];assert(A.learn(p,skill,()=>0));assert.equal(p.ranks[skill],1);assert.equal(p.books[skill],0);assert.equal(A.learn(p,skill,()=>0),false);p.scrolls=1;assert.equal(A.teleport(p,false,()=>true),false);assert.equal(p.scrolls,1);assert(A.teleport(p,true,()=>true));assert.equal(p.scrolls,0)}
const p=A.create({classKey:'mage'});p.bag=Array(95).fill({});assert.equal(A.openChest(p),false);assert.equal(p.chest,true);
assert.equal(A.prefs({classKey:'__proto__'}).classKey,'tank');
console.log('Pix Arena offline adapter tests passed');