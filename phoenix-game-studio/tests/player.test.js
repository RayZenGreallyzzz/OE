'use strict';
require('../app/src/main/assets/engine.js');
const assert=require('node:assert/strict'),E=PhoenixEngine;
assert.deepEqual(E.joystickVector(0,0,100),{x:0,y:0,power:0,run:false});
assert.equal(E.joystickVector(10,0,100).power,0);
assert.equal(E.joystickVector(100,0,100).run,true);
assert.equal(E.joystickVector(50,0,100).run,false);
for(let a=0;a<360;a++){const rad=a*Math.PI/180,v=E.joystickVector(Math.cos(rad)*150,Math.sin(rad)*150,100);assert(Math.abs(Math.hypot(v.x,v.y)-1)<1e-8);assert(v.run)}
const h={actions:[{kind:'attack'},{kind:'walk'}]};assert.equal(E.actorAnimation(h,'idle').kind,'walk');assert.equal(E.actorAnimation(h,'run').kind,'walk');assert.equal(E.actorAnimation(h,'attack').kind,'attack');assert.equal(E.actorAnimation(null,'idle'),null);
const m=E.makeSparseMap(24,24);assert(E.walkable(m,5.25,5.5));m.collision[5*m.width+5]=1;assert.equal(E.walkable(m,5.25,5.5),false);
console.log('Player tests passed: analog deadzone, 360 directions, sprint threshold, fallback and spawn collision');