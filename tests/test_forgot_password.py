"""Unit tests for forgot-password OTP and reset-password endpoints."""

import pytest
from fastapi.testclient import TestClient


def test_forgot_password_flow(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    captured_otps: list[str] = []

    # Intercept email sending to capture the generated OTP
    monkeypatch.setattr(
        "app.routes.anima_accounts.send_otp_email",
        lambda to_email, display_name, otp: captured_otps.append(otp) or True,
    )

    # 1. Register a test player
    reg = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "resetuser1",
            "email": "resetuser1@example.com",
            "display_name": "Reset Tester",
            "password": "Password123!",
        },
    )
    assert reg.status_code == 201

    # 2. Request forgot password for non-existent email
    res_404 = client.post("/api/anima/accounts/forgot-password", json={"email": "nobody@example.com"})
    assert res_404.status_code == 200

    # 3. Request forgot password for valid user
    res_ok = client.post("/api/anima/accounts/forgot-password", json={"email": "resetuser1@example.com"})
    assert res_ok.status_code == 200
    assert "mã OTP" in res_ok.json()["message"]
    assert len(captured_otps) == 1
    otp = captured_otps[0]
    assert len(otp) == 6

    # 4. Reset password with wrong OTP
    bad_res = client.post(
        "/api/anima/accounts/reset-password",
        json={
            "email": "resetuser1@example.com",
            "otp": "000000",
            "new_password": "NewSecretPassword1!",
        },
    )
    assert bad_res.status_code == 400

    # 5. Reset password with correct OTP
    good_res = client.post(
        "/api/anima/accounts/reset-password",
        json={
            "email": "resetuser1@example.com",
            "otp": otp,
            "new_password": "NewSecretPassword1!",
        },
    )
    assert good_res.status_code == 200

    # 6. Re-use the same OTP should fail
    replay_res = client.post(
        "/api/anima/accounts/reset-password",
        json={
            "email": "resetuser1@example.com",
            "otp": otp,
            "new_password": "AnotherNewPassword1!",
        },
    )
    assert replay_res.status_code == 400

    # 7. Login with old password fails
    fail_login = client.post(
        "/api/anima/accounts/login",
        json={"identifier": "resetuser1", "password": "Password123!"},
    )
    assert fail_login.status_code == 401

    # 8. Login with new password succeeds
    succ_login = client.post(
        "/api/anima/accounts/login",
        json={"identifier": "resetuser1", "password": "NewSecretPassword1!"},
    )
    assert succ_login.status_code == 200
    assert succ_login.json()["player"]["username"] == "resetuser1"