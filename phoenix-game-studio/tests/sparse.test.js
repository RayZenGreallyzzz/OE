'use strict';
require('../app/src/main/assets/engine.js');
const assert=require('node:assert/strict'),E=PhoenixEngine;
const m=E.makeSparseMap(512,512,'iso',5,2);
assert.equal(E.sparseStats(m).hot,0);assert.equal(E.sparseStats(m).cold,0);
assert.equal(m.terrain[511*512+511],0);assert.equal(E.vertex(m,512,512),0);assert.equal(E.sparseStats(m).hot,0);
for(let i=0;i<16;i++){const x=i*32,y=i*32;m.terrain[y*m.width+x]=2;m.heightmap[y*(m.width+1)+x]=i+1;m.blend[E.blendIndex(m,x*4,y*4)]=[0,100,2,155]}
const st=E.sparseStats(m);assert(st.hot<=6);assert(st.cold>=42);assert(st.evictions>=42);
for(let i=0;i<16;i++){const x=i*32,y=i*32;assert.equal(m.terrain[y*m.width+x],2);assert.equal(E.vertex(m,x,y),i+1);assert.deepEqual(m.blend[E.blendIndex(m,x*4,y*4)],[0,100,2,155])}
assert(E.sparseStats(m).loads>0);
const snap=m.heightmap.slice();m.heightmap[0]=99;assert.equal(snap[0],1);m.heightmap[0]=1;
const edge=E.blendIndex(m,512*4,512*4);m.blend[edge]=[3,255];m.heightmap[512*(513)+512]=-500;assert.equal(E.vertex(m,512,512),-500);
const packed=E.packChunks(m),r=E.unpackChunks(packed.world,packed.records,true);assert(E.isSparse(r.terrain));assert.equal(E.vertex(r,512,512),-500);assert.deepEqual(r.blend[edge],[3,255]);assert.equal(r.terrain[0],2);
const b=E.blendDab(r,32,32,1,4,.5,.5,new Map());assert(b.length>0);const saved=E.packChunks(r);E.apply(r,b,true);E.apply(r,b,false);const canon=p=>p.records.map(c=>({id:c.id,cells:c.cells.slice().sort((a,b)=>a[1]-b[1]||a[0]-b[0]),heights:c.heights.slice().sort((a,b)=>a[1]-b[1]||a[0]-b[0]),blend:c.blend.slice().sort((a,b)=>a[1]-b[1]||a[0]-b[0])})).sort((a,b)=>a.id.localeCompare(b.id));assert.deepEqual(canon(E.packChunks(r)),canon(saved));
const layout=E.chunkLayout(m);assert.equal(layout.length,256);assert.deepEqual(E.chunkBounds(m,layout[0]),{min:0,max:2});assert.deepEqual(E.chunkBounds(m,layout[15]),{min:0,max:0});
const n=E.makeSparseMap(32,32,'iso',1);n.heightmap[32*33+32]=50;const grown=E.expandMap(n,65,65);assert(E.isSparse(grown.heightmap));assert.equal(E.vertex(grown,32,32),50);
const invalid=JSON.parse(JSON.stringify(packed));invalid.records[0].cells[0][2]=256;assert.throws(()=>E.unpackChunks(invalid.world,invalid.records,true));
delete m.blend[edge];assert.equal(m.blend[edge],undefined);E.validate(m);
console.log('Sparse tests passed: virtual empty pages, eviction, hydration, edges, snapshot, pack/unpack, validation, expansion');