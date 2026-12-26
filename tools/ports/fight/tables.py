#!/usr/bin/env python3
"""Writes made-up tables for the battle in fight/slice/Main.java: tables.py DIR.

Every card in them is invented. The names of flags and columns are the ones that the program looks up."""
import json, os, sys

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
ID = [30]
HEAD = {"version": "17.456.261213", "content_sha": "0" * 40}


def write(name, of):
    json.dump({"table": name, **HEAD, **of}, open(f"{OUT}/{name}.json", "w"), indent=1)


def table(name, cls, rows):
    ID[0] += 1
    out = {}
    for i, (n, c) in enumerate(rows.items()):
        columns = {**({} if name == "game_object_filters" else {"Name": n}), **c}
        out[n] = {"index": i, "class": cls, "global_id": ID[0] * 1000000 + i, "columns": columns}
    write(name, {"id": ID[0], "rows": out})


def actions(all):
    write("actions", {"actions": {
        n: {"class": f"Logic{c}Data", "ClassType": c, "fields": {"ClassType": c, **f}} for n, (c, f) in all.items()}})


actions({"King_Slot":("ActionChampionAbilityData",{})})
table('game_tags','LogicGameTagData',{n:{} for n in ['DASHING', 'CHARGING', 'ATTACKING', 'NO_MOVE', 'NO_DASH', 'NO_ATTACK', 'LOCK_TARGET', 'NO_SPAWNTIMER', 'NO_CHECKCOLLISIONS', 'NO_CHECKAVOIDANCE', 'NO_BUFFS', 'NO_PUSHED_BY_ENEMY', 'INACTIVE', 'ACTIVATING', 'HAS_SHIELD', 'HIDDEN', 'ABILITY_DISABLED', 'BUILDING_DEATH_SPAWN_FIND_LOCATION', 'ABILITY_POSTPONED', 'NO_SUMMON', 'NO_SPECIAL_ATTACK', 'HAS_CAPTURE', 'COMBAT_DISABLED', 'FORCE_IS_GROUND', 'NO_PUSHBACK', 'NO_DAMAGE', 'NO_GIANTBUFFER_CHEF_ENCHANTMENT', 'FORCE_IS_AIR', 'CAPTURED', 'DISABLE_PHYSICAL_INTERACTIONS_WITH_OBJECTS', 'CASTING_ABILITY', 'ABILITY_CASTED', 'UNTARGETABLE', 'NO_PUSHED_BY_ALLY', 'AVOIDANCE_AS_OBSTACLE', 'ABILITY_COOLDOWN_PAUSED', 'WARP', 'NO_CLONE', 'NO_MOVE_ALLOW_ATTRACT', 'IGNORE_RANGE_EXTENSION_TO_KEEP_TARGET', 'UNKILLABLE']})
table('spawn_groups','LogicSpawnGroupData',{'King_PrincessTowers':{"Objects":[{"Data":"BigTower","x":18,"y":6},{"Data":"SmallTower","x":7,"y":13},{"Data":"SmallTower","x":29,"y":13}]}})
table('support_cards','LogicSupportCardData',{'Towers':{"SpawnGroup":"King_PrincessTowers","SummonerAction":""}})
def flags(*n): return {x:{"BooleanValue":True} for x in n}
def numbers(**n): return {k:{"NumberValue":v} for k,v in n.items()}
table('globals','LogicGlobalData',{**flags("ALLOW_AOE_ATTACKS_WITHOUT_TARGET"),**numbers(LOGIC_BATTLE_START_COOLDOWN=2000,MAX_DEFLECTION_TIMES=2,MAX_MANA=10,PROTECTION_CAP_PERCENTAGE=80,MIRROR_EVO_LEVEL_OFFSET=1,MIRROR_LEVEL_OFFSET=1,TOURNAMENT_MAX_EXP_LEVEL=11,DOUBLEDEFLECT_SPELL_MIN_DISTANCE=1000),'SUMMONER_CHAMPION_ABILITY_ACTION':{"TextValue":"King_Slot"}})
table('rarities','LogicRarityData',{'Common':{"LevelCount":15,"RelativeLevel":0,"PowerLevelMultiplier":[100+10*i for i in range(20)]}})
walker={"Rarity":"Common","Hitpoints":600,"Damage":90,"HitSpeed":1100,"LoadTime":500,"Range":1200,"SightRange":5500,"Speed":60,"Mass":6,"CollisionRadius":500,"DeployTime":1000,"AttacksGround":True}
slinger={**walker,"Hitpoints":300,"Damage":0,"Range":5000,"Projectile":"Pebble","AttacksAir":True}
table('characters','LogicCharacterData',{'Walker':walker,'Slinger':slinger,
 'RamRunner':{**walker,"Hitpoints":1200,"Damage":200,"Speed":90,"TargetOnlyBuildings":True,"Mass":10},
 'Kite':{**walker,"Hitpoints":800,"Damage":150,"FlyingHeight":2000,"AttacksAir":True,"Range":2500},
 'Mountain':{**walker,"Hitpoints":3000,"Damage":180,"Speed":45,"TargetOnlyBuildings":True,"Mass":18,"HitSpeed":1500,"CollisionRadius":750}})
tower={"Rarity":"Common","IsBuilding":True,"HitSpeed":900,"LoadTime":300,"Range":7000,"SightRange":7000,"CollisionRadius":1000,"AttacksGround":True,"AttacksAir":True,"Damage":70}
table('buildings','LogicBuildingData',{'BigTower':{**tower,"IsSummoner":True,"Hitpoints":2400,"CollisionRadius":1400},'SmallTower':{**tower,"Hitpoints":1500},'WalkerHut':{"Rarity":"Common","IsBuilding":True,"Hitpoints":900,"LifeTime":30000,"CollisionRadius":1000,"DeployTime":1000,"SpawnCharacter":"Walker","SpawnNumber":2,"SpawnInterval":500,"SpawnPauseTime":9000,"SpawnStartTime":1000}})
table('variables','LogicVariableData',{'V':{}})
table('game_modes','LogicGameModeData',{'Ladder':{"BattleTimeline":"Usual"}})
table('battle_timelines','LogicBattleTimelineData',{'Usual':{"StartingElixir":5,"SectionLength":[180,60],"SectionType":["Normal","Overtime"],"SectionFlags":[0,1],"ElixirRateLength":[120,120],"ElixirFullBarMS":[28000,14000],"ElixirRateVisible":[1,2],"ElixirNotifyChange":[False,True],"NextSpellCooldownLength":[240],"NextSpellCooldownMS":[1000],"EventTime":[]}})
table('locations','LogicLocationData',{'Field':{"EndScreenDelay":3000}})
card={"Rarity":"Common"}
table('spells_characters','LogicSpellCharacterData',{
 'Walkers':{**card,"ManaCost":3,"SummonCharacter":"Walker","SummonNumber":3,"SummonRadius":700},
 'Slingers':{**card,"ManaCost":3,"SummonCharacter":"Slinger","SummonNumber":2,"SummonRadius":600},
 'Ram':{**card,"ManaCost":4,"SummonCharacter":"RamRunner"},
 'Flyer':{**card,"ManaCost":4,"SummonCharacter":"Kite"},
 'Giant':{**card,"ManaCost":5,"SummonCharacter":"Mountain"},
})
table('spells_buildings','LogicSpellBuildingData',{'Hut':{**card,"ManaCost":5,"SummonCharacter":"WalkerHut"}})
table('spells_other','LogicSpellOtherData',{'Rocks':{**card,"ManaCost":4,"Projectile":"RockThrow","Radius":2500,"CanDeployOnEnemySide":True},'Mist':{**card,"ManaCost":2,"AreaEffectObject":"MistCloud","Radius":2500,"CanDeployOnEnemySide":True}})
table('spells_evolved','LogicSpellEvolvedData',{})
table('spells_hero_form','LogicSpellHeroFormData',{})
table('card_groups','LogicCardGroupData',{})
table('projectiles','LogicProjectileData',{
 'Pebble':{"Rarity":"Common","Speed":600,"Damage":80,"Homing":True},
 'RockThrow':{"Rarity":"Common","Speed":400,"Damage":300,"Radius":2500,"AoeToGround":True,"AoeToAir":True},
})
table('area_effect_objects','LogicAreaEffectObjectData',{'MistCloud':{"Rarity":"Common","LifeDuration":1000,"Radius":2500,"HitSpeed":250,"Buff":"Damp","BuffTime":500,"Filter":"Foes","Damage":{"BaseDamage":60,"TowerDamage":20}}})
table("character_buffs","LogicCharacterBuffData",{"Damp":{"Rarity":"Common","SpeedMultiplier":-30,"HitSpeedMultiplier":-20}})
table('character_abilities','LogicAbilityData',{})
table('damage_types','LogicDamageTypeData',{})
table('target_resolvers','LogicTargetResolverData',{})
table("game_object_filters","LogicFilterData",{"Foes":{"MatchTeamEnemy":True,"MatchTypeCharacters":True,"MatchTypeBuildings":True}})
table('shapes','LogicShapeData',{})
