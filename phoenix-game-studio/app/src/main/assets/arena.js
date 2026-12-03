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
function prefs(raw){return {enabled:raw?.enabled===true,classKey:own(DATA.classes,raw?.classKey)?raw.classKey:'tank',starter:raw?.starter!==false,hpRestore:number(raw?.hpRestore,30,1,100000),mpRestore:number(raw?.mpRestore,30,1,100000),scrollCount:Math.floor(number(raw?.scrollCount,0,0,999))}}
function gearFor(cls,slot){return {id:'starter:'+cls+':'+slot,name:DATA.names[cls]?.[slot]||DATA.slots[slot].names[0],classKey:slot==='ring'?'all':cls,slot,rarity:'common',stats:{...DATA.starterStats[slot]},icon:DATA.slots[slot].icons[0]}}
function stats(p){const b=DATA.classes[p.classKey],v={hp:b.hp,mp:b.mp,atk:b.atk,def:b.def_,spd:b.spd,crit:b.crit};for(const it of Object.values(p.equipped))for(const [k,n]of Object.entries(it.stats))if(own(v,k))v[k]+=n;return v}
function create(raw){const c=prefs(raw),p={classKey:c.classKey,bag:[],equipped:{},books:{},ranks:{},potions:{hp:0,mp:0},scrolls:c.scrollCount,chest:c.starter,hp:0,mp:0};const v=stats(p);p.hp=v.hp;p.mp=v.mp;return p}
function openChest(p){if(!p.chest||p.bag.length+DATA.starterSlots.length>100)return false;const gear=DATA.starterSlots.map(s=>gearFor(p.classKey,s));p.bag.push(...gear);for(const id of DATA.skills[p.classKey])p.books[id]=(p.books[id]||0)+1;p.potions.hp=Math.min(999,p.potions.hp+100);p.potions.mp=Math.min(999,p.potions.mp+100);p.chest=false;return true}
function limitVitals(p){const v=stats(p);p.hp=clamp(p.hp,0,v.hp);p.mp=clamp(p.mp,0,v.mp)}
function equip(p,id){const i=p.bag.findIndex(it=>it.id===id);if(i<0)return false;const it=p.bag[i];if(it.classKey!=='all'&&it.classKey!==p.classKey)return false;const old=p.equipped[it.slot];p.bag.splice(i,1);if(old)p.bag.push(old);p.equipped[it.slot]=it;limitVitals(p);return true}
function unequip(p,slot){if(!own(p.equipped,slot)||p.bag.length>=100)return false;p.bag.push(p.equipped[slot]);delete p.equipped[slot];limitVitals(p);return true}
function potion(p,type,raw){if(type!=='hp'&&type!=='mp'||p.hp<=0||p.potions[type]<=0)return false;const v=stats(p),c=prefs(raw);if(p[type]>=v[type])return false;p.potions[type]--;p[type]=Math.min(v[type],p[type]+(type==='hp'?c.hpRestore:c.mpRestore));return true}
function learn(p,id,rng=Math.random){if(!DATA.skills[p.classKey].includes(id))return false;const rank=p.ranks[id]||0,rule=DATA.grimoireRules[rank];if(!rule||(p.books[id]||0)<rule.cost)return false;p.books[id]-=rule.cost;const ok=Number(rng())<rule.chance;if(ok)p.ranks[id]=rule.next;return ok}
function teleport(p,allowed,resolve){if(p.hp<=0||p.scrolls<1||!allowed||!resolve())return false;p.scrolls--;return true}
g.PhoenixArena={DATA,prefs,create,stats,openChest,equip,unequip,potion,learn,teleport};
})(globalThis);
