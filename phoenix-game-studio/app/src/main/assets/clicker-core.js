'use strict';
(function(g){
const MAX=1000000000000, MAX_LEVEL=100;
const int=(v,d,min,max)=>Number.isFinite(v)?Math.min(max,Math.max(min,Math.floor(v))):d;
const text=(v,d,n=40)=>typeof v==='string'&&v.trim()?Array.from(v.trim()).slice(0,n).join(''):d;
const kinds=['tap','income','energy'],MAX_CARDS=12;
const image=(v,max=120000)=>typeof v==='string'&&v.length<=max&&/^data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/]+={0,2}$/.test(v)?v:'';
function cards(raw){const list=[],seen=new Set();for(const v of Array.isArray(raw)?raw.slice(0,MAX_CARDS):[]){if(!v||typeof v.id!=='string'||!/^c(?:[1-9]|1[0-2])$/.test(v.id)||seen.has(v.id))continue;seen.add(v.id);list.push({id:v.id,name:text(v.name,'Улучшение '+v.id,40),description:text(v.description,'',120),icon:text(v.icon,'⭐',8),image:image(v.image),effect:['tap','income','energy','regen'].includes(v.effect)?v.effect:'income',price:int(v.price,100,1,MAX),amount:int(v.amount,1,1,100000),growth:int(v.growth,150,101,300),maxLevel:int(v.maxLevel,100,1,MAX_LEVEL)})}return list}
function definitions(c){return [...kinds.map(k=>({id:k,...c.upgrades[k],effect:k,maxLevel:MAX_LEVEL,icon:'',image:'',description:''})),...c.cards]}
function definition(c,id){return definitions(c).find(v=>v.id===id)}

function config(raw={}){
 raw=raw&&typeof raw==='object'?raw:{};
 const upgrades={};
 for(const [k,name,price,amount] of [['tap','Сила тапа',50,1],['income','Пассивный доход',100,1],['energy','Запас энергии',75,20]]){
  const v=raw.upgrades?.[k];upgrades[k]={name:text(v?.name,name),price:int(v?.price,price,1,MAX),amount:int(v?.amount,amount,1,100000),growth:int(v?.growth,150,101,300)};
 }
 return {version:1,title:text(raw.title,'Phoenix Clicker',60),currency:text(raw.currency,'Монеты',24),icon:text(raw.icon,'🔥',8),start:int(raw.start,0,0,MAX),tap:int(raw.tap,1,1,100000),energy:int(raw.energy,100,1,1000000),regen:int(raw.regen,1,0,100000),income:int(raw.income,0,0,100000),offlineHours:int(raw.offlineHours,8,0,24),upgrades,cards:cards(raw.cards),heroImage:image(raw.heroImage,420000),accent:/^#[0-9a-f]{6}$/i.test(raw.accent)?raw.accent:'#76438f'};
}
function stats(c,s){const v={tap:c.tap,income:c.income,energy:c.energy,regen:c.regen};for(const d of definitions(c))v[d.effect]+=int(s.levels[d.id],0,0,d.maxLevel)*d.amount;return v}
function create(c,now=Date.now()){return {version:1,balance:c.start,energy:c.energy,levels:Object.fromEntries(definitions(c).map(d=>[d.id,0])),last:int(now,0,0,Number.MAX_SAFE_INTEGER),lastTap:-100,coinRemainder:0,energyRemainder:0}}
function restore(c,raw,now=Date.now()){const s=create(c,now);if(raw?.version!==1)return s;for(const d of definitions(c))s.levels[d.id]=int(raw.levels?.[d.id],0,0,d.maxLevel);s.balance=int(raw.balance,c.start,0,MAX);s.energy=int(raw.energy,c.energy,0,stats(c,s).energy);s.last=int(raw.last,s.last,0,Number.MAX_SAFE_INTEGER);s.lastTap=int(raw.lastTap,-100,-100,Number.MAX_SAFE_INTEGER);s.coinRemainder=int(raw.coinRemainder,0,0,999);s.energyRemainder=int(raw.energyRemainder,0,0,999);return s}
function advance(c,s,now,offline=false){
 now=int(now,s.last,0,Number.MAX_SAFE_INTEGER);if(now<=s.last)return s;
 const elapsed=now-s.last,ms=Math.min(elapsed,(offline?c.offlineHours*3600:86400)*1000),v=stats(c,s);s.last=now;
 // All quantities are bounded integers; preserve fractions between updates.
 const add=v.income*ms+s.coinRemainder,regen=v.regen*ms+s.energyRemainder;
 s.balance=Math.min(MAX,s.balance+Math.floor(add/1000));s.coinRemainder=s.balance===MAX?0:add%1000;
 s.energy=Math.min(v.energy,s.energy+Math.floor(regen/1000));s.energyRemainder=s.energy===v.energy?0:regen%1000;return s
}
function tap(c,s,now){if(!Number.isFinite(now)||now<s.last||now-s.lastTap<100)return false;advance(c,s,now);if(s.energy<1||s.balance>=MAX)return false;s.energy--;s.balance=Math.min(MAX,s.balance+stats(c,s).tap);s.lastTap=now;return true}
function cost(c,s,k){const d=definition(c,k);if(!d||s.levels[k]>=d.maxLevel)return null;return Math.min(MAX,Math.ceil(d.price*Math.pow(d.growth/100,s.levels[k])))}
function buy(c,s,k,now){if(!definition(c,k)||!Number.isFinite(now)||now<s.last)return false;advance(c,s,now);const n=cost(c,s,k);if(n===null||s.balance<n)return false;s.balance-=n;s.levels[k]++;return true}
function key(c){const str=JSON.stringify(c);let h=2166136261;for(let i=0;i<str.length;i++)h=Math.imul(h^str.charCodeAt(i),16777619);return 'phoenix-clicker-v1-'+(h>>>0).toString(16)}
const api={MAX,MAX_LEVEL,MAX_CARDS,kinds,definitions,config,stats,create,restore,advance,tap,cost,buy,key};g.PhoenixClicker=api;if(typeof module!=='undefined')module.exports=api;
})(globalThis);