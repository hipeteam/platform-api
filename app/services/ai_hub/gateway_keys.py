import hashlib
import secrets
from datetime import datetime, timezone

from app.models.ai_hub import GatewayApiKey
from fastapi import HTTPException, Request, status
from sqlalchemy.orm import Session


def hash_gateway_key(raw_key: str) -> str:
    return hashlib.sha256(raw_key.encode("utf-8")).hexdigest()


def create_gateway_key(*, name: str, workspace_id: int, scopes: list[str], expires_at: datetime | None = None) -> tuple[GatewayApiKey, str]:
    raw_key = "aikh_" + secrets.token_urlsafe(32)
    record = GatewayApiKey(
        workspace_id=workspace_id,
        name=name,
        key_hash=hash_gateway_key(raw_key),
        scopes_json=scopes,
        expires_at=expires_at,
    )
    return record, raw_key


def is_gateway_key_active(record: GatewayApiKey, required_scope: str | None = None, now: datetime | None = None) -> bool:
    if record.revoked_at is not None:
        return False
    current = now or datetime.now(timezone.utc)
    if record.expires_at is not None and record.expires_at <= current:
        return False
    return required_scope is None or required_scope in (record.scopes_json or [])


def authenticate_gateway_key(request: Request, db: Session, required_scope: str | None = None) -> GatewayApiKey:
    header = request.headers.get("Authorization", "")
    scheme, _, raw_key = header.partition(" ")
    if scheme.lower() != "bearer" or not raw_key.startswith("aikh_"):
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Gateway authentication required")
    record = db.query(GatewayApiKey).filter(GatewayApiKey.key_hash == hash_gateway_key(raw_key)).one_or_none()
    if record is None or not is_gateway_key_active(record, required_scope):
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid or inactive gateway key")
    return record
