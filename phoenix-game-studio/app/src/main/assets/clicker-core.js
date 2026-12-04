'use strict';
(function(g){
const MAX=1000000000000, MAX_LEVEL=100;
const int=(v,d,min,max)=>Number.isFinite(v)?Math.min(max,Math.max(min,Math.floor(v))):d;
const text=(v,d,n=40)=>typeof v==='string'&&v.trim()?Array.from(v.trim()).slice(0,n).join(''):d;
const kinds=['tap','income','energy'],MAX_CARDS=12;
const image=(v,max=120000)=>typeof v==='string'&&v.length<=max&&/^data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/]+={0,2}$/.test(v)?v:'';
function cards(raw){const list=[],seen=new Set();for(const v of Array.isArray(raw)?raw.slice(0,MAX_CARDS):[]){if(!v||typeof v.id!=='string'||!/^c(?:[1-9]|1[0-2])$/.test(v.id)||seen.has(v.id))continue;seen.add(v.id);list.push({id:v.id,name:text(v.name,'Улучшение '+v.id,40),description:text(v.description,'',120),icon:text(v.icon,'⭐',8),image:image(v.image),effect:['tap','income','energy','regen'].includes(v.effect)?v.effect:'income',price:int(v.price,100,1,MAX),amount:int(v.amount,1,1,100000),growth:int(v.growth,150,101,300),maxLevel:int(v.maxLevel,100,1,MAX_LEVEL),pay:v.pay==='gems'?'gems':'coins'})}return list}
function definitions(c){return [...kinds.map(k=>({id:k,...c.upgrades[k],effect:k,pay:'coins',maxLevel:MAX_LEVEL,icon:'',image:'',description:''})),...c.cards]}
function definition(c,id){return definitions(c).find(v=>v.id===id)}

const DAY=86400000,day=n=>Math.floor(n/DAY);
function progression(raw){raw=raw&&typeof raw==='object'?raw:{};return {enabled:raw.enabled===true,gemsName:text(raw.gemsName,'Кристаллы',24),gemsStart:int(raw.gemsStart,0,0,MAX),dailyCoins:int(raw.dailyCoins,100,0,MAX),dailyGems:int(raw.dailyGems,1,0,MAX),tapGoal:int(raw.tapGoal,50,1,100000),tapReward:int(raw.tapReward,5,0,MAX),buyGoal:int(raw.buyGoal,3,1,1500),buyReward:int(raw.buyReward,5,0,MAX)}}
const freshDaily=d=>({day:d,taps:0,buys:0,login:false,tap:false,buy:false});
function syncDay(s,now){const d=day(now);if(d>s.daily.day)s.daily=freshDaily(d)}
function wallet(c,s,d){return c.progression.enabled&&d?.pay==='gems'?'gems':'balance'}
function funds(c,s,id){return s[wallet(c,s,definition(c,id))]}
function reward(s,k,n){s[k]=Math.min(MAX,s[k]+n)}
const achievements=[{id:'a1',name:'100 тапов',kind:'taps',goal:100,gems:5},{id:'a2',name:'1000 тапов',kind:'taps',goal:1000,gems:20},{id:'a3',name:'10 покупок',kind:'buys',goal:10,gems:10}];
function claim(c,s,id,now){if(!c.progression.enabled||!Number.isSafeInteger(now)||now<s.last)return false;advance(c,s,now);const d=s.daily,q=c.progression;if(id==='login'&&!d.login){d.login=true;reward(s,'balance',q.dailyCoins);reward(s,'gems',q.dailyGems);return true}if(id==='tap'&&!d.tap&&d.taps>=q.tapGoal){d.tap=true;reward(s,'gems',q.tapReward);return true}if(id==='buy'&&!d.buy&&d.buys>=q.buyGoal){d.buy=true;reward(s,'gems',q.buyReward);return true}const a=achievements.find(a=>a.id===id);if(a&&!s.earned[a.id]&&s.lifetime[a.kind]>=a.goal){s.earned[a.id]=true;reward(s,'gems',a.gems);return true}return false}
function config(raw={}){
 raw=raw&&typeof raw==='object'?raw:{};
 const upgrades={};
 for(const [k,name,price,amount] of [['tap','Сила тапа',50,1],['income','Пассивный доход',100,1],['energy','Запас энергии',75,20]]){
  const v=raw.upgrades?.[k];upgrades[k]={name:text(v?.name,name),price:int(v?.price,price,1,MAX),amount:int(v?.amount,amount,1,100000),growth:int(v?.growth,150,101,300)};
 }
 return {version:1,title:text(raw.title,'Phoenix Clicker',60),currency:text(raw.currency,'Монеты',24),icon:text(raw.icon,'🔥',8),start:int(raw.start,0,0,MAX),tap:int(raw.tap,1,1,100000),energy:int(raw.energy,100,1,1000000),regen:int(raw.regen,1,0,100000),income:int(raw.income,0,0,100000),offlineHours:int(raw.offlineHours,8,0,24),upgrades,cards:cards(raw.cards),progression:progression(raw.progression),heroImage:image(raw.heroImage,420000),accent:/^#[0-9a-f]{6}$/i.test(raw.accent)?raw.accent:'#76438f'};
}
function stats(c,s){const v={tap:c.tap,income:c.income,energy:c.energy,regen:c.regen};for(const d of definitions(c))v[d.effect]+=int(s.levels[d.id],0,0,d.maxLevel)*d.amount;return v}
function create(c,now=Date.now()){return {version:1,balance:c.start,gems:c.progression.enabled?c.progression.gemsStart:0,daily:freshDaily(day(int(now,0,0,Number.MAX_SAFE_INTEGER))),lifetime:{taps:0,buys:0},earned:{},energy:c.energy,levels:Object.fromEntries(definitions(c).map(d=>[d.id,0])),last:int(now,0,0,Number.MAX_SAFE_INTEGER),lastTap:-100,coinRemainder:0,energyRemainder:0}}
function restore(c,raw,now=Date.now()){const s=create(c,now);if(raw?.version!==1)return s;for(const d of definitions(c))s.levels[d.id]=int(raw.levels?.[d.id],0,0,d.maxLevel);s.balance=int(raw.balance,c.start,0,MAX);s.energy=int(raw.energy,c.energy,0,stats(c,s).energy);s.last=int(raw.last,s.last,0,Number.MAX_SAFE_INTEGER);s.lastTap=int(raw.lastTap,-100,-100,Number.MAX_SAFE_INTEGER);s.gems=c.progression.enabled?int(raw.gems,0,0,MAX):0;s.daily=freshDaily(day(s.last));if(raw.daily?.day===day(s.last)){for(const k of ['taps','buys'])s.daily[k]=int(raw.daily[k],0,0,MAX);for(const k of ['login','tap','buy'])s.daily[k]=raw.daily[k]===true}for(const k of ['taps','buys'])s.lifetime[k]=int(raw.lifetime?.[k],0,0,MAX);for(const a of achievements)if(raw.earned?.[a.id]===true)s.earned[a.id]=true;s.coinRemainder=int(raw.coinRemainder,0,0,999);s.energyRemainder=int(raw.energyRemainder,0,0,999);return s}
function advance(c,s,now,offline=false){
 now=int(now,s.last,0,Number.MAX_SAFE_INTEGER);if(now<=s.last)return s;
 const elapsed=now-s.last,ms=Math.min(elapsed,(offline?c.offlineHours*3600:86400)*1000),v=stats(c,s);s.last=now;syncDay(s,now);
 // All quantities are bounded integers; preserve fractions between updates.
 const add=v.income*ms+s.coinRemainder,regen=v.regen*ms+s.energyRemainder;
 s.balance=Math.min(MAX,s.balance+Math.floor(add/1000));s.coinRemainder=s.balance===MAX?0:add%1000;
 s.energy=Math.min(v.energy,s.energy+Math.floor(regen/1000));s.energyRemainder=s.energy===v.energy?0:regen%1000;return s
}
function tap(c,s,now){if(!Number.isFinite(now)||now<s.last||now-s.lastTap<100)return false;advance(c,s,now);if(s.energy<1||s.balance>=MAX)return false;s.energy--;s.balance=Math.min(MAX,s.balance+stats(c,s).tap);s.lastTap=now;if(c.progression.enabled){reward(s.daily,'taps',1);reward(s.lifetime,'taps',1)}return true}
function cost(c,s,k){const d=definition(c,k);if(!d||s.levels[k]>=d.maxLevel)return null;return Math.min(MAX,Math.ceil(d.price*Math.pow(d.growth/100,s.levels[k])))}
function buy(c,s,k,now){if(!definition(c,k)||!Number.isFinite(now)||now<s.last)return false;advance(c,s,now);const n=cost(c,s,k),w=wallet(c,s,definition(c,k));if(n===null||s[w]<n)return false;s[w]-=n;s.levels[k]++;if(c.progression.enabled){reward(s.daily,'buys',1);reward(s.lifetime,'buys',1)}return true}
function key(c){const str=JSON.stringify(c);let h=2166136261;for(let i=0;i<str.length;i++)h=Math.imul(h^str.charCodeAt(i),16777619);return 'phoenix-clicker-v1-'+(h>>>0).toString(16)}
const api={MAX,MAX_LEVEL,MAX_CARDS,kinds,definitions,achievements,claim,funds,config,stats,create,restore,advance,tap,cost,buy,key};g.PhoenixClicker=api;if(typeof module!=='undefined')module.exports=api;
})(globalThis);