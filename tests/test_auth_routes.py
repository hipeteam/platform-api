def test_canonical_login_and_retired_routes(client):
    register_body = {
        "username": "authuser",
        "email": "authuser@example.com",
        "display_name": "Auth User",
        "password": "ValidPassword123",
    }
    # Register via anima/accounts (the registration entry point)
    reg_res = client.post("/api/anima/accounts/register", json=register_body)
    assert reg_res.status_code == 201
    token = reg_res.json()["token"]

    login_res = client.post("/api/auth/login", json={"username": "authuser", "password": "ValidPassword123"})
    assert login_res.status_code == 200
    assert login_res.json()["player"]["username"] == "authuser"
    assert login_res.json()["access_token"] == login_res.json()["token"]
    assert login_res.json()["workspace_id"] is None

    identifier_login = client.post(
        "/api/auth/login",
        json={"identifier": "authuser", "password": "ValidPassword123"},
    )
    assert identifier_login.status_code == 200
    assert identifier_login.json()["player"]["username"] == "authuser"

    # Test /api/auth/me
    me_res = client.get("/api/auth/me", headers={"Authorization": f"Bearer {token}"})
    assert me_res.status_code == 200
    assert me_res.json()["username"] == "authuser"

    for old_path in (
        "/api/accounts/login",
        "/api/anima/accounts/login",
        "/api/ai-hub/auth/login",
    ):
        response = client.post(old_path, json={"username": "authuser", "password": "ValidPassword123"})
        assert response.status_code == 404
