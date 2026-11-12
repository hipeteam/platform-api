from fastapi.testclient import TestClient


def test_guest_progress_binds_once_and_downloads_on_another_login(client: TestClient) -> None:
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "hiep",
            "email": "hiep@example.com",
            "display_name": "Hiệp",
            "password": "secret12",
        },
    )
    assert registered.status_code == 201
    token = registered.json()["token"]
    headers = {"Authorization": f"Bearer {token}"}

    empty = client.get("/api/anima/accounts/save", headers=headers)
    assert empty.status_code == 200
    assert empty.json()["revision"] == 0

    guest_save = {"beasts": [{"speciesId": "gale_falcon", "level": 4}], "resources": {"gems": 20, "gold": 900}}
    written = client.put(
        "/api/anima/accounts/save",
        headers=headers,
        json={"base_revision": 0, "snapshot": guest_save},
    )
    assert written.status_code == 200
    assert written.json()["revision"] == 1

    stale = client.put(
        "/api/anima/accounts/save",
        headers=headers,
        json={"base_revision": 0, "snapshot": {"beasts": []}},
    )
    assert stale.status_code == 409

    other_device = client.post(
        "/api/anima/accounts/login",
        json={"username": "hiep", "password": "secret12"},
    )
    assert other_device.status_code == 200
    downloaded = client.get(
        "/api/anima/accounts/save",
        headers={"Authorization": f"Bearer {other_device.json()['token']}"},
    )
    assert downloaded.json()["snapshot"]["beasts"][0]["speciesId"] == "gale_falcon"
    assert downloaded.json()["revision"] == 1

    cheated = client.put(
        "/api/anima/accounts/save",
        headers=headers,
        json={
            "base_revision": 1,
            "snapshot": {
                "season": "newbie-2026-11-07-r2",
                "beasts": [{"instanceId": "beast-1", "speciesId": "gale_falcon", "level": 65, "stars": 5}],
                "resources": {"gems": 900000, "gold": 900},
            },
        },
    )
    assert cheated.status_code == 422
    kept = client.get("/api/anima/accounts/save", headers=headers)
    assert kept.json()["snapshot"]["resources"]["gems"] == 20
    assert kept.json()["revision"] == 1


def test_register_rejects_duplicate_username_and_bad_password(client: TestClient) -> None:
    body = {
        "username": "nova",
        "email": "nova@example.com",
        "display_name": "Nova",
        "password": "secret12",
    }
    assert client.post("/api/anima/accounts/register", json=body).status_code == 201
    conflict = client.post(
        "/api/anima/accounts/register",
        json={**body, "email": "other@example.com"},
    )
    assert conflict.status_code == 409
    denied = client.post("/api/anima/accounts/login", json={"username": "nova", "password": "wrong-pass"})
    weak = client.post(
        "/api/anima/accounts/register",
        json={"username": "demo", "email": "demo2@example.com", "display_name": "Demo", "password": "secret12"},
    )
    short = client.post(
        "/api/anima/accounts/register",
        json={"username": "river", "email": "river@example.com", "display_name": "River", "password": "secret1"},
    )
    assert denied.status_code == 401
    missing = client.post("/api/anima/accounts/login", json={"username": "nobody", "password": "secret12"})
    assert missing.status_code == 404
    assert weak.status_code == 422
    assert short.status_code == 422
    client.cookies.clear()
    assert client.get("/api/anima/accounts/save").status_code == 401


def test_profile_update_changes_name_and_email_without_changing_username(client: TestClient) -> None:
    first = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "hiep",
            "email": "hiep@example.com",
            "display_name": "Hiệp",
            "password": "secret12",
        },
    )
    second = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "nova",
            "email": "nova@example.com",
            "display_name": "Nova",
            "password": "secret12",
        },
    )
    assert first.status_code == 201
    assert second.status_code == 201
    headers = {"Authorization": f"Bearer {first.json()['token']}"}

    updated = client.patch(
        "/api/anima/accounts/profile",
        headers=headers,
        json={"display_name": "Hiệp Mới", "email": "hiep2@example.com"},
    )
    assert updated.status_code == 200
    assert updated.json()["username"] == "hiep"
    assert updated.json()["display_name"] == "Hiệp Mới"
    assert updated.json()["email"] == "hiep2@example.com"

    taken = client.patch(
        "/api/anima/accounts/profile",
        headers=headers,
        json={"display_name": "Hiệp Mới", "email": "nova@example.com"},
    )
    assert taken.status_code == 409

    relogin = client.post(
        "/api/anima/accounts/login",
        json={"username": "hiep2@example.com", "password": "secret12"},
    )
    assert relogin.status_code == 200
    assert relogin.json()["player"]["display_name"] == "Hiệp Mới"


def test_player_session_refresh(client: TestClient) -> None:
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "player_ref",
            "email": "player_ref@example.com",
            "display_name": "PlayerRef",
            "password": "secret123",
        },
    )
    assert registered.status_code == 201
    old_token = registered.json()["token"]

    refreshed = client.post(
        "/api/anima/accounts/refresh",
        headers={"Authorization": f"Bearer {old_token}"},
    )
    assert refreshed.status_code == 200
    new_token = refreshed.json()["token"]
    assert new_token != ""
    assert refreshed.json()["player"]["username"] == "player_ref"

    revoked = client.get("/api/anima/accounts/save", headers={"Authorization": f"Bearer {old_token}"})
    assert revoked.status_code == 401
    old_token = new_token

    # Also check /api/auth/refresh works
    refreshed_auth = client.post(
        "/api/auth/refresh",
        headers={"Authorization": f"Bearer {new_token}"},
    )
    assert refreshed_auth.status_code == 200
    assert refreshed_auth.json()["player"]["username"] == "player_ref"


def test_save_guard_accepts_day_7_check_in_and_afk_food(client: TestClient) -> None:
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "guard_user",
            "email": "guard@example.com",
            "display_name": "GuardUser",
            "password": "secret123",
        },
    )
    assert registered.status_code == 201
    token = registered.json()["token"]
    headers = {"Authorization": f"Bearer {token}"}

    base_save = {
        "season": "newbie-2026-11-07-r2",
        "beasts": [{"instanceId": "b1", "speciesId": "gale_falcon", "level": 1, "stars": 1}],
        "resources": {"gems": 50, "gold": 1000, "shards": 10, "foodBait": 8, "stamina": 10},
    }
    res0 = client.put("/api/anima/accounts/save", headers=headers, json={"base_revision": 0, "snapshot": base_save})
    assert res0.status_code == 200

    # Legitimate Day 7 Check-in (+150 Gems, +2000 Gold, +5 FoodBait, +25 Shards)
    day7_save = {
        **base_save,
        "resources": {
            "gems": 50 + 150,
            "gold": 1000 + 2000,
            "shards": 10 + 25,
            "foodBait": 8 + 5,
            "stamina": 10,
        },
    }
    res1 = client.put("/api/anima/accounts/save", headers=headers, json={"base_revision": 1, "snapshot": day7_save})
    assert res1.status_code == 200
    assert res1.json()["revision"] == 2

    # Legitimate 8h AFK harvest (+48 FoodBait, +4320 Gold)
    afk_save = {
        **day7_save,
        "resources": {
            "gems": 200,
            "gold": 3000 + 4320,
            "shards": 35,
            "foodBait": 13 + 48,
            "stamina": 10,
        },
    }
    res2 = client.put("/api/anima/accounts/save", headers=headers, json={"base_revision": 2, "snapshot": afk_save})
    assert res2.status_code == 200
    assert res2.json()["revision"] == 3

    # Suspicious / abnormal gem mutation (+500 Gems exceeds GEM_GAIN=180) -> must be rejected with 422
    cheated_gems = {
        **afk_save,
        "resources": {
            **afk_save["resources"],
            "gems": 200 + 500,
        },
    }
    res3 = client.put("/api/anima/accounts/save", headers=headers, json={"base_revision": 3, "snapshot": cheated_gems})
    assert res3.status_code == 422
    assert "gems tăng quá một lần chơi" in res3.json()["detail"]

    # Suspicious / abnormal food mutation (+100 Food exceeds FOOD_GAIN=80) -> must be rejected with 422
    cheated_food = {
        **afk_save,
        "resources": {
            **afk_save["resources"],
            "foodBait": afk_save["resources"]["foodBait"] + 100,
        },
    }
    res4 = client.put("/api/anima/accounts/save", headers=headers, json={"base_revision": 3, "snapshot": cheated_food})
    assert res4.status_code == 422
    assert "foodBait tăng quá một lần chơi" in res4.json()["detail"]

    # Verify cloud state was NOT corrupted and remains at revision 3
    final_get = client.get("/api/anima/accounts/save", headers=headers)
    assert final_get.status_code == 200
    assert final_get.json()["revision"] == 3
    assert final_get.json()["snapshot"]["resources"]["gems"] == 200
    assert final_get.json()["snapshot"]["resources"]["foodBait"] == 13 + 48
