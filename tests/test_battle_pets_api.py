import pytest
from fastapi.testclient import TestClient
from app.main import app

client = TestClient(app)

def test_battle_pets_flow(client):
    # 1. Starters list
    res = client.get("/api/battle-pets/starters")
    assert res.status_code == 200
    starters = res.json()
    assert len(starters) == 5
    starter_ids = [s["id"] for s in starters]
    assert "ember_wolf" in starter_ids
    assert "moss_golem" in starter_ids

    # 2. Instant Starter Adoption
    test_guest = "guest_test_battle_1"
    res = client.post(
        "/api/battle-pets/adopt-starter",
        json={"species_id": "ember_wolf", "nickname": "Blaze", "guest_id": test_guest},
    )
    assert res.status_code == 200
    creature = res.json()
    assert creature["nickname"] == "Blaze"
    assert creature["element"] == "fire"
    assert creature["role"] == "attacker"
    cid = creature["id"]

    # 3. Training
    res = client.post(f"/api/battle-pets/train/{cid}", params={"guest_id": test_guest})
    assert res.status_code == 200
    c_trained = res.json()
    assert c_trained["xp"] >= 35

    # 4. PvE Battle
    res = client.post(
        "/api/battle-pets/battle/pve",
        json={"guest_id": test_guest, "creature_id": cid},
    )
    assert res.status_code == 200
    battle_data = res.json()
    assert "is_victory" in battle_data
    assert len(battle_data["combat_log"]) >= 2
    assert battle_data["coins_reward"] > 0

    # 5. Social Tamer Discovery
    res = client.get("/api/battle-pets/social/tamers", params={"exclude_guest_id": test_guest})
    assert res.status_code == 200
    tamers = res.json()
    assert len(tamers) >= 1

    # 6. Social Mischief / Raid
    target_id = tamers[0]["guest_id"]
    res = client.post(
        "/api/battle-pets/social/interact",
        json={"guest_id": test_guest, "target_guest_id": target_id, "action_type": "prank"},
    )
    assert res.status_code == 200
    assert res.json()["success"] is True

    # 7. Realtime Connection Ticket Generation
    res = client.post(
        "/api/battle-pets/realtime/ticket",
        json={"guest_id": test_guest, "room_id": "pvp_lobby"},
    )
    assert res.status_code == 200
    ticket_payload = res.json()
    assert "ticket" in ticket_payload
    assert "." in ticket_payload["ticket"]
    assert ticket_payload["guest_id"] == test_guest
    assert ticket_payload["room_id"] == "pvp_lobby"
