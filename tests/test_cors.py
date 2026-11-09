import pytest
from starlette.websockets import WebSocketDisconnect

from app.config.cors import is_origin_allowed, normalize_origin, parse_allowed_origins


def test_cors_origin_normalization_requires_an_exact_http_origin():
    assert normalize_origin(" HTTPS://Example.com:443/ ") == "https://example.com"
    assert normalize_origin("https://example.com/path") is None
    assert normalize_origin("https://user@example.com") is None
    assert normalize_origin("null") is None


def test_cors_configuration_rejects_wildcards_and_paths():
    with pytest.raises(ValueError):
        parse_allowed_origins("*")
    with pytest.raises(ValueError):
        parse_allowed_origins("https://example.com/path")


def test_cors_preflight_allows_configured_origin_and_headers(client):
    response = client.options(
        "/api/accounts/save",
        headers={
            "origin": "http://testserver",
            "access-control-request-method": "PUT",
            "access-control-request-headers": "authorization,content-type",
        },
    )

    assert response.status_code == 200
    assert response.headers["access-control-allow-origin"] == "http://testserver"
    assert response.headers["access-control-allow-credentials"] == "true"
    assert "authorization" in response.headers["access-control-allow-headers"]
    assert "content-type" in response.headers["access-control-allow-headers"]
    assert "PUT" in response.headers["access-control-allow-methods"]


def test_cors_preflight_rejects_unconfigured_origin(client):
    response = client.options(
        "/api/accounts/save",
        headers={
            "origin": "https://untrusted.example",
            "access-control-request-method": "PUT",
            "access-control-request-headers": "authorization,content-type",
        },
    )

    assert response.status_code == 400
    assert "access-control-allow-origin" not in response.headers


@pytest.mark.parametrize(
    "path",
    [
        "/api/battle-pets/ws/pvp/lobby",
        "/api/slither/ws/cors-test",
    ],
)
def test_websocket_rejects_unconfigured_browser_origins(client, path):
    with pytest.raises(WebSocketDisconnect):
        with client.websocket_connect(
            path,
            headers={"origin": "https://untrusted-preview.vercel.app"},
        ):
            pytest.fail("unconfigured WebSocket origin was accepted")


def test_origin_allowlist_normalizes_default_ports():
    assert is_origin_allowed("https://EXAMPLE.com:443", ["https://example.com"])


def test_websocket_accepts_configured_browser_origin(client):
    with client.websocket_connect(
        "/api/battle-pets/ws/pvp/lobby",
        headers={"origin": "http://testserver"},
    ) as websocket:
        assert websocket.receive_json()["type"] == "CONNECTION_ESTABLISHED"
        websocket.send_json({"type": "PING"})
        assert websocket.receive_json()["type"] == "PONG"
