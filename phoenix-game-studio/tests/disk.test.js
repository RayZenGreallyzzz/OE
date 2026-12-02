'use strict';
require('../app/src/main/assets/engine.js');
const assert=require('node:assert/strict'),E=PhoenixEngine;
const files=new Map();let writes=0,reads=0,fail=false;
E.configureDisk({put(k,v){if(fail)return false;files.set(k,v);writes++;return true},get(k){reads++;return files.get(k)},remove(k){files.delete(k)}});
const m=E.makeSparseMap(128,128,'iso',5,1);
for(let i=0;i<4;i++){const x=i*32;m.terrain[x]=i+1;m.heightmap[x]=i+100;m.blend[x*4]=[0,100,2,155]}
assert.equal(E.sparseStats(m).disk,9);assert.equal(E.sparseStats(m).ramCold,0);assert(writes>=9);
assert.equal(m.terrain[0],1);assert(reads>0);assert.equal(E.vertex(m,0,0),100);
const packed=E.packChunks(m);const r=E.unpackChunks(packed.world,packed.records,true);assert.equal(r.terrain[96],4);assert.deepEqual(r.blend[0],[0,100,2,155]);
fail=true;const f=E.makeSparseMap(128,128,'iso',5,1);f.terrain[0]=1;f.terrain[32]=2;assert.equal(E.sparseStats(f).ramCold,1);assert.equal(f.terrain[0],1);
fail=false;E.disposeMap(m);E.disposeMap(r);E.disposeMap(f);assert.equal(files.size,0);E.configureDisk(null);
console.log('Disk adapter tests passed: eviction, reload, fallback, pack and disposal');