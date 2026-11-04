"""Security, session verification and access tokens for Love Lab and Pet World."""

import hmac
import hashlib
import os
import time
from typing import Optional
from fastapi import HTTPException, Request, Response, status

from app.config.settings import settings

LOVE_LAB_PASSWORD_ENV_VAR = "LOVE_LAB_ACCESS_PASSWORD"
DEFAULT_LOVE_LAB_PASSWORD = "1997"
LOVE_LAB_COOKIE_NAME = "devnexus_love_lab_session"
DEFAULT_SECRET_SALT = "devnexus_love_lab_secret_salt_2026"
SESSION_TTL_SECONDS = 86400  # 24 hours


def get_secret_salt() -> str:
    """Retrieve secret salt from OS environment or loaded settings."""
    return os.getenv("LOVE_LAB_SECRET_SALT") or getattr(settings, "love_lab_secret_salt", DEFAULT_SECRET_SALT)


def get_expected_love_lab_password() -> str:
    """Read password from server environment or application settings. Defaults strictly to '1997'."""
    env_val = os.getenv(LOVE_LAB_PASSWORD_ENV_VAR)
    if env_val:
        return env_val
    return getattr(settings, "love_lab_access_password", DEFAULT_LOVE_LAB_PASSWORD)


def generate_session_token(subject: str = "creator") -> str:
    """Create a signed, tamper-proof session token."""
    expires_at = int(time.time()) + SESSION_TTL_SECONDS
    payload = f"{subject}:{expires_at}"
    salt = get_secret_salt()
    signature = hmac.new(
        salt.encode("utf-8"),
        payload.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()
    return f"{payload}:{signature}"


def verify_session_token(token: Optional[str]) -> bool:
    """Verify session token signature and expiration without external storage."""
    if not token or ":" not in token:
        return False
    parts = token.split(":")
    if len(parts) != 3:
        return False
    subject, expires_at_str, signature = parts
    try:
        expires_at = int(expires_at_str)
    except ValueError:
        return False
    if time.time() > expires_at:
        return False
    payload = f"{subject}:{expires_at}"
    salt = get_secret_salt()
    expected_sig = hmac.new(
        salt.encode("utf-8"),
        payload.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()
    return hmac.compare_digest(signature, expected_sig)


def verify_love_lab_password(provided_password: str) -> bool:
    """Constant-time comparison against configured server password."""
    expected = get_expected_love_lab_password()
    return hmac.compare_digest(provided_password.strip(), expected.strip())


async def require_love_lab_session(request: Request) -> bool:
    """Dependency for protected Love Lab studio endpoints."""
    # Check HttpOnly Cookie first, fallback to Authorization header if sent
    token = request.cookies.get(LOVE_LAB_COOKIE_NAME)
    if not token:
        auth_header = request.headers.get("Authorization")
        if auth_header and auth_header.startswith("Bearer "):
            token = auth_header.split(" ", 1)[1]
    if not verify_session_token(token):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Love Lab is locked. Please unlock with password first.",
        )
    return True
