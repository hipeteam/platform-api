"""Focused tests for the ticket-independent Python game runtime."""

import time

from app.services.faction_survival.engine import FactionSurvivalEngine, TICK_MS
from app.services.faction_survival.lobby import (
    FactionSurvivalLobby,
    LobbyPlayer,
    assign_match_roles,
    calculate_team_capacities,
)
from app.services.faction_survival.room_manager import FactionSurvivalRoomManager


class Connection:
    pass


def test_odd_lobby_role_assignment_honors_volunteer_and_class_preferences():
    players = [
        LobbyPlayer("blue", "BLUE", "RANGER", True, 100),
        LobbyPlayer("volunteer", "ZOMBIE_VOLUNTEER", "TANK", True, 200),
        LobbyPlayer("red", "RED", "WARRIOR", True, 300),
    ]
    result = assign_match_roles(players, rng=lambda: 0.4, now_ms=1234)

    assert result["success"] is True
    assert result["assignedRoles"]["volunteer"] == {
        "playerId": "volunteer",
        "faction": "ZOMBIE",
        "isInitialZombie": True,
        "characterClass": "ZOMBIE_DEFAULT",
    }
    assert result["assignedRoles"]["blue"]["faction"] == "BLUE"
    assert result["assignedRoles"]["blue"]["characterClass"] == "RANGER"
    assert result["assignedRoles"]["red"]["faction"] == "RED"
    assert result["evidence"]["zombieSelectionMethod"] == "VOLUNTEER"
    assert result["evidence"]["timestamp"] == 1234


def test_lobby_readiness_and_locking_invariants():
    lobby = FactionSurvivalLobby("room")
    lobby.add_player(LobbyPlayer("one", is_ready=False))
    lobby.add_player(LobbyPlayer("two", is_ready=True))
    assert lobby.can_lock() == (False, "Player one is not ready")
    lobby.set_ready("one", True)
    assert lobby.can_lock() == (True, None)
    assert lobby.lock_and_assign(rng=lambda: 0.0, now_ms=500)["success"]
    assert lobby.is_locked
    try:
        lobby.set_ready("one", False)
    except ValueError:
        pass
    else:
        raise AssertionError("locked lobbies must reject readiness changes")


def test_lobby_players_join_not_ready_by_default_and_can_start_gate():
    lobby = FactionSurvivalLobby("room")
    lobby.add_player(LobbyPlayer("host"))
    lobby.add_player(LobbyPlayer("guest"))
    # Joining players must not be auto-ready; the ready gate must be opt-in.
    assert lobby.players["host"].is_ready is False
    assert lobby.players["guest"].is_ready is False
    allowed, reason = lobby.can_start()
    assert allowed is False
    assert reason is not None and "host" in reason

    # Host ready alone is insufficient; every member must be ready.
    lobby.set_ready("host", True)
    allowed, _ = lobby.can_start()
    assert allowed is False

    # All members (including host) ready -> start allowed.
    lobby.set_ready("guest", True)
    allowed, reason = lobby.can_start()
    assert allowed is True
    assert reason is None


def test_team_capacity_preference_updates_and_unlock_match_node_lobby_api():
    assert [
        calculate_team_capacities(count)
        for count in range(2, 11)
    ] == [
        {"maxPerHumanTeam": 1, "initialZombies": 0},
        {"maxPerHumanTeam": 1, "initialZombies": 1},
        {"maxPerHumanTeam": 2, "initialZombies": 0},
        {"maxPerHumanTeam": 2, "initialZombies": 1},
        {"maxPerHumanTeam": 3, "initialZombies": 0},
        {"maxPerHumanTeam": 3, "initialZombies": 1},
        {"maxPerHumanTeam": 4, "initialZombies": 0},
        {"maxPerHumanTeam": 4, "initialZombies": 1},
        {"maxPerHumanTeam": 5, "initialZombies": 0},
    ]

    lobby = FactionSurvivalLobby("preferences")
    lobby.add_player(LobbyPlayer("one", is_ready=True))
    lobby.add_player(LobbyPlayer("two", is_ready=True))
    lobby.set_player_preference("one", preferred_faction="BLUE", preferred_class="RANGER")
    assert lobby.players["one"].preferred_faction == "BLUE"
    assert lobby.players["one"].preferred_class == "RANGER"
    lobby.lock_and_assign(rng=lambda: 0.1, now_ms=10)
    try:
        lobby.set_player_preference("one", preferred_class="TANK")
    except ValueError as exc:
        assert "locked" in str(exc)
    else:
        raise AssertionError("locked lobby must reject preference updates")
    lobby.unlock()
    lobby.set_player_preference("one", preferred_class="TANK")
    assert lobby.players["one"].preferred_class == "TANK"


def test_engine_snapshot_protocol_and_fixed_step_movement_are_deterministic():
    engine = FactionSurvivalEngine("movement")
    engine.add_player("blue", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("red", "RED", "RANGER", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    player = engine.players["blue"]
    engine.handle_input("blue", {
        "dx": 1, "dy": 0, "facing": "RIGHT", "isRunning": False,
    })

    engine.update(TICK_MS, now_ms=1033)
    snapshot = engine.generate_snapshot(now_ms=1033)

    assert player.x == 124
    assert snapshot["protocol"] == "v1"
    assert snapshot["type"] == "FS_STATE_SNAPSHOT"
    assert snapshot["serverTick"] == 1
    assert snapshot["status"] == "ACTIVE"
    assert snapshot["players"][0]["playerId"] == "blue"
    assert snapshot["players"][0]["characterClass"] == "WARRIOR"
    assert snapshot["players"][0]["facing"] == "right"
    assert snapshot["scores"] == {"blue": 0, "red": 0, "zombieConversions": 0}
    assert set(snapshot["flags"]) == {"blue", "red"}
    assert {s["structureId"] for s in snapshot["structures"]} == {
        "blue_castle_gate", "red_castle_gate",
    }


def test_flag_requires_breached_gate_and_capture_concludes_match():
    engine = FactionSurvivalEngine("flags")
    engine.add_player("blue", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("red", "RED", "WARRIOR", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    blue = engine.players["blue"]
    blue.x, blue.y = 1495, 520
    denied = engine.handle_action("blue", {
        "actionId": "a", "actionType": "INTERACT_FLAG",
    }, now_ms=1100)
    assert denied["success"] is False
    assert "gate is not breached" in denied["reason"]

    engine.structures["red_castle_gate"]["currentHp"] = 0
    engine.structures["red_castle_gate"]["isBreached"] = True
    allowed = engine.handle_action("blue", {
        "actionId": "b", "actionType": "INTERACT_FLAG",
    }, now_ms=1200)
    assert allowed["success"] is True
    blue.x, blue.y = 105, 520
    result = engine.update(TICK_MS, now_ms=1233)
    assert result["isFinished"] is True
    assert result["outcome"]["winner"] == "BLUE"
    assert result["outcome"]["reason"] == "FLAG_CAPTURED"


def test_downed_player_can_use_antidote_and_tank_potion_uses_healing_multiplier():
    engine = FactionSurvivalEngine("antidote-and-potion")
    engine.add_player("tank", "BLUE", "TANK", now_ms=0, ready=True)
    engine.add_player("enemy", "RED", "WARRIOR", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1_000)

    tank = engine.players["tank"]
    tank.hp = 100
    potion = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000501",
        "actionType": "USE_POTION",
    }, now_ms=1_100)
    assert potion["success"] is True
    assert tank.hp == 388

    tank.infection = 100
    tank.is_downed = True
    tank.downed_until_ms = 9_000
    blocked_attack = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000502",
        "actionType": "LIGHT_ATTACK",
    }, now_ms=1_200)
    antidote = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000503",
        "actionType": "USE_ANTIDOTE",
    }, now_ms=1_300)

    assert blocked_attack["success"] is False
    assert antidote["success"] is True
    assert tank.is_downed is False
    assert tank.downed_until_ms is None
    assert tank.infection == 60


def test_timeout_uses_structure_damage_then_kills_and_draws_when_tied():
    structure_wins = FactionSurvivalEngine("structure-timeout")
    structure_wins.add_player("blue", "BLUE", ready=True)
    structure_wins.add_player("red", "RED", ready=True)
    structure_wins.start_match(now_ms=1_000)
    structure_wins.structures["red_castle_gate"]["currentHp"] = 1_700
    structure_wins.structures["blue_castle_gate"]["currentHp"] = 1_900
    structure_wins.kills["RED"] = 5

    result = structure_wins.update(0, now_ms=1_000 + structure_wins.match_duration_ms)
    assert result["outcome"]["winner"] == "BLUE"
    assert result["outcome"]["reason"] == "TIMEOUT_STRUCTURE_DAMAGE"

    kills_win = FactionSurvivalEngine("kills-timeout")
    kills_win.add_player("blue", "BLUE", ready=True)
    kills_win.add_player("red", "RED", ready=True)
    kills_win.start_match(now_ms=1_000)
    kills_win.kills["RED"] = 1
    result = kills_win.update(0, now_ms=1_000 + kills_win.match_duration_ms)
    assert result["outcome"]["winner"] == "RED"
    assert result["outcome"]["reason"] == "TIMEOUT_KILLS"

    draw = FactionSurvivalEngine("draw-timeout")
    draw.add_player("blue", "BLUE", ready=True)
    draw.add_player("red", "RED", ready=True)
    draw.start_match(now_ms=1_000)
    result = draw.update(0, now_ms=1_000 + draw.match_duration_ms)
    assert result["outcome"]["winner"] == "DRAW"
    assert result["outcome"]["reason"] == "TIMEOUT_DRAW"


def test_timeout_triggers_overtime_only_while_flag_is_carried():
    engine = FactionSurvivalEngine("flag-overtime")
    engine.add_player("blue", "BLUE", ready=True)
    engine.add_player("red", "RED", ready=True)
    engine.start_match(now_ms=1_000)
    carrier = engine.players["red"]
    carrier.x, carrier.y, carrier.is_carrying_flag = 800, 450, True
    engine.flags["BLUE"].update(state="CARRIED", carrierPlayerId="red", x=800, y=450)

    overtime_start = 1_000 + engine.match_duration_ms
    result = engine.update(0, now_ms=overtime_start)
    assert result["isFinished"] is False
    assert engine.is_overtime is True
    assert result["events"][0]["eventType"] == "OVERTIME_TRIGGERED"

    result = engine.update(0, now_ms=overtime_start + engine.overtime_duration_ms)
    assert result["isFinished"] is True
    assert result["outcome"]["reason"] == "TIMEOUT_DRAW"
    assert result["outcome"]["isOvertime"] is True


def test_all_humans_converting_or_being_eliminated_concludes_for_zombies():
    converted = FactionSurvivalEngine("all-converted")
    converted.add_player("blue", "BLUE", ready=True)
    converted.add_player("red", "RED", ready=True)
    converted.add_player("zombie", "VOLUNTEER_ZOMBIE", ready=True)
    converted.start_match(now_ms=1_000)
    for player_id in ("blue", "red"):
        player = converted.players[player_id]
        player.infection = 100
        player.is_downed = True
        player.downed_until_ms = 1_001

    result = converted.update(0, now_ms=1_001)
    assert result["isFinished"] is True
    assert result["outcome"]["reason"] == "ALL_HUMANS_CONVERTED"
    assert all(
        converted.inventory_manager.get_player_state(player_id).faction == "ZOMBIE"
        for player_id in ("blue", "red")
    )

    eliminated = FactionSurvivalEngine("all-eliminated")
    eliminated.add_player("blue", "BLUE", ready=True)
    eliminated.add_player("red", "RED", ready=True)
    eliminated.add_player("zombie", "VOLUNTEER_ZOMBIE", ready=True)
    eliminated.start_match(now_ms=1_000)
    eliminated._eliminate_player(eliminated.players["zombie"], eliminated.players["blue"], 1_001)
    eliminated._eliminate_player(eliminated.players["zombie"], eliminated.players["red"], 1_001)
    result = eliminated.update(0, now_ms=1_001)
    assert result["isFinished"] is True
    assert result["outcome"]["reason"] == "ALL_HUMANS_ELIMINATED"


def test_zombie_attack_applies_infection_and_opens_transformation_window():
    engine = FactionSurvivalEngine("infection")
    engine.add_player("blue", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("volunteer", "VOLUNTEER_ZOMBIE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("red", "RED", "RANGER", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.0, now_ms=1000)
    zombie = engine.players["volunteer"]
    target = engine.players["blue"]
    zombie.x, zombie.y = target.x + 10, target.y

    for index in range(3):
        ack = engine.handle_action("volunteer", {
            "actionId": f"00000000-0000-4000-8000-00000000000{index + 1}",
            "actionType": "LIGHT_ATTACK",
            "targetEntityId": "blue",
        }, now_ms=1100 + index)
        assert ack["success"] is True
        engine.drain_events()

    assert target.is_downed
    assert target.infection == 100
    assert target.downed_until_ms == 9102
    assert zombie.biomass == 1
    assert engine.inventory_manager.get_player_state("volunteer").resources.biomass == 1
    engine.update(TICK_MS, now_ms=9102)
    assert target.faction == "ZOMBIE"
    assert target.is_downed is False
    assert engine.inventory_manager.get_player_state("blue").faction == "ZOMBIE"


def test_supported_class_skills_apply_damage_effects_and_cooldowns():
    engine = FactionSurvivalEngine("skills")
    engine.add_player("warrior", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("ranger", "RED", "RANGER", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    warrior = engine.players["warrior"]
    target = engine.players["ranger"]
    target.x, target.y = warrior.x + 50, warrior.y

    action = {
        "actionId": "00000000-0000-4000-8000-000000000101",
        "actionType": "USE_SKILL",
        "skillId": "HEAVY_STRIKE",
        "targetEntityId": "ranger",
    }
    first = engine.handle_action("warrior", action, now_ms=1100)
    first_damage = target.max_hp - target.hp
    cooldown = engine.handle_action(
        "warrior",
        {**action, "actionId": "00000000-0000-4000-8000-000000000102"},
        now_ms=1200,
    )

    assert first["success"] is True
    assert first_damage == 300
    assert cooldown["success"] is False
    assert cooldown["reason"] == "Skill on cooldown for 6s"
    events = engine.drain_events()
    assert any(event["eventType"] == "SKILL_USED" for event in events)


def test_tank_shield_wall_reduces_damage_for_nearby_allies():
    engine = FactionSurvivalEngine("shield")
    engine.add_player("tank", "BLUE", "TANK", now_ms=0, ready=True)
    engine.add_player("ally", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("enemy", "RED", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("enemy_ally", "RED", "RANGER", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    tank = engine.players["tank"]
    ally = engine.players["ally"]
    attacker = engine.players["enemy"]
    ally.x, ally.y = tank.x + 50, tank.y
    attacker.x, attacker.y = ally.x + 20, ally.y

    shield = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000201",
        "actionType": "USE_SKILL",
        "skillId": "SHIELD_WALL",
    }, now_ms=1100)
    attack = engine.handle_action("enemy", {
        "actionId": "00000000-0000-4000-8000-000000000202",
        "actionType": "LIGHT_ATTACK",
        "targetEntityId": "ally",
    }, now_ms=1200)

    assert shield["success"] is True
    assert attack["success"] is True
    assert ally.hp == ally.max_hp - 52
    assert ally.shielded_until_ms == 6100


def test_ranger_multi_shot_hits_up_to_three_enemies_in_aim_cone():
    engine = FactionSurvivalEngine("multi-shot")
    engine.add_player("ranger", "BLUE", "RANGER", now_ms=0, ready=True)
    engine.add_player("blue_ally", "BLUE", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("red_one", "RED", "WARRIOR", now_ms=0, ready=True)
    engine.add_player("red_two", "RED", "TANK", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    ranger = engine.players["ranger"]
    ranger.x, ranger.y = 700, 500
    engine.players["red_one"].x, engine.players["red_one"].y = 800, 500
    engine.players["red_two"].x, engine.players["red_two"].y = 850, 500

    ack = engine.handle_action("ranger", {
        "actionId": "00000000-0000-4000-8000-000000000301",
        "actionType": "USE_SKILL",
        "skillId": "MULTI_SHOT",
        "targetEntityId": "red_one",
    }, now_ms=1100)

    assert ack["success"] is True
    events = engine.drain_events()
    skill_used = next(event for event in events if event["eventType"] == "SKILL_USED")
    assert skill_used["payload"]["affectedPlayerIds"] == ["red_one", "red_two"]
    assert len([
        event
        for event in events
        if event["eventType"] == "PLAYER_DAMAGE" and event["payload"].get("skillId") == "MULTI_SHOT"
    ]) == 2


def test_fortify_boosts_tank_structure_repairs_for_eight_seconds():
    engine = FactionSurvivalEngine("fortify")
    engine.add_player("tank", "BLUE", "TANK", now_ms=0, ready=True)
    engine.add_player("enemy", "RED", "WARRIOR", now_ms=0, ready=True)
    engine.start_match(rng=lambda: 0.1, now_ms=1000)
    engine.structures["blue_castle_gate"]["currentHp"] = 1000
    engine.structures["blue_castle_gate"]["isBreached"] = False

    skill = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000401",
        "actionType": "USE_SKILL",
        "skillId": "FORTIFY",
    }, now_ms=1100)
    repair = engine.handle_action("tank", {
        "actionId": "00000000-0000-4000-8000-000000000402",
        "actionType": "REPAIR_STRUCTURE",
    }, now_ms=1200)

    assert skill["success"] is True
    assert repair["success"] is True
    assert engine.structures["blue_castle_gate"]["currentHp"] == 1378


def test_room_manager_join_ready_start_and_reconnect_grace():
    now = [1000]
    sent = []
    closed = []
    manager = FactionSurvivalRoomManager(
        send=lambda connection, message: sent.append((connection, message)),
        close=lambda connection, code, reason: closed.append((connection, code, reason)),
        clock=lambda: now[0],
        reconnect_grace_ms=100,
    )
    one, two = Connection(), Connection()
    manager.register_connection(one, "one")
    manager.register_connection(two, "two")
    for connection, player_id, role in ((one, "one", "BLUE"), (two, "two", "RED")):
        manager.handle_message(connection, {
            "type": "FS_JOIN", "protocol": "v1", "ticket": "already-validated-upstream",
            "roomId": "room", "preferredRole": role, "selectedClass": "WARRIOR",
        })
    for connection in (one, two):
        manager.handle_message(connection, {
            "type": "FS_SET_READY", "roomId": "room", "ready": True,
        })
    manager.handle_message(one, {"type": "FS_START_MATCH", "roomId": "room", "skipCountdown": True})
    assert any(msg["type"] == "FS_ROOM_JOINED" for _, msg in sent)
    assert any(msg["type"] == "FS_STATE_SNAPSHOT" and msg["status"] == "ACTIVE" for _, msg in sent)
    assert manager.rooms["room"].engine.is_match_active

    manager.handle_disconnect(two)
    assert "two" in manager.rooms["room"].disconnected_at
    reconnect = Connection()
    manager.register_connection(reconnect, "two")
    now[0] += 50
    manager.handle_message(reconnect, {
        "type": "FS_JOIN", "ticket": "validated-by-route", "roomId": "room",
        "preferredRole": "AUTO", "selectedClass": "WARRIOR",
    })
    assert "two" not in manager.rooms["room"].disconnected_at
    assert any(msg["type"] == "FS_MATCH_EVENT" and msg["eventType"] == "PLAYER_RECONNECTED" for _, msg in sent)

    manager.handle_disconnect(reconnect)
    now[0] += 101
    manager.tick()
    assert "two" not in manager.rooms["room"].engine.players
    assert "two" in manager.rooms["room"].expired
    removed = [
        message for _, message in sent
        if message.get("eventType") == "PLAYER_REMOVED"
    ]
    assert removed[-1]["payload"]["reason"] == "DISCONNECT_GRACE_EXPIRED"
    latest_snapshot = [
        message for _, message in sent
        if message.get("type") == "FS_STATE_SNAPSHOT"
    ][-1]
    assert all(player["playerId"] != "two" for player in latest_snapshot["players"])

    expired_connection = Connection()
    manager.register_connection(expired_connection, "two")
    manager.handle_message(expired_connection, {
        "type": "FS_JOIN", "ticket": "validated-by-route", "roomId": "room",
    })
    assert sent[-1][1]["code"] == "RECONNECT_GRACE_EXPIRED"
    assert closed[-1][0] is expired_connection
    assert closed[-1][1] == 1008


def test_room_manager_rate_limits_malformed_messages():
    sent = []
    connection = Connection()
    manager = FactionSurvivalRoomManager(
        send=lambda client, message: sent.append(message),
        clock=lambda: 1_000,
    )
    manager.register_connection(connection, "player")

    for _ in range(120):
        manager.handle_message(connection, {"type": "FS_PING", "timestamp": "invalid"})
    manager.handle_message(connection, {"type": "FS_PING"})

    assert sum(message["code"] == "INVALID_MESSAGE" for message in sent) == 120
    assert sent[-1]["code"] == "RATE_LIMITED"


def test_room_manager_ticks_only_active_rooms():
    manager = FactionSurvivalRoomManager(clock=lambda: 1_000)

    def add_ready_room(room_id):
        connections = [Connection(), Connection()]
        for connection, player_id in zip(connections, (f"{room_id}-one", f"{room_id}-two")):
            manager.register_connection(connection, player_id)
            manager.handle_message(connection, {
                "type": "FS_JOIN",
                "protocol": "v1",
                "ticket": "validated-by-route",
                "roomId": room_id,
                "preferredRole": "AUTO",
                "selectedClass": "WARRIOR",
            })
            manager.handle_message(connection, {
                "type": "FS_SET_READY",
                "roomId": room_id,
                "ready": True,
            })
        return connections

    active_connections = add_ready_room("active")
    add_ready_room("waiting")
    manager.handle_message(
        active_connections[0],
        {"type": "FS_START_MATCH", "roomId": "active", "skipCountdown": True},
    )

    manager.tick(now_ms=1_033)

    assert manager.rooms["active"].tick_count == 1
    assert manager.rooms["waiting"].tick_count == 0
    assert manager._tick_room_ids == {"active"}


def test_room_manager_enforces_host_and_readiness_before_start():
    sent = []
    manager = FactionSurvivalRoomManager(
        send=lambda connection, message: sent.append((connection, message)),
        clock=lambda: 1000,
    )
    host, guest = Connection(), Connection()
    manager.register_connection(host, "host")
    manager.register_connection(guest, "guest")
    for connection, player_id in ((host, "host"), (guest, "guest")):
        manager.handle_message(connection, {
            "type": "FS_JOIN",
            "ticket": "validated-by-route",
            "roomId": "room",
            "preferredRole": "AUTO",
            "selectedClass": "WARRIOR",
        })

    manager.handle_message(guest, {"type": "FS_START_MATCH", "roomId": "room", "skipCountdown": True})
    assert sent[-1][1]["code"] == "HOST_ONLY"
    manager.handle_message(host, {"type": "FS_START_MATCH", "roomId": "room", "skipCountdown": True})
    assert sent[-1][1]["code"] == "LOBBY_NOT_READY"

    manager.handle_message(host, {"type": "FS_SET_READY", "roomId": "room", "ready": True})
    assert sent[-1][1]["type"] == "FS_LOBBY_STATE"
    assert sent[-1][1]["canStart"] is False
    manager.handle_message(guest, {"type": "FS_SET_READY", "roomId": "room", "ready": True})
    assert sent[-1][1]["canStart"] is True
    manager.handle_message(host, {"type": "FS_START_MATCH", "roomId": "room", "skipCountdown": True})
    assert any(message.get("eventType") == "MATCH_START" for _, message in sent)
    assert any(
        message.get("type") == "FS_STATE_SNAPSHOT" and message.get("status") == "ACTIVE"
        for _, message in sent
    )


def test_protocol_validation_rejects_malformed_input_and_keeps_ticket_upstream_owned():
    sent = []
    manager = FactionSurvivalRoomManager(send=lambda connection, message: sent.append(message))
    conn = Connection()
    manager.register_connection(conn, "player")
    manager.handle_message(conn, {
        "type": "FS_INPUT_INTENT", "roomId": "room", "actionId": "bad",
        "dx": 9, "dy": 0, "facing": "RIGHT", "isRunning": False,
    })
    assert sent[-1]["type"] == "FS_ERROR"
    assert sent[-1]["code"] == "INVALID_MESSAGE"


def test_input_and_control_rate_limits_use_independent_windows():
    now = [1_000]
    sent = []
    connection = Connection()
    manager = FactionSurvivalRoomManager(
        send=lambda _, message: sent.append(message),
        clock=lambda: now[0],
    )
    manager.register_connection(connection, "player")
    for index in range(30):
        manager.handle_message(connection, {
            "type": "FS_INPUT_INTENT",
            "roomId": "room",
            "actionId": f"00000000-0000-4000-8000-{index:012d}",
            "dx": 0,
            "dy": 0,
            "facing": "RIGHT",
            "isRunning": False,
        })
    manager.handle_message(connection, {
        "type": "FS_INPUT_INTENT",
        "roomId": "room",
        "actionId": "00000000-0000-4000-8000-000000000999",
        "dx": 0,
        "dy": 0,
        "facing": "RIGHT",
        "isRunning": False,
    })
    for _ in range(120):
        manager.handle_message(connection, {"type": "FS_PING"})
    manager.handle_message(connection, {"type": "FS_PING"})

    rate_limited = [message for message in sent if message.get("code") == "RATE_LIMITED"]
    assert len(rate_limited) == 2
    assert sum(message["type"] == "FS_PONG" for message in sent) == 120


def _fs_join_ready(manager, host, guest):
    for connection, player_id in ((host, "host"), (guest, "guest")):
        manager.handle_message(connection, {
            "type": "FS_JOIN",
            "ticket": "validated-by-route",
            "roomId": "room",
            "preferredRole": "AUTO",
            "selectedClass": "WARRIOR",
        })
    manager.handle_message(host, {"type": "FS_SET_READY", "roomId": "room", "ready": True})
    manager.handle_message(guest, {"type": "FS_SET_READY", "roomId": "room", "ready": True})


def test_countdown_auto_starts_match_after_duration():
    sent = []
    manager = FactionSurvivalRoomManager(send=lambda connection, message: sent.append((connection, message)), clock=None)
    host, guest = Connection(), Connection()
    manager.register_connection(host, "host")
    manager.register_connection(guest, "guest")
    _fs_join_ready(manager, host, guest)
    manager.handle_message(host, {"type": "FS_START_MATCH", "roomId": "room"})
    # Match must not start immediately; countdown begins instead.
    assert not any(message.get("eventType") == "MATCH_START" for _, message in sent)
    lobby_states = [message for _, message in sent if message.get("type") == "FS_LOBBY_STATE"]
    assert lobby_states[-1]["countdownDeadlineMs"] is not None
    # Readiness is locked while counting down.
    manager.handle_message(guest, {"type": "FS_SET_READY", "roomId": "room", "ready": False})
    assert any(message.get("code") == "COUNTDOWN_ACTIVE" for _, message in sent)
    # With a real clock, the match starts automatically once the deadline passes.
    time.sleep(4)
    assert any(message.get("eventType") == "MATCH_START" for _, message in sent)


def test_host_can_cancel_countdown():
    sent = []
    manager = FactionSurvivalRoomManager(send=lambda connection, message: sent.append((connection, message)), clock=None)
    host, guest = Connection(), Connection()
    manager.register_connection(host, "host")
    manager.register_connection(guest, "guest")
    _fs_join_ready(manager, host, guest)
    manager.handle_message(host, {"type": "FS_START_MATCH", "roomId": "room"})
    assert sent[-1][1]["type"] == "FS_LOBBY_STATE"
    assert sent[-1][1]["countdownDeadlineMs"] is not None
    # Non-host cannot cancel.
    manager.handle_message(guest, {"type": "FS_CANCEL_START", "roomId": "room"})
    assert any(message.get("code") == "HOST_ONLY" for _, message in sent)
    # Host cancels.
    manager.handle_message(host, {"type": "FS_CANCEL_START", "roomId": "room"})
    lobby_states = [message for _, message in sent if message.get("type") == "FS_LOBBY_STATE"]
    assert lobby_states[-1]["countdownDeadlineMs"] is None
    time.sleep(4)
    assert not any(message.get("eventType") == "MATCH_START" for _, message in sent)
    # After cancellation, a fresh start (skipping countdown) still works.
    manager.handle_message(host, {"type": "FS_START_MATCH", "roomId": "room", "skipCountdown": True})
    assert any(message.get("eventType") == "MATCH_START" for _, message in sent)
