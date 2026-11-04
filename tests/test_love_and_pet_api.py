import os
import pytest
from app.services.love_lab.security import get_expected_love_lab_password, verify_love_lab_password


def test_love_lab_unlock_flow(client):
    # 1. Unlocked check should be false without cookie
    res = client.get("/api/love-lab/session")
    assert res.status_code == 200
    assert res.json()["authenticated"] is False

    # 2. Try wrong password
    res = client.post("/api/love-lab/unlock", json={"password": "wrong"})
    assert res.status_code == 401

    # 3. Unlock with valid password '1997'
    res = client.post("/api/love-lab/unlock", json={"password": "1997"})
    assert res.status_code == 200
    data = res.json()
    assert data["authenticated"] is True
    assert "token" in data
    token = data["token"]

    # 4. Access experiences list using Bearer token
    res = client.get("/api/love-lab/experiences", headers={"Authorization": f"Bearer {token}"})
    assert res.status_code == 200
    assert isinstance(res.json(), list)

    # 5. Create draft confession experience
    res = client.post(
        "/api/love-lab/experiences",
        json={
            "type": "confession",
            "title": "Will You Be Mine?",
            "recipient_name": "Sweetheart",
        },
        headers={"Authorization": f"Bearer {token}"},
    )
    assert res.status_code == 200
    exp = res.json()
    assert exp["recipient_name"] == "Sweetheart"
    assert "slug" in exp
    slug = exp["slug"]

    # 6. Public can view experience by slug without auth
    res = client.get(f"/api/love-lab/public/{slug}")
    assert res.status_code == 200
    pub = res.json()
    assert pub["recipient_name"] == "Sweetheart"

    # 7. Public accept endpoint
    res = client.post(f"/api/love-lab/public/{slug}/accept")
    assert res.status_code == 200
    assert res.json()["success"] is True


def test_love_lab_env_password_override(monkeypatch):
    monkeypatch.setenv("LOVE_LAB_ACCESS_PASSWORD", "custom_secret_pass_123")
    assert get_expected_love_lab_password() == "custom_secret_pass_123"
    assert verify_love_lab_password("custom_secret_pass_123") is True
    assert verify_love_lab_password("1997") is False


def test_virtual_pet_flow(client):
    import uuid
    random_user = f"test_user_{uuid.uuid4().hex[:8]}"

    # 1. Species catalog
    res = client.get("/api/pet-world/species")
    assert res.status_code == 200
    species_list = res.json()
    assert len(species_list) >= 3
    species_ids = [s["id"] for s in species_list]
    assert "cat_tuxedo" in species_ids

    # 2. Adopt a pet
    res = client.post(
        "/api/pet-world/adopt",
        json={"species_id": "cat_tuxedo", "name": "Mochi"},
        params={"user_id": random_user},
    )
    assert res.status_code == 200
    pet = res.json()
    assert pet["name"] == "Mochi"
    assert pet["hunger"] == 85.0
    assert pet["stage"] == "baby"

    # 3. Feed action
    res = client.post(
        "/api/pet-world/action",
        json={"action": "feed"},
        params={"user_id": random_user},
    )
    assert res.status_code == 200
    data = res.json()
    assert data["success"] is True
    assert data["pet"]["hunger"] >= 85.0
    assert data["pet"]["xp"] > 0
