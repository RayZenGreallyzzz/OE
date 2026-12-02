'use strict';
require('../app/src/main/assets/engine.js');
const assert=require('node:assert/strict'),E=PhoenixEngine;
const m=E.makeMap(24,24,'iso',1),old=JSON.stringify(m);
const gesture=new Map(),changes=E.blendDab(m,5,5,2,3,.6,.75,gesture);
assert(changes.length>0);E.validate(m);assert.equal(E.blocked(m,5,5),false);
assert.equal(E.blendDab(m,5,5,2,3,.6,.75,gesture).length,0);
const center=E.blendWeights(m,E.blendIndex(m,20,20));assert.deepEqual(center,[0,102,3,153]);
assert(E.tileWeights(m,4,4));assert(E.tileWeights(m,5,5));assert.deepEqual(E.affectedBlendTiles(m,E.blendIndex(m,20,20)),[100,101,124,125]);
const painted=JSON.stringify(m);assert.deepEqual(E.validate(JSON.parse(painted)),m);
E.apply(m,changes,true);assert.equal(JSON.stringify(m),old);E.apply(m,changes,false);assert.equal(JSON.stringify(m),painted);
const erase=E.blendDab(m,5,5,3,0,1,0,new Map(),true);assert(Object.keys(m.blend).length===0);E.apply(m,erase,true);assert.deepEqual(E.blendWeights(m,E.blendIndex(m,20,20)),center);
const legacy=E.makeMap();legacy.version=1;delete legacy.blend;E.validate(legacy);assert.equal(legacy.version,2);assert.deepEqual(legacy.blend,{});
for(let i=0;i<1000;i++){const a=E.combineWeights([0,255],[i%20,255],i/999),b=E.combineWeights(a,[19,255],.33);assert.equal(b.filter((_,j)=>j%2===1).reduce((a,b)=>a+b,0),255)}
const micro=E.makeMap(24,24,'iso',.05);assert(E.blendDab(micro,1.5,1.5,1,2,1,0,new Map()).length>0);assert.equal(E.blendDab(micro,1,1,.01,2,1,0,new Map()).length,0);
const boundary=E.makeMap();boundary.terrain[1]=2;assert.deepEqual(E.blendSample(boundary,.99,.5),[0,255]);assert.deepEqual(E.blendSample(boundary,1.01,.5),[2,255]);assert.equal(E.blendDab(boundary,10,10,2,0,1,0,new Map()).length,0);
const bad=E.makeMap();bad.blend[0]=[0,254];assert.throws(()=>E.validate(bad));console.log('Blend tests passed: migration, normalization, gesture, undo/redo, edge invalidation, erase, collision independence, round-trip, micro brush');
