import pytest
from fastapi.testclient import TestClient


def _make_sample_pet(pet_id: str, species_id: str = "fox_flame", slot: int = 0):
    return {
        "petId": pet_id,
        "speciesId": species_id,
        "name": f"Beast_{pet_id}",
        "level": 10,
        "stars": 2,
        "bond": 50,
        "formationSlot": slot,
    }


def _make_sample_team(prefix: str):
    species_list = ["fox_flame", "rabbit_moon", "aqua_turtle", "ember_lizard"]
    return [_make_sample_pet(f"{prefix}_pet_{i}", species_list[i], i) for i in range(4)]


def receive_until(ws, expected_type: str, max_skips: int = 15):
    for _ in range(max_skips):
        msg = ws.receive_json()
        if msg.get("type") == expected_type:
            return msg
    raise AssertionError(f"Did not receive expected message type: {expected_type}")


def test_custom_room_4v4_forwarding_and_match_start(client: TestClient):
    """P001 & P003: Verify ROOM_START correctly forwards full 4-unit teams to both host and guest."""
    team_a = _make_sample_team("host")
    team_b = _make_sample_team("guest")

    with client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_host_4v4") as ws_host, \
         client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_guest_4v4") as ws_guest:

        receive_until(ws_host, "CONNECTION_ESTABLISHED")
        receive_until(ws_guest, "CONNECTION_ESTABLISHED")

        # Update presence
        ws_host.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_host_4v4", "displayName": "Host Player"}})
        receive_until(ws_host, "PVP_PROFILE")

        ws_guest.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_guest_4v4", "displayName": "Guest Player"}})
        receive_until(ws_guest, "PVP_PROFILE")

        # Host creates room with 4v4 team
        ws_host.send_json({
            "type": "ROOM_CREATE",
            "data": {
                "sessionId": "sess_host_4v4",
                "roomCode": "ROOM4V4",
                "pet": team_a[0],
                "team": team_a,
            }
        })
        created = receive_until(ws_host, "ROOM_CREATED")
        assert created["data"]["room"]["roomCode"] == "ROOM4V4"

        # Guest joins room with 4v4 team
        ws_guest.send_json({
            "type": "ROOM_JOIN",
            "data": {
                "sessionId": "sess_guest_4v4",
                "roomCode": "ROOM4V4",
                "pet": team_b[0],
                "team": team_b,
            }
        })
        guest_updated = receive_until(ws_guest, "ROOM_UPDATED")
        assert guest_updated["data"]["room"]["status"] == "ready"
        host_updated = receive_until(ws_host, "ROOM_UPDATED")
        assert host_updated["data"]["room"]["status"] == "ready"

        # Host starts match
        ws_host.send_json({
            "type": "ROOM_START",
            "data": {
                "sessionId": "sess_host_4v4",
                "roomCode": "ROOM4V4",
            }
        })

        host_match = receive_until(ws_host, "MATCH_FOUND")
        guest_match = receive_until(ws_guest, "MATCH_FOUND")

        # P001 & P003 check: host receives full 4-unit yourTeam and 4-unit opponent.team
        host_your_team = host_match["data"].get("yourTeam")
        host_opp_team = host_match["data"]["opponent"].get("team")
        assert host_your_team is not None and len(host_your_team) == 4
        assert host_opp_team is not None and len(host_opp_team) == 4

        # guest receives full 4-unit yourTeam and 4-unit opponent.team
        guest_your_team = guest_match["data"].get("yourTeam")
        guest_opp_team = guest_match["data"]["opponent"].get("team")
        assert guest_your_team is not None and len(guest_your_team) == 4
        assert guest_opp_team is not None and len(guest_opp_team) == 4

        # Check petId integrity
        assert [p["petId"] for p in host_your_team] == [p["petId"] for p in team_a]
        assert [p["petId"] for p in host_opp_team] == [p["petId"] for p in team_b]


def test_pvp_heal_support_and_turn_resolution(client: TestClient):
    """P002: Verify heal/support skill restores HP to friendly unit and does NOT deal damage to opponent."""
    team_a = _make_sample_team("a")
    team_b = _make_sample_team("b")

    with client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_heal_a") as ws_a, \
         client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_heal_b") as ws_b:

        receive_until(ws_a, "CONNECTION_ESTABLISHED")
        receive_until(ws_b, "CONNECTION_ESTABLISHED")

        ws_a.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_heal_a", "displayName": "Player A"}})
        receive_until(ws_a, "PVP_PROFILE")

        ws_b.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_heal_b", "displayName": "Player B"}})
        receive_until(ws_b, "PVP_PROFILE")

        ws_a.send_json({
            "type": "ROOM_CREATE",
            "data": {"sessionId": "sess_heal_a", "roomCode": "HEALRM", "pet": team_a[0], "team": team_a}
        })
        receive_until(ws_a, "ROOM_CREATED")

        ws_b.send_json({
            "type": "ROOM_JOIN",
            "data": {"sessionId": "sess_heal_b", "roomCode": "HEALRM", "pet": team_b[0], "team": team_b}
        })
        receive_until(ws_b, "ROOM_UPDATED")
        receive_until(ws_a, "ROOM_UPDATED")

        ws_a.send_json({
            "type": "ROOM_START",
            "data": {"sessionId": "sess_heal_a", "roomCode": "HEALRM"}
        })

        match_a = receive_until(ws_a, "MATCH_FOUND")
        match_b = receive_until(ws_b, "MATCH_FOUND")

        room_id = match_a["data"]["roomId"]

        # Find unit and skill for Player B: rabbit_moon has heal_herbs (power 0, healPercent 10)
        rabbit_b = next(p for p in match_b["data"]["yourTeam"] if p["speciesId"] == "rabbit_moon")
        heal_skill = next(s for s in rabbit_b["skills"] if s["id"] == "heal_herbs")
        assert heal_skill["power"] == 0
        assert heal_skill["healPercent"] == 10

        # Player A casts attack: flame_fang on rabbit_b
        fox_a = match_a["data"]["yourTeam"][0]
        attack_skill = fox_a["skills"][0]

        # Duplicate action check (P006): Submit A's action
        ws_a.send_json({
            "type": "ACTION_SUBMIT",
            "data": {
                "roomId": room_id,
                "turnId": 1,
                "skillId": attack_skill["id"],
                "targetId": rabbit_b["petId"],
                "petInstanceId": fox_a["petId"],
            }
        })
        ack_a = receive_until(ws_a, "ACTION_ACCEPTED")
        assert ack_a["data"]["turnId"] == 1

        # Submit duplicate from A -> should be rejected
        ws_a.send_json({
            "type": "ACTION_SUBMIT",
            "data": {
                "roomId": room_id,
                "turnId": 1,
                "skillId": attack_skill["id"],
                "targetId": rabbit_b["petId"],
                "petInstanceId": fox_a["petId"],
            }
        })
        rej_dup = receive_until(ws_a, "ACTION_REJECTED")
        assert rej_dup["data"]["reason"] == "duplicate_action"

        # Submit stale/invalid turn -> should be rejected
        ws_b.send_json({
            "type": "ACTION_SUBMIT",
            "data": {
                "roomId": room_id,
                "turnId": 999,
                "skillId": heal_skill["id"],
                "targetId": rabbit_b["petId"],
                "petInstanceId": rabbit_b["petId"],
            }
        })
        rej_turn = receive_until(ws_b, "ACTION_REJECTED")
        assert rej_turn["data"]["reason"] == "invalid_turn"

        # Now Player B casts heal_herbs targeting rabbit_b (ally in team B!)
        ws_b.send_json({
            "type": "ACTION_SUBMIT",
            "data": {
                "roomId": room_id,
                "turnId": 1,
                "skillId": heal_skill["id"],
                "targetId": rabbit_b["petId"],
                "petInstanceId": rabbit_b["petId"],
            }
        })
        ack_b = receive_until(ws_b, "ACTION_ACCEPTED")
        assert ack_b["data"]["turnId"] == 1

        # Turn resolution arrives at both clients
        resolved_a = receive_until(ws_a, "PVP_TURN_RESOLVED")
        resolved_b = receive_until(ws_b, "PVP_TURN_RESOLVED")

        events = resolved_a["data"]["events"]
        assert len(events) == 2

        # Event 1: Player A attack (fire vs nature -> 1.4x element multiplier)
        attack_event = next(ev for ev in events if ev["actorId"] == "sess_heal_a")
        assert attack_event["actionType"] == "attack"
        assert attack_event["damageDealt"] > 0
        assert attack_event["healAmount"] == 0
        assert attack_event["targetPetId"] == rabbit_b["petId"]
        assert attack_event.get("elementMultiplier") == 1.4

        # Event 2: Player B heal (P002 verification)
        heal_event = next(ev for ev in events if ev["actorId"] == "sess_heal_b")
        assert heal_event["actionType"] == "heal"
        assert heal_event["damageDealt"] == 0
        assert heal_event["healAmount"] > 0
        # Target must be the friendly ally, not an enemy!
        assert heal_event["targetPetId"] == rabbit_b["petId"]


def test_pvp_disconnect_grace(client: TestClient):
    """P007: Verify opponent disconnect broadcasts OPPONENT_DISCONNECTED with grace seconds."""
    team_a = _make_sample_team("disc_a")
    team_b = _make_sample_team("disc_b")

    with client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_disc_a") as ws_a:
        receive_until(ws_a, "CONNECTION_ESTABLISHED")
        ws_a.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_disc_a", "displayName": "Player Disc A"}})
        receive_until(ws_a, "PVP_PROFILE")

        with client.websocket_connect("/api/battle-pets/ws/pvp/lobby?guest_id=guest_disc_b") as ws_b:
            receive_until(ws_b, "CONNECTION_ESTABLISHED")
            ws_b.send_json({"type": "PRESENCE_UPDATE", "data": {"sessionId": "sess_disc_b", "displayName": "Player Disc B"}})
            receive_until(ws_b, "PVP_PROFILE")

            ws_a.send_json({
                "type": "ROOM_CREATE",
                "data": {"sessionId": "sess_disc_a", "roomCode": "DISCRM", "pet": team_a[0], "team": team_a}
            })
            receive_until(ws_a, "ROOM_CREATED")

            ws_b.send_json({
                "type": "ROOM_JOIN",
                "data": {"sessionId": "sess_disc_b", "roomCode": "DISCRM", "pet": team_b[0], "team": team_b}
            })
            receive_until(ws_b, "ROOM_UPDATED")
            receive_until(ws_a, "ROOM_UPDATED")

            ws_a.send_json({
                "type": "ROOM_START",
                "data": {"sessionId": "sess_disc_a", "roomCode": "DISCRM"}
            })

            receive_until(ws_a, "MATCH_FOUND")
            receive_until(ws_b, "MATCH_FOUND")
            # B closes/disconnects unexpectedly
            ws_b.close()

        # Player A receives OPPONENT_DISCONNECTED
        disc_msg = receive_until(ws_a, "OPPONENT_DISCONNECTED")
        assert disc_msg["data"]["graceSeconds"] == 30
