(function(g){'use strict';
const DATA={
  "source": {
    "repo": "RayZenGreallyzzz/ppa-phoenixpixarena",
    "commit": "6a2bc90bfad8451f4d5ae201414ccd6d7de09bbb",
    "warning": "Class values recovered from diagnostic snapshot, not rebuilt current V645 client; starter fallback stats from newbie-chest-runtime.js."
  },
  "classes": {
    "tank": {
      "name": "Страж",
      "type": "Ближний бой",
      "attackMode": "melee",
      "hp": 260,
      "mp": 20,
      "atk": 12,
      "def_": 34,
      "spd": 2,
      "atkSpd": 0.95,
      "range": 95,
      "crit": 3,
      "dodge": 3,
      "critDmg": 180
    },
    "barbarian": {
      "name": "Берсерк",
      "type": "Ближний бой",
      "attackMode": "melee",
      "hp": 150,
      "mp": 30,
      "atk": 20,
      "def_": 12,
      "spd": 3.5,
      "atkSpd": 1.2,
      "range": 105,
      "crit": 10,
      "dodge": 3,
      "critDmg": 180
    },
    "paladin": {
      "name": "Паладин",
      "type": "Ближний бой",
      "attackMode": "melee",
      "hp": 170,
      "mp": 100,
      "atk": 14,
      "def_": 18,
      "spd": 3.2,
      "atkSpd": 1.05,
      "range": 100,
      "crit": 10,
      "dodge": 3,
      "critDmg": 180
    },
    "gnome": {
      "name": "Гном-канонир",
      "type": "Дальний бой",
      "attackMode": "cannon",
      "hp": 130,
      "mp": 50,
      "atk": 30,
      "def_": 10,
      "spd": 2,
      "atkSpd": 1,
      "range": 360,
      "crit": 5,
      "dodge": 3,
      "critDmg": 180
    },
    "archer": {
      "name": "Лучник",
      "type": "Дальний бой",
      "attackMode": "ranged",
      "hp": 90,
      "mp": 80,
      "atk": 16,
      "def_": 6,
      "spd": 4,
      "atkSpd": 1.45,
      "range": 420,
      "crit": 15,
      "dodge": 3,
      "critDmg": 180
    },
    "mage": {
      "name": "Маг",
      "type": "Дальний бой",
      "attackMode": "magic",
      "hp": 70,
      "mp": 150,
      "atk": 25,
      "def_": 4,
      "spd": 2.5,
      "atkSpd": 0.95,
      "range": 390,
      "crit": 5,
      "dodge": 3,
      "critDmg": 180
    },
    "assassin": {
      "name": "Ассасин",
      "type": "Ближний бой",
      "attackMode": "melee",
      "hp": 100,
      "mp": 60,
      "atk": 15,
      "def_": 5,
      "spd": 4.5,
      "atkSpd": 1.55,
      "range": 95,
      "crit": 20,
      "dodge": 3,
      "critDmg": 180
    },
    "priest": {
      "name": "Жрец",
      "type": "Поддержка",
      "attackMode": "ranged",
      "hp": 110,
      "mp": 140,
      "atk": 10,
      "def_": 8,
      "spd": 2.8,
      "atkSpd": 1,
      "range": 330,
      "crit": 5,
      "dodge": 3,
      "critDmg": 180
    }
  },
  "names": {
    "tank": {
      "weapon": "Булава стража",
      "helmet": "Шлем стража",
      "armor": "Кираса стража",
      "gloves": "Перчатки стража",
      "ring": "Кольцо стража",
      "legs": "Поножи стража",
      "boots": "Сапоги стража"
    },
    "paladin": {
      "weapon": "Меч паладина",
      "helmet": "Шлем паладина",
      "armor": "Доспех паладина",
      "gloves": "Перчатки паладина",
      "ring": "Кольцо паладина",
      "legs": "Поножи паладина",
      "boots": "Сапоги паладина"
    },
    "barbarian": {
      "weapon": "Скрещённые топоры берсерка",
      "helmet": "Шлем берсерка",
      "armor": "Доспех берсерка",
      "gloves": "Перчатки берсерка",
      "ring": "Кольцо берсерка",
      "legs": "Поножи берсерка",
      "boots": "Сапоги берсерка"
    },
    "mage": {
      "weapon": "Посох мага",
      "helmet": "Головной убор мага",
      "armor": "Мантия мага",
      "gloves": "Перчатки мага",
      "ring": "Кольцо мага",
      "legs": "Поножи мага",
      "boots": "Сапоги мага"
    },
    "priest": {
      "weapon": "Посох жреца",
      "helmet": "Шлем жреца",
      "armor": "Одеяние жреца",
      "gloves": "Перчатки жреца",
      "ring": "Кольцо жреца",
      "legs": "Поножи жреца",
      "boots": "Сапоги жреца"
    },
    "archer": {
      "weapon": "Лук лучника",
      "helmet": "Капюшон лучника",
      "armor": "Куртка лучника",
      "gloves": "Перчатки лучника",
      "ring": "Кольцо лучника",
      "legs": "Поножи лучника",
      "boots": "Сапоги лучника"
    },
    "assassin": {
      "weapon": "Скрещённые кинжалы ассасина",
      "helmet": "Капюшон ассасина",
      "armor": "Доспех ассасина",
      "gloves": "Перчатки ассасина",
      "ring": "Кольцо ассасина",
      "legs": "Поножи ассасина",
      "boots": "Сапоги ассасина"
    },
    "gnome": {
      "weapon": "Ручная пушка канонира",
      "helmet": "Шлем канонира",
      "armor": "Броня канонира",
      "gloves": "Перчатки канонира",
      "ring": "Кольцо канонира",
      "legs": "Поножи канонира",
      "boots": "Сапоги канонира"
    }
  },
  "slots": {
    "weapon": {
      "icons": [
        "🗡️",
        "⚔️",
        "🔥",
        "🪓",
        "🔨"
      ],
      "names": [
        "Оружие"
      ]
    },
    "helmet": {
      "icons": [
        "⛑️",
        "🪖",
        "👑"
      ],
      "names": [
        "Шлем"
      ]
    },
    "armor": {
      "icons": [
        "🥋",
        "🛡️",
        "🧥"
      ],
      "names": [
        "Броня"
      ]
    },
    "gloves": {
      "icons": [
        "🧤"
      ],
      "names": [
        "Перчатки"
      ]
    },
    "ring": {
      "icons": [
        "💍",
        "🔮"
      ],
      "names": [
        "Кольцо"
      ]
    },
    "necklace": {
      "icons": [
        "📿"
      ],
      "names": [
        "Ожерелье",
        "Амулет"
      ]
    },
    "legs": {
      "icons": [
        "👖",
        "🦿"
      ],
      "names": [
        "Поножи"
      ]
    },
    "boots": {
      "icons": [
        "🥾",
        "👢"
      ],
      "names": [
        "Сапоги"
      ]
    }
  },
  "rarities": {
    "common": "#a7adb5",
    "uncommon": "#42c868",
    "rare": "#4a9eff",
    "epic": "#b45cff",
    "legendary": "#ffb020"
  },
  "skills": {
    "tank": [
      "tank_shield_bash",
      "tank_taunt",
      "tank_iron_wall",
      "tank_crushing_strike"
    ],
    "barbarian": [
      "barb_blood_split",
      "barb_furious_charge",
      "barb_battle_frenzy",
      "barb_death_whirl"
    ],
    "paladin": [
      "pal_righteous_strike",
      "pal_holy_shield",
      "pal_light_cleanse",
      "pal_smite_wicked"
    ],
    "gnome": [
      "gnome_explosive_shot",
      "gnome_buckshot",
      "gnome_powder_barrel",
      "gnome_aimed_volley"
    ],
    "archer": [
      "arch_piercing_shot",
      "arch_arrow_rain",
      "arch_hunter_net",
      "arch_aimed_shot"
    ],
    "mage": [
      "mage_fireball",
      "mage_frost_flash",
      "mage_chain_lightning",
      "mage_teleport"
    ],
    "assassin": [
      "assa_shadow_dash",
      "assa_death_cross",
      "assa_smoke_screen",
      "assa_shadow_sentence"
    ],
    "priest": [
      "priest_healing_light",
      "priest_holy_barrier",
      "priest_heaven_smite",
      "priest_divine_rebirth"
    ]
  },
  "rows": {
    "tank": 0,
    "paladin": 1,
    "barbarian": 2,
    "assassin": 3,
    "gnome": 4,
    "archer": 5,
    "mage": 6,
    "priest": 7
  },
  "cols": {
    "weapon": 0,
    "helmet": 1,
    "armor": 2,
    "legs": 3,
    "gloves": 4,
    "boots": 5
  },
  "statKeys": {
    "weapon": [
      "atk",
      "crit"
    ],
    "helmet": [
      "def",
      "hp"
    ],
    "armor": [
      "def",
      "hp"
    ],
    "gloves": [
      "def"
    ],
    "ring": [
      "crit",
      "atk"
    ],
    "necklace": [
      "hp",
      "mp"
    ],
    "legs": [
      "def",
      "spd"
    ],
    "boots": [
      "spd",
      "def"
    ]
  },
  "starterSlots": [
    "weapon",
    "helmet",
    "armor",
    "gloves",
    "ring",
    "legs",
    "boots"
  ],
  "starterStats": {
    "weapon": {
      "atk": 4,
      "crit": 1
    },
    "helmet": {
      "def": 3,
      "hp": 13
    },
    "armor": {
      "def": 3,
      "hp": 13
    },
    "gloves": {
      "def": 3
    },
    "ring": {
      "crit": 1,
      "atk": 4
    },
    "legs": {
      "def": 3,
      "spd": 0.4
    },
    "boots": {
      "spd": 0.4,
      "def": 3
    }
  },
  "grimoireRules": [
    {
      "cost": 1,
      "chance": 1,
      "next": 1
    },
    {
      "cost": 2,
      "chance": 0.45,
      "next": 2
    },
    {
      "cost": 4,
      "chance": 0.4,
      "next": 3
    }
  ],
  "consumables": [
    {
      "id": "hp",
      "name": "Малое зелье HP",
      "kind": "potion"
    },
    {
      "id": "mp",
      "name": "Малое зелье MP",
      "kind": "potion"
    },
    {
      "id": "portalStone",
      "name": "Свиток телепорта",
      "kind": "scroll"
    }
  ]
};

const clamp=(v,a,b)=>Math.max(a,Math.min(b,v)),own=(o,k)=>Object.prototype.hasOwnProperty.call(o,k);
function number(v,def,min,max){return typeof v==='number'&&Number.isFinite(v)?clamp(v,min,max):def}
DATA.skillNames=Object.fromEntries(["tank","barbarian","paladin","gnome","archer","mage","assassin","priest"].flatMap((k,i)=>DATA.skills[k].map((id,j)=>[id,[["Удар щитом","Провокация","Железная стена","Сокрушающий удар"],["Кровавый раскол","Яростный рывок","Боевое бешенство","Вихрь смерти"],["Праведный удар","Священный щит","Светлое очищение","Кара нечестивых"],["Взрывной выстрел","Картечь","Бочка с порохом","Прицельный залп"],["Пронизывающий выстрел","Град стрел","Охотничья сеть","Меткий выстрел"],["Огненный шар","Ледяная вспышка","Цепная молния","Телепорт"],["Теневой рывок","Крест смерти","Дымовая завеса","Теневой приговор"],["Исцеляющий свет","Священный барьер","Кара небес","Божественное возрождение"]][i][j]])));
DATA.enhancement={normal:[0,43,35,27,19,12,7,3],rune:[0,55,47,40,33,27,23,19],bonus:[0,.06,.14,.24,.36,.50,.68,.90]};
function prefs(raw){return {enemyEnabled:raw?.enemyEnabled!==false,enemyHp:Math.round(number(raw?.enemyHp,100,10,100000)),enemyAttack:number(raw?.enemyAttack,12,0,10000),enemyDefense:number(raw?.enemyDefense,8,0,10000),enabled:raw?.enabled===true,classKey:own(DATA.classes,raw?.classKey)?raw.classKey:'tank',starter:raw?.starter!==false,hpRestore:number(raw?.hpRestore,30,1,100000),mpRestore:number(raw?.mpRestore,30,1,100000),scrollCount:Math.floor(number(raw?.scrollCount,0,0,999))}}
function gearFor(cls,slot){return {id:'starter:'+cls+':'+slot,name:DATA.names[cls]?.[slot]||DATA.slots[slot].names[0],classKey:slot==='ring'?'all':cls,slot,rarity:'common',stats:{...DATA.starterStats[slot]},icon:DATA.slots[slot].icons[0]}}
function stats(p){const b=DATA.classes[p.classKey],v={hp:b.hp,mp:b.mp,atk:b.atk,def:b.def_,spd:b.spd,crit:b.crit};for(const it of Object.values(p.equipped))for(const [k,n]of Object.entries(it.stats))if(own(v,k))v[k]+=n;return v}
function create(raw){const c=prefs(raw),p={classKey:c.classKey,bag:[],equipped:{},books:{},ranks:{},potions:{hp:0,mp:0},scrolls:c.scrollCount,chest:c.starter,hp:0,mp:0,gold:0,xp:0,kills:0,serial:0,stones:{normal:0,premium:0,rune:0},time:0,cooldowns:{},pending:null,shieldUntil:0,furyUntil:0,combatUntil:0,enemy:null,notice:''};const v=stats(p);p.hp=v.hp;p.mp=v.mp;return p}
function openChest(p){if(!p.chest||p.bag.length+DATA.starterSlots.length>100)return false;const gear=DATA.starterSlots.map(s=>gearFor(p.classKey,s));p.bag.push(...gear);for(const id of DATA.skills[p.classKey])p.books[id]=(p.books[id]||0)+1;p.potions.hp=Math.min(999,p.potions.hp+100);p.potions.mp=Math.min(999,p.potions.mp+100);p.chest=false;return true}
function limitVitals(p){const v=stats(p);p.hp=clamp(p.hp,0,v.hp);p.mp=clamp(p.mp,0,v.mp)}
function equip(p,id){const i=p.bag.findIndex(it=>it.id===id);if(i<0)return false;const it=p.bag[i];if(it.classKey!=='all'&&it.classKey!==p.classKey)return false;const old=p.equipped[it.slot];p.bag.splice(i,1);if(old)p.bag.push(old);p.equipped[it.slot]=it;limitVitals(p);return true}
function unequip(p,slot){if(!own(p.equipped,slot)||p.bag.length>=100)return false;p.bag.push(p.equipped[slot]);delete p.equipped[slot];limitVitals(p);return true}
function potion(p,type,raw){if(type!=='hp'&&type!=='mp'||p.hp<=0||p.potions[type]<=0)return false;const v=stats(p),c=prefs(raw);if(p[type]>=v[type])return false;p.potions[type]--;p[type]=Math.min(v[type],p[type]+(type==='hp'?c.hpRestore:c.mpRestore));return true}
function learn(p,id,rng=Math.random){if(!DATA.skills[p.classKey].includes(id))return false;const rank=p.ranks[id]||0,rule=DATA.grimoireRules[rank];if(!rule||(p.books[id]||0)<rule.cost)return false;p.books[id]-=rule.cost;const ok=Number(rng())<rule.chance;if(ok)p.ranks[id]=rule.next;return ok}
function teleport(p,allowed,resolve){if(p.hp<=0||p.scrolls<1||!allowed||!resolve())return false;p.scrolls--;return true}

const PROFILES={tank:[['strike',1.5,5,4],['taunt',1,3,6],['shield',1,5,10],['strike',2.1,7,8]],barbarian:[['strike',1.7,5,4],['dash',1.4,5,6],['fury',1,7,10],['strike',2.3,8,8]],paladin:[['strike',1.6,8,4],['shield',1,12,10],['heal',.3,15,8],['strike',2.2,18,8]],gnome:[['shot',1.6,8,4],['shot',1.4,6,3],['shot',2.2,14,9],['shot',2,12,7]],archer:[['shot',1.5,8,4],['shot',1.8,12,7],['slow',.8,8,6],['shot',2.1,14,8]],mage:[['shot',1.8,12,4],['slow',1.3,14,6],['shot',2.2,20,8],['dash',0,18,8]],assassin:[['dash',1.4,8,5],['strike',1.8,10,5],['shield',1,12,9],['strike',2.3,18,8]],priest:[['heal',.4,15,5],['shield',1,18,9],['shot',1.7,16,6],['revive',.5,25,20]]};
function skillInfo(p,id){const i=DATA.skills[p.classKey].indexOf(id);if(i<0)return null;const [effect,power,mana,cooldown]=PROFILES[p.classKey][i];return {id,name:DATA.skillNames[id],effect,power,mana,cooldown}}
function rangeMeters(p){return clamp(DATA.classes[p.classKey].range/50,1.8,8.4)}
function distance(a,b,m){return Math.hypot(a.x-b.x,a.y-b.y)*m}
function damage(atk,def,mult=1){return Math.max(1,Math.round(atk*mult*100/(100+Math.max(0,def))))}
function remaining(p,id){return Math.max(0,(p.cooldowns[id]||0)-p.time)}
function ready(p,id){return remaining(p,id)<=1e-9&&!p.pending}
function makeEnemy(raw,at){const c=prefs(raw);return {x:at.x,y:at.y,home:{...at},hp:c.enemyHp,maxHp:c.enemyHp,atk:c.enemyAttack,def:c.enemyDefense,next:0,slowUntil:0,respawnAt:0,hitUntil:0}}
function placeEnemy(p,at,raw){p.enemy=at&&prefs(raw).enemyEnabled?makeEnemy(raw,at):null}
function targetOK(p,actor,range,env){const t=p.enemy;return !!(t&&t.hp>0&&distance(actor,t,env.cellMeters)<=range&&env.clear(actor,t))}
function reward(p,rng){p.kills++;p.gold+=10;p.xp+=20;p.stones.normal++;if(p.kills%3===0)p.stones.premium++;if(p.kills%5===0)p.stones.rune++;const ids=DATA.skills[p.classKey],id=ids[(p.kills-1)%ids.length];p.books[id]=Math.min(999,(p.books[id]||0)+1);if(p.bag.length<100){const slot=DATA.starterSlots[clamp(Math.floor(rng()*7),0,6)],it=gearFor(p.classKey,slot);it.id='drop:'+ ++p.serial;it.rarity=p.kills%5===0?'rare':p.kills%3===0?'uncommon':'common';const mul=it.rarity==='rare'?2:it.rarity==='uncommon'?1.5:1;for(const k of Object.keys(it.stats))it.stats[k]=Math.round(it.stats[k]*mul*100)/100;p.bag.push(it)}p.notice='Победа! +20 XP · +10 золота · камень · гримуар'}
function begin(p,id,actor,env,duration){if(!p||!actor||!ready(p,id))return false;const base=DATA.classes[p.classKey],v=stats(p),skill=id==='basic'?null:skillInfo(p,id);
if(id!=='basic'&&(!skill||!p.ranks[id])){p.notice='Сначала изучите гримуар';return false}
if(p.hp<=0&&skill?.effect!=='revive'){p.notice='Герой погиб';return false}if(skill&&p.mp<skill.mana){p.notice='Недостаточно маны';return false}
const effect=skill?.effect||'strike',range=effect==='shot'||effect==='slow'?Math.max(6,rangeMeters(p)):rangeMeters(p),self=['shield','heal','fury','revive'].includes(effect),dash=effect==='dash';
if(effect==='revive'&&p.hp>0){p.notice='Доступно после смерти';return false}
if(!self&&!(dash&&skill.power===0)&&!targetOK(p,actor,dash?Math.max(6,range):range,env)){p.notice='Цель вне дистанции или за препятствием';return false}
if(dash){env.dash(actor,skill.power===0?null:p.enemy,Math.min(4,rangeMeters(p)+2));if(skill.power>0&&!targetOK(p,actor,range,env)){p.notice='Рывок перекрыт';return false}}
if(skill)p.mp-=skill.mana;p.cooldowns[id]=p.time+(skill?skill.cooldown:1/base.atkSpd);p.pending={id,effect,power:(skill?.power??1)*(skill?1+.2*((p.ranks[id]||1)-1):1),range,at:p.time+clamp(duration*.4,.06,1.5),atk:v.atk,crit:v.crit,critDmg:base.critDmg};p.notice=skill?.name||'Атака';if(!self)p.combatUntil=p.time+3;return true}
function advance(p,actor,env,dt,rng=Math.random){if(!p||!actor)return false;p.time+=clamp(dt,0,.1);let changed=false,t=p.enemy;const hit=p.pending;
if(hit&&p.time>=hit.at){p.pending=null;const v=stats(p);if(hit.effect==='revive'&&p.hp<=0){p.hp=Math.max(1,Math.round(v.hp*hit.power));p.notice='Возрождение';changed=true}
else if(p.hp>0){if(hit.effect==='heal'){p.hp=Math.min(v.hp,p.hp+Math.round(v.hp*hit.power));p.notice='Исцеление'}else if(hit.effect==='shield'){p.shieldUntil=p.time+5;p.notice='Защита на 5 сек.'}else if(hit.effect==='fury'){p.furyUntil=p.time+5;p.notice='Усиление на 5 сек.'}else if(hit.effect==='dash'&&!hit.power){p.notice='Рывок'}else if(targetOK(p,actor,hit.range,env)){const crit=rng()<clamp(hit.crit/100,0,1),mul=hit.power*(crit?hit.critDmg/100:1)*(p.furyUntil>p.time?1.4:1),value=damage(hit.atk,t.def,mul);t.hp=Math.max(0,t.hp-value);t.hitUntil=p.time+.22;p.notice=(crit?'Крит: ':'Урон: ')+value;p.combatUntil=p.time+3;if(hit.effect==='slow')t.slowUntil=p.time+3;if(hit.effect==='taunt')t.next=Math.max(t.next,p.time+.5);if(!t.hp){t.respawnAt=p.time+5;reward(p,rng)}}else p.notice='Промах: цель вышла из зоны';changed=true}}
if(!t)return changed;if(t.hp<=0){if(p.time>=t.respawnAt){const q=env.enemySpawn(actor,t.home);if(q){p.enemy=makeEnemy({enemyHp:t.maxHp,enemyAttack:t.atk,enemyDefense:t.def},q);changed=true}else t.respawnAt=p.time+1}return changed}if(p.hp<=0)return changed;
const dist=distance(actor,t,env.cellMeters);if(dist<=10&&dist>1.15)env.chase(t,actor,(t.slowUntil>p.time?.7:1.6)*dt);
if(distance(actor,t,env.cellMeters)<=1.5&&env.clear(t,actor)&&p.time>=t.next){t.next=p.time+1.15;p.combatUntil=p.time+3;const v=stats(p),n=t.atk===0?0:damage(t.atk,v.def,p.shieldUntil>p.time?.45:1);p.hp=Math.max(0,p.hp-n);p.notice=p.hp?'Получено урона: '+n:'Герой погиб';if(!p.hp)p.pending=null;changed=true}return changed}
function revive(p){const v=stats(p);p.hp=v.hp;p.mp=v.mp;p.pending=null;p.cooldowns={};p.shieldUntil=p.furyUntil=p.combatUntil=0;p.notice='Возрождение на старте'}
function enhancementInfo(p,id,mode){const it=p.bag.find(i=>i.id===id);if(!it||!['normal','premium','normal_rune','premium_rune'].includes(mode))return null;const target=(it.enh||0)+1,stone=mode.startsWith('premium')?'premium':'normal',rune=mode.endsWith('_rune'),ok=target<=7&&!(stone==='normal'&&target>=6)&&p.stones[stone]>0&&(!rune||p.stones.rune>0);return {it,target,stone,rune,ok,chance:(rune?DATA.enhancement.rune:DATA.enhancement.normal)[target]||0}}
function applyEnhancement(it){const b=it.enhBaseStats||(it.enhBaseStats={...it.stats}),mul=1+DATA.enhancement.bonus[it.enh||0];it.stats={};for(const [k,n]of Object.entries(b))it.stats[k]=['atk','def','hp','mp','spdFlat'].includes(k)?Math.round(n*mul):Math.round(n*mul*100)/100}
function enhance(p,id,mode,rng=Math.random){const q=enhancementInfo(p,id,mode);if(!q?.ok)return {ok:false,result:'blocked'};const {it,target,stone,rune,chance}=q;p.stones[stone]--;if(rune)p.stones.rune--;if(rng()*100<chance){it.enh=target;applyEnhancement(it);return {ok:true,result:'success'}}if(stone==='premium')return {ok:false,result:'protected'};if(it.rarity==='epic'||it.rarity==='legendary'){it.enh=Math.max(0,(it.enh||0)-1);applyEnhancement(it);return {ok:false,result:'rollback'}}p.bag.splice(p.bag.indexOf(it),1);return {ok:false,result:'destroyed'}}

g.PhoenixArena={DATA,prefs,create,stats,openChest,equip,unequip,potion,learn,teleport,skillInfo,rangeMeters,damage,remaining,ready,placeEnemy,begin,advance,revive,enhancementInfo,enhance};
})(globalThis);
