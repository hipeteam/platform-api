from datetime import datetime, timedelta, timezone

from app.models.ai_hub import GatewayApiKey
from app.services.ai_hub.gateway_keys import create_gateway_key, hash_gateway_key, is_gateway_key_active


def test_gateway_key_is_hashed_and_only_raw_value_is_returned_once():
    record, raw = create_gateway_key(name="client", workspace_id=1, scopes=["gateway:invoke"])
    assert raw.startswith("aikh_")
    assert record.key_hash == hash_gateway_key(raw)
    assert raw not in record.key_hash
    assert is_gateway_key_active(record, "gateway:invoke") is True


def test_gateway_key_expiry_revocation_and_scope_are_enforced():
    record = GatewayApiKey(workspace_id=1, name="client", key_hash="hash", scopes_json=["read"], expires_at=datetime.now(timezone.utc) - timedelta(seconds=1))
    assert is_gateway_key_active(record, "read") is False
    record.expires_at = None
    record.revoked_at = datetime.now(timezone.utc)
    assert is_gateway_key_active(record, "read") is False
