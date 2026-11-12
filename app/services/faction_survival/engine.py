"""Authoritative, deterministic core for Faction Survival.

This is a bounded port of the realtime TypeScript engine: lobby assignment,
30 Hz movement, basic combat/infection, castle gates, flags, and match endings.
"""

from __future__ import annotations

import math
import random
import time
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Literal

from .lobby import Faction, FactionSurvivalLobby, LobbyPlayer
from .inventory import MatchInventoryManager
from .combat_rules import (
    ACTIVE_SKILL_DEFINITIONS,
    CLASS_COMBAT_MODIFIERS,
    add_infection,
    apply_cure,
    calculate_damage,
    check_transformation_expiry,
    consume_biomass,
    get_movement_speed_multiplier,
    PlayerInfectionState,
)

FS_PROTOCOL_VERSION = "v1"
MAP_WIDTH = 1600
MAP_HEIGHT = 900
BASE_WALK_SPEED = 180
BASE_RUN_SPEED = 260
TICK_MS = 1000 / 30
MATCH_DURATION_MS = 20 * 60 * 1000
OVERTIME_DURATION_MS = 75 * 1000

class MatchMode(str, Enum):
    CTF = "CTF"
    CONTROL = "CONTROL"

class MapVariantId(str, Enum):
    PLAINS_VALLEY = "PLAINS_VALLEY"
    ROCKY_HIGHLANDS = "ROCKY_HIGHLANDS"
    FOREST_EDGE = "FOREST_EDGE"
    GRAVEYARD_FOG = "GRAVEYARD_FOG"

DEFAULT_MAP_VARIANT = MapVariantId.PLAINS_VALLEY
DEFAULT_MATCH_MODE = MatchMode.CTF

CLASS_STATS = {
    class_id: (
        stats["meleeDamageMultiplier"], stats["maxHpMultiplier"],
        stats["repairMultiplier"], stats["infectionResistance"],
        stats["healingMultiplier"], stats["cureMultiplier"],
    )
    for class_id, stats in CLASS_COMBAT_MODIFIERS.items()
}
RANGED_DAMAGE = {
    class_id: stats["rangedDamageMultiplier"]
    for class_id, stats in CLASS_COMBAT_MODIFIERS.items()
}
SKILL_DEFINITIONS = {
    skill_id: (
        definition["classId"], definition["cooldownMs"], definition["damageMult"],
        definition["attackType"], definition["hitCount"], definition["effectDurationMs"],
    )
    for skill_id, definition in ACTIVE_SKILL_DEFINITIONS.items()
}
UNSUPPORTED_SKILLS = {
    "CHARGE": "Charge requires authoritative dash and collision resolution",
    "EXPLOSIVE_ARROW": "Explosive arrow area radius is not configured",
    "SNARE_TRAP": "Snare trap requires an authoritative trap lifecycle",
    "TAUNT": "Taunt requires server-controlled AI targets",
}
MELEE_RANGE = 75
RANGED_RANGE = 520
STRUCTURE_RANGE = 120
CONTROL_POINT_CAPTURE_RADIUS = 180
CONTROL_POINT_CAPTURE_SPEED = 1000  # ms per 1% capture progress


def _iso(now_ms: int) -> str:
    return datetime.fromtimestamp(now_ms / 1000, tz=timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def _now_ms() -> int:
    return int(time.time() * 1000)


@dataclass
class Player:
    player_id: str
    faction: Faction
    character_class: str
    x: float
    y: float
    vx: float
    vy: float
    facing: str
    aim_angle: float
    hp: int
    max_hp: int
    defense: int
    infection: float = 0
    is_downed: bool = False
    downed_until_ms: int | None = None
    is_eliminated: bool = False
    is_carrying_flag: bool = False
    dx: float = 0
    dy: float = 0
    running: bool = False
    shielded_until_ms: int = 0
    fortified_until_ms: int = 0
    last_biomass_ms: int = -5000
    biomass: int = 0
    skill_cooldowns: dict[str, int] = field(default_factory=dict)


class FactionSurvivalEngine:
    """Room simulation. Call :meth:`update` at 30 Hz; all times are ms."""

    def __init__(
        self,
        room_id: str,
        *,
        match_duration_ms: int = MATCH_DURATION_MS,
        overtime_duration_ms: int = OVERTIME_DURATION_MS,
        match_mode: MatchMode = DEFAULT_MATCH_MODE,
        map_variant: MapVariantId = DEFAULT_MAP_VARIANT,
    ):
        self.room_id = room_id
        self.lobby = FactionSurvivalLobby(room_id)
        self.inventory_manager = MatchInventoryManager()
        self.players: dict[str, Player] = {}
        self.is_match_active = False
        self.match_start_ms: int | None = None
        self.match_duration_ms = match_duration_ms
        self.overtime_duration_ms = overtime_duration_ms
        self.match_mode = match_mode
        self.map_variant = map_variant
        self.is_overtime = False
        self.is_finished = False
        self.server_tick = 0
        self.sequence_number = 0
        self.events: list[dict] = []
        self.kills = {"BLUE": 0, "RED": 0}
        self.structures = {
            "blue_castle_gate": {"structureId": "blue_castle_gate", "structureType": "GATE", "ownerFaction": "BLUE", "currentHp": 2000, "maxHp": 2000, "isBreached": False},
            "red_castle_gate": {"structureId": "red_castle_gate", "structureType": "GATE", "ownerFaction": "RED", "currentHp": 2000, "maxHp": 2000, "isBreached": False},
        }
        self.flags = {
            faction: {"faction": faction, "state": "AT_BASE", "carrierPlayerId": None,
                      "x": x, "y": 520, "baseX": x, "baseY": 520}
            for faction, x in (("BLUE", 105), ("RED", 1495))
        }
        self.capture_zones = {"BLUE": (105, 520, 80), "RED": (1495, 520, 80)}
        # Control mode: central control point
        self.control_points = {
            "central": {"id": "central", "x": 800, "y": 450, "radius": CONTROL_POINT_CAPTURE_RADIUS, "captureProgress": {"BLUE": 0.0, "RED": 0.0}, "owner": None}
        }
        self.action_acks: dict[str, tuple[dict, int]] = {}
        self.outcome: dict | None = None

    @property
    def next_sequence_number(self) -> int:
        self.sequence_number += 1
        return self.sequence_number

    def add_player(self, player_id: str, preferred_role: str = "AUTO", selected_class: str = "WARRIOR", *, now_ms: int | None = None, ready: bool = False) -> None:
        preference = {"VOLUNTEER_ZOMBIE": "ZOMBIE_VOLUNTEER", "AUTO": "RANDOM"}.get(preferred_role, preferred_role)
        player = LobbyPlayer(
            player_id=player_id,
            preferred_faction=preference,
            preferred_class=selected_class,  # validated at protocol boundary
            is_ready=ready,
            joined_at=_now_ms() if now_ms is None else now_ms,
        )
        self.lobby.add_player(player)

    def get_lobby_players(self) -> list[LobbyPlayer]:
        return self.lobby.get_players()

    def set_player_ready(self, player_id: str, ready: bool) -> None:
        self.lobby.set_ready(player_id, ready)

    def drain_events(self) -> list[dict]:
        drained, self.events = self.events, []
        return drained

    def _emit(self, event_type: str, payload: dict, now_ms: int, actor: str | None = None) -> dict:
        event = {
            "protocol": FS_PROTOCOL_VERSION,
            "type": "FS_MATCH_EVENT",
            "roomId": self.room_id,
            "sequenceNumber": self.next_sequence_number,
            "timestamp": _iso(now_ms),
            "eventType": event_type,
            "payload": payload,
        }
        if actor is not None:
            event["actorPlayerId"] = actor
        self.events.append(event)
        return event

    def start_match(self, *, rng=None, now_ms: int | None = None, match_mode: MatchMode | None = None, map_variant: MapVariantId | None = None) -> dict:
        now = _now_ms() if now_ms is None else now_ms
        if match_mode is not None:
            self.match_mode = match_mode
        if map_variant is not None:
            self.map_variant = map_variant
        assignment = self.lobby.lock_and_assign(rng=rng, now_ms=now)
        self.match_start_ms = now
        self.is_match_active = True
        self.is_finished = False
        # Reset control points for new match
        for cp in self.control_points.values():
            cp["captureProgress"] = {"BLUE": 0.0, "RED": 0.0}
            cp["owner"] = None
        for role in assignment["assignedRoles"].values():
            faction = role["faction"]
            x, y = (118, 510) if faction == "BLUE" else (1482, 510) if faction == "RED" else (800, 450)
            char_class = role["characterClass"]
            hp = round(1000 * CLASS_STATS[char_class][1]) if char_class in CLASS_STATS else 1200
            self.players[role["playerId"]] = Player(
                player_id=role["playerId"], faction=faction, character_class=char_class,
                x=x, y=y, vx=0, vy=0, facing="RIGHT" if faction == "BLUE" else "LEFT",
                aim_angle=0 if faction == "BLUE" else math.pi, hp=hp, max_hp=hp,
                defense=20 if faction != "ZOMBIE" else 10,
            )
            self.inventory_manager.register_player(role["playerId"], faction)
        self._emit("MATCH_START", {"playerCount": len(self.players), "assignmentEvidence": assignment["evidence"], "matchMode": self.match_mode.value, "mapVariant": self.map_variant.value}, now)
        return assignment

    def handle_input(self, player_id: str, message: dict) -> None:
        player = self.players.get(player_id)
        if not self.is_match_active or player is None or player.is_downed or player.is_eliminated:
            if player:
                player.dx = player.dy = 0
            return
        dx = max(-1.0, min(1.0, float(message["dx"])))
        dy = max(-1.0, min(1.0, float(message["dy"])))
        magnitude = max(1.0, math.hypot(dx, dy))
        player.dx, player.dy = dx / magnitude, dy / magnitude
        player.facing = message["facing"].upper()
        if "aimAngle" in message:
            player.aim_angle = float(message["aimAngle"])
        player.running = bool(message["isRunning"])

    def handle_action(self, player_id: str, message: dict, *, now_ms: int | None = None) -> dict:
        now = _now_ms() if now_ms is None else now_ms
        action_id = message["actionId"]
        cache_key = f"{player_id}\0{action_id}"
        self.action_acks = {
            key: cached
            for key, cached in self.action_acks.items()
            if now - cached[1] <= 120_000
        }
        if cache_key in self.action_acks:
            return dict(self.action_acks[cache_key][0])
        ack = {
            "protocol": FS_PROTOCOL_VERSION, "type": "FS_ACTION_ACK",
            "roomId": self.room_id, "actionId": action_id, "success": False,
        }
        actor = self.players.get(player_id)
        if not self.is_match_active:
            ack["reason"] = "Match is not active"
        elif actor is None:
            ack["reason"] = "Player not found in active match"
        elif actor.is_eliminated or (
            actor.is_downed and message["actionType"] != "USE_ANTIDOTE"
        ):
            ack["reason"] = "Cannot perform action while downed"
        else:
            kind = message["actionType"]
            if kind in {"LIGHT_ATTACK", "HEAVY_STRIKE"}:
                ack.update(self._attack(actor, message, now))
            elif kind == "USE_SKILL":
                ack.update(self._use_skill(actor, message, now))
            elif kind == "INTERACT_FLAG":
                ack.update(self._flag_interaction(actor, now))
            elif kind == "USE_POTION":
                if actor.faction == "ZOMBIE":
                    ack["reason"] = "Zombies cannot use healing potions"
                else:
                    healing = round(250 * CLASS_STATS[actor.character_class][4])
                    actor.hp = min(actor.max_hp, actor.hp + healing)
                    ack["success"] = True
            elif kind == "USE_ANTIDOTE":
                if actor.faction == "ZOMBIE":
                    ack["reason"] = "Zombies cannot use antidote"
                else:
                    state, rescued, _ = apply_cure(
                        self._infection_state(actor),
                        40,
                        actor.character_class,
                    )
                    self._apply_infection_state(actor, state)
                    if rescued:
                        actor.downed_until_ms = None
                    ack["success"] = True
            elif kind == "CONSUME_BIOMASS":
                inventory = self.inventory_manager.get_player_state(player_id)
                biomass = inventory.resources.biomass if inventory else 0
                result = consume_biomass(
                    actor.hp,
                    actor.max_hp,
                    biomass,
                    actor.last_biomass_ms,
                    now,
                    actor.faction,
                )
                if not result["success"]:
                    ack["reason"] = result["error"]
                else:
                    actor.hp = result["newHp"]
                    actor.biomass = result["newBiomassStock"]
                    if inventory:
                        inventory.resources.biomass = result["newBiomassStock"]
                    actor.last_biomass_ms = now
                    ack["success"] = True
            elif kind == "REPAIR_STRUCTURE":
                if actor.faction == "ZOMBIE":
                    ack["reason"] = "Only Humans can repair castle structures"
                else:
                    structure = self.structures["blue_castle_gate" if actor.faction == "BLUE" else "red_castle_gate"]
                    repair_multiplier = CLASS_STATS[actor.character_class][2]
                    if actor.fortified_until_ms > now:
                        repair_multiplier *= 1.4
                    amount = round(200 * repair_multiplier)
                    before = structure["currentHp"]
                    structure["currentHp"] = min(structure["maxHp"], before + amount)
                    ack["success"] = structure["currentHp"] > before
                    if not ack["success"]:
                        ack["reason"] = "Structure is already at max HP"
                    structure["isBreached"] = structure["currentHp"] == 0
            else:
                ack["reason"] = f"Unsupported action type: {kind}"
        self.action_acks[cache_key] = (dict(ack), now)
        if len(self.action_acks) > 4096:
            self.action_acks.pop(next(iter(self.action_acks)))
        return ack

    def _attack(self, actor: Player, message: dict, now: int) -> dict:
        target_entity_id = message.get("targetEntityId")
        has_aim_point = isinstance(message.get("targetX"), (int, float)) and isinstance(
            message.get("targetY"), (int, float)
        )
        ranged = actor.character_class == "RANGER" and message["actionType"] != "HEAVY_STRIKE"
        attack_range = RANGED_RANGE if ranged else MELEE_RANGE
        half_angle = math.radians(6 if ranged else 50)
        if has_aim_point:
            target_x, target_y = float(message["targetX"]), float(message["targetY"])
            actor.aim_angle = math.atan2(target_y - actor.y, target_x - actor.x)
            nearest_distance = math.inf
            target_entity_id = None
            for candidate in self.players.values():
                if (
                    candidate.player_id == actor.player_id
                    or candidate.faction == actor.faction
                    or candidate.is_eliminated
                    or candidate.hp <= 0
                    or candidate.is_downed
                ):
                    continue
                distance = math.hypot(candidate.x - actor.x, candidate.y - actor.y)
                angle = math.atan2(candidate.y - actor.y, candidate.x - actor.x)
                angle_difference = abs(
                    math.atan2(
                        math.sin(angle - actor.aim_angle),
                        math.cos(angle - actor.aim_angle),
                    )
                )
                if distance <= attack_range and angle_difference <= half_angle and distance < nearest_distance:
                    target_entity_id = candidate.player_id
                    nearest_distance = distance
            if target_entity_id is None:
                for structure_id, structure in self.structures.items():
                    if structure["ownerFaction"] == actor.faction:
                        continue
                    sx = 205 if structure["ownerFaction"] == "BLUE" else 1395
                    sy = 555
                    if math.hypot(target_x - sx, target_y - sy) > STRUCTURE_RANGE:
                        continue
                    distance = math.hypot(sx - actor.x, sy - actor.y)
                    angle = math.atan2(sy - actor.y, sx - actor.x)
                    angle_difference = abs(
                        math.atan2(
                            math.sin(angle - actor.aim_angle),
                            math.cos(angle - actor.aim_angle),
                        )
                    )
                    if distance <= STRUCTURE_RANGE and angle_difference <= half_angle and distance < nearest_distance:
                        target_entity_id = structure_id
                        nearest_distance = distance
        target = self.players.get(target_entity_id or "")
        if target is not None:
            if target.faction == actor.faction or target.is_eliminated or target.is_downed:
                return {"success": False, "reason": "Friendly fire or invalid target"}
            distance = math.hypot(actor.x - target.x, actor.y - target.y)
            if distance > attack_range:
                return {"success": False, "reason": "Target out of attack range"}
            attack_type = "MELEE_HEAVY" if message["actionType"] == "HEAVY_STRIKE" else "RANGED" if ranged else "MELEE_LIGHT"
            applied = self._damage_player(actor, target, attack_type, now)
            if actor.faction == "ZOMBIE" and target.faction != "ZOMBIE" and not target.is_eliminated:
                infection, triggered_downed, _ = add_infection(
                    self._infection_state(target),
                    35,
                    now,
                    target.character_class,
                )
                self._apply_infection_state(target, infection)
                if triggered_downed:
                    target.downed_until_ms = infection.transformation_window_expires_at
                    actor.biomass += 1
                    self.inventory_manager.add_resource(actor.player_id, "BIOMASS", 1)
                    self._emit("PLAYER_DOWNED", {"transformationWindowMs": 8000}, now, target.player_id)
                    if target.is_carrying_flag:
                        target.is_carrying_flag = False
                        self._drop_flag("RED" if target.faction == "BLUE" else "BLUE", target.x, target.y, target.player_id, now)
            if target.hp == 0 and not target.is_eliminated:
                self._eliminate_player(actor, target, now)
            self._emit("PLAYER_DAMAGE", {
                "targetPlayerId": target.player_id, "damage": applied,
                "targetRemainingHp": target.hp, "targetInfection": target.infection,
            }, now, actor.player_id)
            return {"success": True}
        structure_id = target_entity_id
        structure = self.structures.get(structure_id or "")
        if structure:
            if structure["ownerFaction"] == actor.faction:
                return {"success": False, "reason": "Cannot attack own castle structure"}
            sx = 205 if structure["ownerFaction"] == "BLUE" else 1395
            if math.hypot(actor.x - sx, actor.y - 555) > 120:
                return {"success": False, "reason": "Structure out of range"}
            siege_multiplier = {"WARRIOR": 1.4, "RANGER": 0.9, "TANK": 1.0}.get(actor.character_class, 1.0)
            siege = math.floor(150 * siege_multiplier)
            before = structure["currentHp"]
            structure["currentHp"] = max(0, before - siege)
            if structure["currentHp"] == 0:
                if not structure["isBreached"]:
                    structure["isBreached"] = True
                    self._emit("STRUCTURE_BREACHED", {"structureId": structure["structureId"], "structureType": structure["structureType"], "ownerFaction": structure["ownerFaction"]}, now, actor.player_id)
            else:
                self._emit("STRUCTURE_DAMAGED", {"structureId": structure["structureId"], "currentHp": structure["currentHp"], "maxHp": structure["maxHp"], "damageDealt": siege}, now, actor.player_id)
            return {"success": True}
        reason = "No target in aim range" if has_aim_point else "No target specified for attack"
        return {"success": False, "reason": reason}

    def _damage_player(self, actor: Player, target: Player, attack_type: str, now: int, multiplier: float = 1.0) -> int:
        class_id = actor.character_class if actor.faction != "ZOMBIE" else None
        damage = calculate_damage(
            attack_type,
            target.defense,
            attacker_class_id=class_id,
            skill_multiplier=multiplier,
        )["finalDamage"]
        if target.shielded_until_ms > now:
            damage = max(1, math.floor(damage * 0.5))
        applied = min(target.hp, damage)
        target.hp -= applied
        return applied

    def _eliminate_player(self, actor: Player, target: Player, now: int) -> None:
        target.is_eliminated = True
        if actor.faction in self.kills:
            self.kills[actor.faction] += 1
        if target.is_carrying_flag:
            target.is_carrying_flag = False
            self._drop_flag("RED" if target.faction == "BLUE" else "BLUE", target.x, target.y, target.player_id, now)
        self._emit(
            "PLAYER_ELIMINATED",
            {"targetPlayerId": target.player_id, "faction": target.faction},
            now,
            actor.player_id,
        )

    def _use_skill(self, actor: Player, message: dict, now: int) -> dict:
        skill_id = message.get("skillId")
        if not skill_id:
            return {"success": False, "reason": "No skillId provided"}
        if actor.character_class == "ZOMBIE_DEFAULT":
            return {"success": False, "reason": "Zombies do not have Human class skills"}
        definition = SKILL_DEFINITIONS.get(skill_id)
        if definition is None:
            return {"success": False, "reason": f"Unknown skill: {skill_id}"}
        class_id, cooldown_ms, damage_mult, attack_type, hit_count, effect_duration = definition
        if class_id != actor.character_class:
            return {"success": False, "reason": f"Skill {skill_id} not available for class {actor.character_class}"}
        if now < actor.skill_cooldowns.get(skill_id, 0):
            remaining = math.ceil((actor.skill_cooldowns[skill_id] - now) / 1000)
            return {"success": False, "reason": f"Skill on cooldown for {remaining}s"}
        if skill_id in UNSUPPORTED_SKILLS:
            return {"success": False, "reason": UNSUPPORTED_SKILLS[skill_id]}

        targets: list[Player] = []
        if skill_id == "SHIELD_WALL":
            targets = [
                candidate
                for candidate in self.players.values()
                if candidate.faction == actor.faction
                and not candidate.is_eliminated
                and not candidate.is_downed
                and math.hypot(candidate.x - actor.x, candidate.y - actor.y) <= STRUCTURE_RANGE
            ]
        elif skill_id == "FORTIFY":
            pass
        else:
            skill_range = RANGED_RANGE if attack_type == "RANGED" else MELEE_RANGE
            candidates = [
                candidate
                for candidate in self.players.values()
                if candidate.player_id != actor.player_id
                and candidate.faction != actor.faction
                and not candidate.is_eliminated
                and candidate.hp > 0
                and not candidate.is_downed
                and math.hypot(candidate.x - actor.x, candidate.y - actor.y) <= skill_range
                and (
                    skill_id != "MULTI_SHOT"
                    or abs(
                        math.atan2(
                            math.sin(math.atan2(candidate.y - actor.y, candidate.x - actor.x) - actor.aim_angle),
                            math.cos(math.atan2(candidate.y - actor.y, candidate.x - actor.x) - actor.aim_angle),
                        )
                    )
                    <= math.radians(6)
                )
            ]
            selected = next(
                (candidate for candidate in candidates if candidate.player_id == message.get("targetEntityId")),
                None,
            )
            if message.get("targetEntityId") and selected is None:
                return {"success": False, "reason": "Invalid, friendly, or out-of-range skill target"}
            if skill_id == "WHIRLWIND":
                targets = candidates
            else:
                targets = [selected] if selected else []
                if skill_id == "MULTI_SHOT":
                    spread = sorted(
                        (candidate for candidate in candidates if candidate is not selected),
                        key=lambda candidate: math.hypot(candidate.x - actor.x, candidate.y - actor.y),
                    )
                    targets.extend(spread[: max(0, hit_count - len(targets))])
            if not targets:
                return {"success": False, "reason": "No valid enemy target in skill range"}

        actor.skill_cooldowns[skill_id] = now + cooldown_ms
        if skill_id == "SHIELD_WALL":
            for target in targets:
                target.shielded_until_ms = max(target.shielded_until_ms, now + effect_duration)
        elif skill_id == "FORTIFY":
            actor.fortified_until_ms = max(actor.fortified_until_ms, now + effect_duration)

        for target in targets:
            if damage_mult <= 0:
                continue
            damage = self._damage_player(actor, target, attack_type, now, damage_mult)
            if target.hp == 0 and not target.is_eliminated:
                self._eliminate_player(actor, target, now)
            self._emit(
                "PLAYER_DAMAGE",
                {
                    "targetPlayerId": target.player_id,
                    "damage": damage,
                    "targetRemainingHp": target.hp,
                    "targetInfection": target.infection,
                    "skillId": skill_id,
                },
                now,
                actor.player_id,
            )
        self._emit(
            "SKILL_USED",
            {
                "skillId": skill_id,
                "effectDurationMs": effect_duration,
                "affectedPlayerIds": [target.player_id for target in targets],
            },
            now,
            actor.player_id,
        )
        return {"success": True}

    def _flag_interaction(self, actor: Player, now: int) -> dict:
        if actor.faction == "ZOMBIE":
            return {"success": False, "reason": "Zombie faction cannot carry flags"}
        own, enemy = self.flags[actor.faction], self.flags["RED" if actor.faction == "BLUE" else "BLUE"]
        if own["state"] == "DROPPED" and math.hypot(actor.x - own["x"], actor.y - own["y"]) <= 120:
            own.update(state="AT_BASE", carrierPlayerId=None, x=own["baseX"], y=own["baseY"])
            self._emit("FLAG_RETURNED", {"flagFaction": actor.faction, "returnedByPlayerId": actor.player_id}, now, actor.player_id)
            return {"success": True}
        if math.hypot(actor.x - enemy["x"], actor.y - enemy["y"]) > 120:
            return {"success": False, "reason": "No flag in interaction range"}
        gate_id = "red_castle_gate" if enemy["faction"] == "RED" else "blue_castle_gate"
        if not self.structures[gate_id]["isBreached"]:
            return {"success": False, "reason": f"Cannot steal flag: {enemy['faction']} castle gate is not breached yet"}
        if enemy["state"] == "CARRIED":
            return {"success": False, "reason": "Flag is already being carried"}
        enemy.update(state="CARRIED", carrierPlayerId=actor.player_id, x=actor.x, y=actor.y)
        actor.is_carrying_flag = True
        self._emit("FLAG_STOLEN", {"flagFaction": enemy["faction"], "carrierPlayerId": actor.player_id}, now, actor.player_id)
        return {"success": True}

    def _drop_flag(self, faction: str, x: float, y: float, player_id: str, now: int) -> None:
        flag = self.flags[faction]
        if flag["state"] == "CARRIED":
            flag.update(state="DROPPED", carrierPlayerId=None, x=x, y=y)
            self._emit("FLAG_DROPPED", {"flagFaction": faction, "x": x, "y": y}, now, player_id)

    def update(self, delta_time_ms: float = TICK_MS, *, now_ms: int | None = None) -> dict:
        now = _now_ms() if now_ms is None else now_ms
        self.events = []
        if not self.is_match_active:
            return {"isFinished": self.is_finished, "events": []}
        self.server_tick += 1
        seconds = delta_time_ms / 1000
        for player in self.players.values():
            if player.is_downed or player.is_eliminated:
                player.vx = player.vy = 0
                infection, converted = check_transformation_expiry(self._infection_state(player), now)
                if converted:
                    previous_faction = player.faction
                    self._apply_infection_state(player, infection)
                    player.faction = infection.faction
                    player.character_class = "ZOMBIE_DEFAULT"
                    player.hp = max(1, round(player.max_hp * 0.5))
                    if player.is_carrying_flag and previous_faction != "ZOMBIE":
                        player.is_carrying_flag = False
                        self._drop_flag(
                            "RED" if previous_faction == "BLUE" else "BLUE",
                            player.x,
                            player.y,
                            player.player_id,
                            now,
                        )
                    self.inventory_manager.on_player_converted_to_zombie(player.player_id)
                    self._emit("PLAYER_CONVERTED", {"newFaction": "ZOMBIE"}, now, player.player_id)
                continue
            in_graveyard = any(math.hypot(player.x - x, player.y - 315) <= 120 for x in (380, 1220))
            speed = BASE_RUN_SPEED if player.running else BASE_WALK_SPEED
            speed *= get_movement_speed_multiplier(player.faction, in_graveyard)
            player.vx, player.vy = player.dx * speed, player.dy * speed
            player.x = max(0, min(MAP_WIDTH, player.x + player.vx * seconds))
            player.y = max(0, min(MAP_HEIGHT, player.y + player.vy * seconds))
            if player.is_carrying_flag:
                enemy = self.flags["RED" if player.faction == "BLUE" else "BLUE"]
                enemy["x"], enemy["y"] = player.x, player.y
                zx, zy, radius = self.capture_zones[player.faction]
                if enemy["state"] == "CARRIED" and enemy["carrierPlayerId"] == player.player_id and math.hypot(player.x-zx, player.y-zy) <= radius:
                    enemy.update(state="AT_BASE", carrierPlayerId=None, x=enemy["baseX"], y=enemy["baseY"])
                    player.is_carrying_flag = False
                    self._emit(
                        "FLAG_CAPTURED",
                        {"winner": player.faction, "flagFaction": enemy["faction"]},
                        now,
                        player.player_id,
                    )
                    self._conclude(player.faction, "FLAG_CAPTURED", now)
                    return {"isFinished": True, "outcome": self.outcome, "events": list(self.events)}
        # Control mode: handle control point capture
        if self.match_mode == MatchMode.CONTROL:
            self._update_control_points(now, seconds)
        humans = [p for p in self.players.values() if p.faction != "ZOMBIE" and not p.is_eliminated]
        if not humans:
            reason = "ALL_HUMANS_ELIMINATED" if any(p.is_eliminated and p.faction != "ZOMBIE" for p in self.players.values()) else "ALL_HUMANS_CONVERTED"
            self._conclude("ZOMBIE", reason, now)
            return {"isFinished": True, "outcome": self.outcome, "events": list(self.events)}
        elapsed = now - (self.match_start_ms or now)
        if elapsed >= self.match_duration_ms and not self.is_overtime:
            if any(f["state"] == "CARRIED" for f in self.flags.values()):
                self.is_overtime = True
                self._emit("OVERTIME_TRIGGERED", {"durationMs": self.overtime_duration_ms}, now)
            else:
                self._timeout(now)
        elif self.is_overtime and elapsed >= self.match_duration_ms + self.overtime_duration_ms:
            self._timeout(now)
        return {"isFinished": self.is_finished, "outcome": self.outcome, "events": list(self.events)}

    def _update_control_points(self, now: int, seconds: float) -> None:
        """Update control point capture progress for Control mode."""
        for cp in self.control_points.values():
            # Count players in capture radius per faction
            blue_count = 0
            red_count = 0
            for player in self.players.values():
                if player.is_downed or player.is_eliminated or player.faction == "ZOMBIE":
                    continue
                dist = math.hypot(player.x - cp["x"], player.y - cp["y"])
                if dist <= cp["radius"]:
                    if player.faction == "BLUE":
                        blue_count += 1
                    elif player.faction == "RED":
                        red_count += 1
            
            # Update capture progress
            if blue_count > 0 and red_count == 0:
                cp["captureProgress"]["BLUE"] = min(100.0, cp["captureProgress"]["BLUE"] + (CONTROL_POINT_CAPTURE_SPEED / 1000) * seconds * 100)
                cp["captureProgress"]["RED"] = max(0.0, cp["captureProgress"]["RED"] - (CONTROL_POINT_CAPTURE_SPEED / 1000) * seconds * 100)
            elif red_count > 0 and blue_count == 0:
                cp["captureProgress"]["RED"] = min(100.0, cp["captureProgress"]["RED"] + (CONTROL_POINT_CAPTURE_SPEED / 1000) * seconds * 100)
                cp["captureProgress"]["BLUE"] = max(0.0, cp["captureProgress"]["BLUE"] - (CONTROL_POINT_CAPTURE_SPEED / 1000) * seconds * 100)
            elif blue_count > 0 and red_count > 0:
                # Contested - no progress change
                pass
            
            # Check for capture completion
            if cp["captureProgress"]["BLUE"] >= 100.0 and cp["owner"] != "BLUE":
                cp["owner"] = "BLUE"
                self._emit("CONTROL_POINT_CAPTURED", {"controlPointId": cp["id"], "owner": "BLUE"}, now)
            elif cp["captureProgress"]["RED"] >= 100.0 and cp["owner"] != "RED":
                cp["owner"] = "RED"
                self._emit("CONTROL_POINT_CAPTURED", {"controlPointId": cp["id"], "owner": "RED"}, now)
            
            # Check win condition: all control points owned by one faction
            owners = {cp["owner"] for cp in self.control_points.values() if cp["owner"] is not None}
            if len(owners) == 1 and len(owners) == len(self.control_points):
                winner = owners.pop()
                self._conclude(winner, "CONTROL_POINTS_CAPTURED", now)
                return {"isFinished": True, "outcome": self.outcome, "events": list(self.events)}

    def _timeout(self, now: int) -> None:
        blue_damage = 2000 - self.structures["red_castle_gate"]["currentHp"]
        red_damage = 2000 - self.structures["blue_castle_gate"]["currentHp"]
        if blue_damage != red_damage:
            winner, reason = ("BLUE", "TIMEOUT_STRUCTURE_DAMAGE") if blue_damage > red_damage else ("RED", "TIMEOUT_STRUCTURE_DAMAGE")
        elif self.kills["BLUE"] != self.kills["RED"]:
            winner, reason = ("BLUE", "TIMEOUT_KILLS") if self.kills["BLUE"] > self.kills["RED"] else ("RED", "TIMEOUT_KILLS")
        else:
            winner, reason = "DRAW", "TIMEOUT_DRAW"
        self._conclude(winner, reason, now)

    def _conclude(self, winner: str, reason: str, now: int) -> None:
        self.is_match_active = False
        self.is_finished = True
        self.outcome = {
            "winner": winner, "reason": reason, "endedAt": now,
            "matchDurationMs": now - (self.match_start_ms or now),
            "isOvertime": self.is_overtime,
            "statistics": {
                "blueStructuresBreached": int(self.structures["blue_castle_gate"]["isBreached"]),
                "redStructuresBreached": int(self.structures["red_castle_gate"]["isBreached"]),
                "blueDamageToRedStructures": 2000 - self.structures["red_castle_gate"]["currentHp"],
                "redDamageToBlueStructures": 2000 - self.structures["blue_castle_gate"]["currentHp"],
                "blueKills": self.kills["BLUE"], "redKills": self.kills["RED"],
                "totalZombies": sum(p.faction == "ZOMBIE" for p in self.players.values()),
                "overtimeTriggered": self.is_overtime,
            },
        }
        self._emit("MATCH_CONCLUDED", {"winner": winner, "reason": reason, "statistics": self.outcome["statistics"]}, now)

    @staticmethod
    def _infection_state(player: Player) -> PlayerInfectionState:
        expiry = player.downed_until_ms
        return PlayerInfectionState(
            player_id=player.player_id,
            faction=player.faction,
            infection_meter=player.infection,
            is_downed=player.is_downed,
            downed_at_timestamp=expiry - 8_000 if expiry is not None else None,
            transformation_window_expires_at=expiry,
            is_converted_to_zombie=player.faction == "ZOMBIE",
        )

    @staticmethod
    def _apply_infection_state(player: Player, state: PlayerInfectionState) -> None:
        player.infection = state.infection_meter
        player.is_downed = state.is_downed
        player.downed_until_ms = state.transformation_window_expires_at

    def record_player_connection(self, player_id: str, event_type: str, *, now_ms: int | None = None) -> list[dict]:
        now = _now_ms() if now_ms is None else now_ms
        player = self.players.get(player_id)
        if not player:
            return []
        self.events = []
        self._emit(event_type, {"faction": player.faction}, now, player_id)
        return self.drain_events()

    def remove_player(self, player_id: str, *, reason: str = "DISCONNECT_GRACE_EXPIRED", now_ms: int | None = None) -> dict:
        now = _now_ms() if now_ms is None else now_ms
        if not self.is_match_active:
            return {"removed": False, "isFinished": self.is_finished, "events": []}
        player = self.players.pop(player_id, None)
        if not player:
            return {"removed": False, "isFinished": self.is_finished, "events": []}
        self.events = []
        if player.is_carrying_flag and player.faction != "ZOMBIE":
            self._drop_flag("RED" if player.faction == "BLUE" else "BLUE", player.x, player.y, player_id, now)
        self.inventory_manager.remove_player(player_id)
        self._emit("PLAYER_REMOVED", {"faction": player.faction, "reason": reason}, now, player_id)
        if not any(p.faction != "ZOMBIE" and not p.is_eliminated for p in self.players.values()):
            self._conclude("ZOMBIE", "ALL_HUMANS_DISCONNECTED" if reason != "PLAYER_LEFT" else "ALL_HUMANS_ELIMINATED", now)
        return {"removed": True, "isFinished": not self.is_match_active, "outcome": self.outcome, "events": self.drain_events()}

    def remove_player_immediately(self, player_id: str, *, now_ms: int | None = None) -> dict:
        return self.remove_player(player_id, reason="PLAYER_LEFT", now_ms=now_ms)

    def generate_snapshot(self, *, now_ms: int | None = None) -> dict:
        now = _now_ms() if now_ms is None else now_ms
        elapsed = max(0, now - self.match_start_ms) if self.match_start_ms is not None else 0
        snapshots = []
        for player in self.players.values():
            carried = ("RED" if player.faction == "BLUE" else "BLUE") if player.is_carrying_flag else None
            data = {
                "playerId": player.player_id, "faction": player.faction,
                "characterClass": player.character_class, "x": round(player.x, 1),
                "y": round(player.y, 1), "vx": round(player.vx, 1), "vy": round(player.vy, 1),
                "facing": player.facing.lower(), "aimAngle": player.aim_angle,
                "hp": player.hp, "maxHp": player.max_hp,
                "infectionMeter": player.infection, "isDowned": player.is_downed,
                "carriedFlag": carried,
                "isAlive": player.hp > 0 and not player.is_downed and not player.is_eliminated,
                "inGraveyardHabitat": any(math.hypot(player.x-x, player.y-315) <= 120 for x in (380, 1220)),
            }
            if player.is_downed and player.downed_until_ms is not None:
                data["downedTimeRemainingSec"] = max(0, min(8, math.ceil((player.downed_until_ms - now) / 1000)))
            snapshots.append(data)
        return {
            "protocol": FS_PROTOCOL_VERSION, "type": "FS_STATE_SNAPSHOT",
            "roomId": self.room_id, "serverTick": self.server_tick,
            "sequenceNumber": self.next_sequence_number, "timestamp": _iso(now),
            "matchTimeRemainingSec": max(0, math.ceil((self.match_duration_ms - elapsed) / 1000)),
            "isOvertime": self.is_overtime,
            "status": "ACTIVE" if self.is_match_active else "COMPLETED" if self.is_finished else "WAITING",
            "matchMode": self.match_mode.value,
            "mapVariantId": self.map_variant.value,
            "scores": {
                "blue": self.kills["BLUE"], "red": self.kills["RED"],
                "zombieConversions": sum(p.faction == "ZOMBIE" for p in self.players.values()),
            },
            "players": snapshots, "structures": [dict(s) for s in self.structures.values()],
            "flags": {"blue": dict(self.flags["BLUE"]), "red": dict(self.flags["RED"])},
            "controlPoints": {
                cp_id: {"id": cp["id"], "x": cp["x"], "y": cp["y"], "radius": cp["radius"], "captureProgress": cp["captureProgress"], "owner": cp["owner"]}
                for cp_id, cp in self.control_points.items()
            },
        }
