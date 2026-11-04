"""Seed initial 15 Battle Creatures with elements, combat roles, skills and evolution paths."""

from typing import Optional
from sqlalchemy.orm import Session
from app.database.session import SessionLocal
from app.models.battle_pet import BattleSpeciesCatalog, ElementType, CombatRole

INITIAL_BATTLE_SPECIES = [
    # 5 Starters
    BattleSpeciesCatalog(
        id="ember_wolf",
        name="Ember Wolf",
        title="Crimson Blaze Predator",
        description="A ferocious wolf enveloped in wild flames. Excels at swift physical lunges and burning strike assaults.",
        element=ElementType.FIRE,
        role=CombatRole.ATTACKER,
        is_starter=True,
        base_hp=520,
        base_atk=92,
        base_def=48,
        base_spd=75,
        base_crit_rate=0.10,
        skills=[
            {"id": "flame_fang", "name": "Flame Fang", "type": "basic", "power": 45, "cd": 0, "desc": "Bites enemy with blazing teeth."},
            {"id": "inferno_burst", "name": "Inferno Burst", "type": "skill", "power": 85, "cd": 2, "desc": "Releases an explosive fiery blast."},
            {"id": "solar_howl", "name": "Solar Howl Ultimate", "type": "ultimate", "power": 140, "cd": 4, "desc": "Howls to scorch all foes with radiant sunfire."},
        ],
        evolution_line=["Ember Wolf", "Inferno Wolf", "Solar Fenrir"],
        asset_bundle_id="ember_wolf_v1",
    ),
    BattleSpeciesCatalog(
        id="moss_golem",
        name="Moss Golem",
        title="Ancient Granite Guardian",
        description="A colossal earthen sentinel clad in living moss and vines. High endurance, absorbing blows for the team.",
        element=ElementType.EARTH,
        role=CombatRole.TANK,
        is_starter=True,
        base_hp=750,
        base_atk=65,
        base_def=85,
        base_spd=40,
        base_crit_rate=0.03,
        skills=[
            {"id": "stone_slam", "name": "Stone Slam", "type": "basic", "power": 40, "cd": 0, "desc": "Slams fist into enemy."},
            {"id": "earthen_bastion", "name": "Earthen Bastion", "type": "skill", "power": 30, "cd": 3, "desc": "Grants high protective shield and fortifies armor."},
            {"id": "tectonic_cataclysm", "name": "Tectonic Cataclysm", "type": "ultimate", "power": 110, "cd": 4, "desc": "Shatters earth to stun and crush opponents."},
        ],
        evolution_line=["Moss Golem", "Ancient Guardian", "Earth Titan"],
        asset_bundle_id="moss_golem_v1",
    ),
    BattleSpeciesCatalog(
        id="storm_hawk",
        name="Storm Hawk",
        title="Lightning Gale Raider",
        description="A raptor crowned with crackling thunder. Strikes with supersonic velocity and electrifying criticals.",
        element=ElementType.LIGHTNING,
        role=CombatRole.ASSASSIN,
        is_starter=True,
        base_hp=460,
        base_atk=98,
        base_def=42,
        base_spd=95,
        base_crit_rate=0.15,
        skills=[
            {"id": "volt_talons", "name": "Volt Talons", "type": "basic", "power": 50, "cd": 0, "desc": "Quick electrical slash."},
            {"id": "lightning_dive", "name": "Lightning Dive", "type": "skill", "power": 90, "cd": 2, "desc": "Dives from skies with shockwave impact."},
            {"id": "tempest_vortex", "name": "Tempest Vortex", "type": "ultimate", "power": 150, "cd": 4, "desc": "Summons lightning maelstrom."},
        ],
        evolution_line=["Storm Hawk", "Thunder Roc", "Tempest Phoenix"],
        asset_bundle_id="storm_hawk_v1",
    ),
    BattleSpeciesCatalog(
        id="frost_serpent",
        name="Frost Serpent",
        title="Glacial Coil Dominator",
        description="Slithers from frozen abysses. Freezes targets in permafrost, slowing turn speeds and crippling attacks.",
        element=ElementType.ICE,
        role=CombatRole.CONTROLLER,
        is_starter=True,
        base_hp=540,
        base_atk=80,
        base_def=60,
        base_spd=65,
        base_crit_rate=0.08,
        skills=[
            {"id": "ice_shard", "name": "Ice Shard", "type": "basic", "power": 45, "cd": 0, "desc": "Hurls sharp icy needle."},
            {"id": "permafrost_prison", "name": "Permafrost Prison", "type": "skill", "power": 70, "cd": 3, "desc": "Freezes target to prevent next action."},
            {"id": "blizzard_wipeout", "name": "Blizzard Wipeout", "type": "ultimate", "power": 125, "cd": 4, "desc": "Sweeps field with absolute zero blizzard."},
        ],
        evolution_line=["Frost Serpent", "Glacier Wyrm", "Eternal Ice Dragon"],
        asset_bundle_id="frost_serpent_v1",
    ),
    BattleSpeciesCatalog(
        id="bloom_guardian",
        name="Bloom Guardian",
        title="Verdant Life Tender",
        description="A mystical flora fairy. Heals allies, purifies negative debuffs and empowers team stats with natural essence.",
        element=ElementType.NATURE,
        role=CombatRole.SUPPORT,
        is_starter=True,
        base_hp=580,
        base_atk=60,
        base_def=58,
        base_spd=68,
        base_crit_rate=0.05,
        skills=[
            {"id": "petal_strike", "name": "Petal Strike", "type": "basic", "power": 40, "cd": 0, "desc": "Throws sharp jade petals."},
            {"id": "spring_dew_heal", "name": "Spring Dew Heal", "type": "skill", "power": 0, "cd": 2, "desc": "Restores 35% HP to lowest ally."},
            {"id": "sanctuary_rebirth", "name": "Sanctuary Rebirth", "type": "ultimate", "power": 80, "cd": 4, "desc": "Heals whole team and grants regeneration aura."},
        ],
        evolution_line=["Bloom Guardian", "Lotus Archon", "World Tree Deity"],
        asset_bundle_id="bloom_guardian_v1",
    ),

    # 10 Additional Battle Creatures
    BattleSpeciesCatalog(
        id="shadow_abyss_tiger",
        name="Shadow Tiger",
        title="Nightfall Reaver",
        description="Stalks the void shadows, striking with stealth claws and blinding dark matter.",
        element=ElementType.DARK,
        role=CombatRole.ASSASSIN,
        is_starter=False,
        base_hp=490,
        base_atk=96,
        base_def=45,
        base_spd=88,
        base_crit_rate=0.18,
        skills=[{"id": "void_claw", "name": "Void Claw", "type": "basic", "power": 50}],
        evolution_line=["Shadow Tiger", "Nether Stalker"],
        asset_bundle_id="shadow_tiger_v1",
    ),
    BattleSpeciesCatalog(
        id="flame_drake",
        name="Flame Drake",
        title="Volcanic Wyvern",
        description="A winged draconian spewing relentless rivers of magma.",
        element=ElementType.FIRE,
        role=CombatRole.ATTACKER,
        is_starter=False,
        base_hp=600,
        base_atk=94,
        base_def=62,
        base_spd=60,
        base_crit_rate=0.10,
        skills=[{"id": "magma_breath", "name": "Magma Breath", "type": "basic", "power": 55}],
        evolution_line=["Flame Drake", "Pyroclastic Overlord"],
        asset_bundle_id="flame_drake_v1",
    ),
    BattleSpeciesCatalog(
        id="coral_leviathan",
        name="Coral Leviathan",
        title="Tidecaller Behemoth",
        description="A colossal sea creature commanding whirlpools and tidal waves.",
        element=ElementType.WATER,
        role=CombatRole.TANK,
        is_starter=False,
        base_hp=780,
        base_atk=62,
        base_def=80,
        base_spd=45,
        base_crit_rate=0.04,
        skills=[{"id": "tidal_surge", "name": "Tidal Surge", "type": "basic", "power": 45}],
        evolution_line=["Coral Leviathan", "Deep Ocean Sovereign"],
        asset_bundle_id="coral_leviathan_v1",
    ),
    BattleSpeciesCatalog(
        id="crystal_rhino",
        name="Crystal Rhino",
        title="Diamond Horn Fortress",
        description="Armor forged from unbreakable diamond crystals. Reflects energy blasts.",
        element=ElementType.EARTH,
        role=CombatRole.TANK,
        is_starter=False,
        base_hp=720,
        base_atk=72,
        base_def=88,
        base_spd=38,
        base_crit_rate=0.05,
        skills=[{"id": "quartz_ram", "name": "Quartz Ram", "type": "basic", "power": 50}],
        evolution_line=["Crystal Rhino", "Adamant Behemoth"],
        asset_bundle_id="crystal_rhino_v1",
    ),
    BattleSpeciesCatalog(
        id="thunder_panther",
        name="Thunder Panther",
        title="High Voltage Chaser",
        description="Moves like blue lightning across jagged crags. High burst critical strikes.",
        element=ElementType.LIGHTNING,
        role=CombatRole.ASSASSIN,
        is_starter=False,
        base_hp=480,
        base_atk=99,
        base_def=44,
        base_spd=92,
        base_crit_rate=0.20,
        skills=[{"id": "spark_fang", "name": "Spark Fang", "type": "basic", "power": 52}],
        evolution_line=["Thunder Panther", "Apex Voltage Hunter"],
        asset_bundle_id="thunder_panther_v1",
    ),
    BattleSpeciesCatalog(
        id="lunar_stag",
        name="Lunar Stag",
        title="Starlight Healer",
        description="Its antlers glow with soothing moonlight, curing poison and revitalizing spirits.",
        element=ElementType.LIGHT,
        role=CombatRole.SUPPORT,
        is_starter=False,
        base_hp=560,
        base_atk=64,
        base_def=62,
        base_spd=72,
        base_crit_rate=0.06,
        skills=[{"id": "starlight_blessing", "name": "Starlight Blessing", "type": "basic", "power": 40}],
        evolution_line=["Lunar Stag", "Celestial Sovereign"],
        asset_bundle_id="lunar_stag_v1",
    ),
    BattleSpeciesCatalog(
        id="iron_beetle",
        name="Iron Beetle",
        title="Metallic Carapace Brute",
        description="Armored insect that can pin down heavy opponents with razor-sharp mandibles.",
        element=ElementType.EARTH,
        role=CombatRole.CONTROLLER,
        is_starter=False,
        base_hp=650,
        base_atk=70,
        base_def=78,
        base_spd=50,
        base_crit_rate=0.05,
        skills=[{"id": "iron_pincer", "name": "Iron Pincer", "type": "basic", "power": 48}],
        evolution_line=["Iron Beetle", "Steel Colossus"],
        asset_bundle_id="iron_beetle_v1",
    ),
    BattleSpeciesCatalog(
        id="venom_spider",
        name="Venom Spider",
        title="Noxious Webweaver",
        description="Spins corrosive venom webs that steadily drain opponent vitality every turn.",
        element=ElementType.NATURE,
        role=CombatRole.CONTROLLER,
        is_starter=False,
        base_hp=510,
        base_atk=82,
        base_def=52,
        base_spd=74,
        base_crit_rate=0.12,
        skills=[{"id": "toxic_bite", "name": "Toxic Bite", "type": "basic", "power": 46}],
        evolution_line=["Venom Spider", "Broodmother Queen"],
        asset_bundle_id="venom_spider_v1",
    ),
    BattleSpeciesCatalog(
        id="abyss_shark",
        name="Abyss Shark",
        title="Carnivorous Depth Terror",
        description="Hunts in the deepest ocean trenches, smelling blood from nautical miles away.",
        element=ElementType.WATER,
        role=CombatRole.ATTACKER,
        is_starter=False,
        base_hp=610,
        base_atk=95,
        base_def=55,
        base_spd=70,
        base_crit_rate=0.14,
        skills=[{"id": "hydro_chomp", "name": "Hydro Chomp", "type": "basic", "power": 54}],
        evolution_line=["Abyss Shark", "Megalodon Sovereign"],
        asset_bundle_id="abyss_shark_v1",
    ),
    BattleSpeciesCatalog(
        id="phoenix_wisp",
        name="Phoenix Wisp",
        title="Eternal Rebirth Spark",
        description="A divine avian spirit that rises stronger each time it endures hardship in battle.",
        element=ElementType.LIGHT,
        role=CombatRole.ATTACKER,
        is_starter=False,
        base_hp=580,
        base_atk=90,
        base_def=56,
        base_spd=78,
        base_crit_rate=0.11,
        skills=[{"id": "solar_flare", "name": "Solar Flare", "type": "basic", "power": 50}],
        evolution_line=["Phoenix Wisp", "Immortal Firebird"],
        asset_bundle_id="phoenix_wisp_v1",
    ),
]


def seed_battle_species(db: Optional[Session] = None):
    should_close = False
    if db is None:
        db = SessionLocal()
        should_close = True

    try:
        for sp in INITIAL_BATTLE_SPECIES:
            existing = db.query(BattleSpeciesCatalog).filter(BattleSpeciesCatalog.id == sp.id).first()
            if not existing:
                db.add(
                    BattleSpeciesCatalog(
                        id=sp.id,
                        name=sp.name,
                        title=sp.title,
                        description=sp.description,
                        element=sp.element,
                        role=sp.role,
                        is_starter=sp.is_starter,
                        base_hp=sp.base_hp,
                        base_atk=sp.base_atk,
                        base_def=sp.base_def,
                        base_spd=sp.base_spd,
                        base_crit_rate=sp.base_crit_rate,
                        skills=sp.skills,
                        evolution_line=sp.evolution_line,
                        asset_bundle_id=sp.asset_bundle_id,
                    )
                )
            else:
                existing.name = sp.name
                existing.title = sp.title
                existing.description = sp.description
                existing.element = sp.element
                existing.role = sp.role
                existing.is_starter = sp.is_starter
                existing.base_hp = sp.base_hp
                existing.base_atk = sp.base_atk
                existing.base_def = sp.base_def
                existing.base_spd = sp.base_spd
                existing.skills = sp.skills
                existing.evolution_line = sp.evolution_line
        db.commit()
        print(f"Successfully seeded {len(INITIAL_BATTLE_SPECIES)} Battle Pet Species.")
    finally:
        if should_close:
            db.close()


if __name__ == "__main__":
    seed_battle_species()
