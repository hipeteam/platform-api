def test_auth_and_accounts_routes_alias(client):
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

    # Test /api/auth/login (unified login using identifier)
    login_res = client.post("/api/auth/login", json={"identifier": "authuser", "password": "ValidPassword123"})
    assert login_res.status_code == 200
    assert login_res.json()["player"]["username"] == "authuser"

    # Keep accepting the legacy field used by older frontend clients.
    legacy_login_res = client.post("/api/auth/login", json={"username": "authuser", "password": "ValidPassword123"})
    assert legacy_login_res.status_code == 200
    assert legacy_login_res.json()["player"]["username"] == "authuser"

    # Test /api/auth/me
    me_res = client.get("/api/auth/me", headers={"Authorization": f"Bearer {token}"})
    assert me_res.status_code == 200
    assert me_res.json()["username"] == "authuser"

    # Test /api/accounts/login
    acc_login_res = client.post("/api/accounts/login", json={"identifier": "authuser", "password": "ValidPassword123"})
    assert acc_login_res.status_code == 200
    assert acc_login_res.json()["player"]["username"] == "authuser"

    # Test /api/anima/accounts/login (legacy compatibility)
    legacy_res = client.post("/api/anima/accounts/login", json={"identifier": "authuser", "password": "ValidPassword123"})
    assert legacy_res.status_code == 200
    assert legacy_res.json()["player"]["username"] == "authuser"