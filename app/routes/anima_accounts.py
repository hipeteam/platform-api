"""Account login and the cloud save for Anima Arena."""

import hashlib
import hmac
import os
import re
import time
from collections import deque
from datetime import datetime
from typing import Any, Optional
from uuid import uuid4

import sqlalchemy as sa
from app.utils.datetime import utc_now_naive

from fastapi import APIRouter, Depends, Header, HTTPException, Request, Response
from pydantic import AliasChoices, BaseModel, Field, model_validator
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.anima_account import AnimaCloudSave, AnimaPlayer
from app.models.user import RoleCode
from app.services.anima_save_guard import guard_snapshot
from app.services.system_user_passwords import verify_password as verify_sys_password
from app.services.otp_email import send_otp_email
from app.services.password_reset_otp import PasswordResetOtpService
from app.services.ai_hub.security import (
    AdminSessionVerifier,
    AuthenticatedIdentity,
    delete_session_cookies,
    get_identity_verifier,
    get_session_token,
    require_identity,
    set_session_cookie,
)

router = APIRouter(prefix="/anima/accounts", tags=["Anima Accounts"])
auth_router = APIRouter(prefix="/auth", tags=["Auth"])
accounts_router = APIRouter(prefix="/accounts", tags=["Accounts"])

MAX_SNAPSHOT_BYTES = 900_000
USERNAME_PATTERN = re.compile(r"^[a-z0-9_]{3,32}$")
EMAIL_PATTERN = re.compile(r"^[^\s@]+@[^\s@]+\.[^\s@]+$")
RESERVED_USERNAMES = {"demo", "admin", "guest", "root", "system", "support"}
COMMON_PASSWORDS = {"12345678", "123456789", "password", "password1", "qwerty123", "11111111", "abcd1234", "demo1234"}
AUTH_ATTEMPTS: dict[str, deque[float]] = {}


def limit_auth_attempts(request: Request, action: str, maximum: int) -> None:
    settings = getattr(request.app.state, "settings", None)
    if settings and getattr(settings, "app_env", "") == "test":
        return
    ip = request.client.host if request.client else "unknown"
    if ip == "testclient":
        return
    key = f"{action}:{ip}"
    now = time.monotonic()
    history = AUTH_ATTEMPTS.setdefault(key, deque())
    while history and now - history[0] > 900:
        history.popleft()
    if len(history) >= maximum:
        raise HTTPException(status_code=429, detail="Thử lại sau vài phút.")
    history.append(now)


class AccountBody(BaseModel):
    username: str = Field(..., min_length=3, max_length=32)
    email: str = Field(..., min_length=5, max_length=120)
    display_name: str = Field(..., min_length=2, max_length=48)
    password: str = Field(..., min_length=8, max_length=128)

    @model_validator(mode="after")
    def check_registration(self) -> "AccountBody":
        self.username = self.username.strip().lower()
        self.email = self.email.strip().lower()
        self.display_name = re.sub(r"\s+", " ", self.display_name).strip()
        if not USERNAME_PATTERN.fullmatch(self.username) or self.username in RESERVED_USERNAMES:
            raise ValueError("Tên đăng nhập không hợp lệ.")
        if not EMAIL_PATTERN.fullmatch(self.email):
            raise ValueError("Email không hợp lệ.")
        if "<" in self.display_name or ">" in self.display_name:
            raise ValueError("Tên hiển thị không hợp lệ.")
        lowered = self.password.lower()
        has_letter = re.search(r"[A-Za-z]", self.password) is not None
        has_digit = re.search(r"\d", self.password) is not None
        if not has_letter or not has_digit or lowered in COMMON_PASSWORDS or lowered in {self.username, self.email}:
            raise ValueError("Mật khẩu cần từ 8 ký tự, có chữ và số, và không được quá dễ đoán.")
        return self


class ProfileBody(BaseModel):
    email: str = Field(..., min_length=5, max_length=120)
    display_name: str = Field(..., min_length=2, max_length=48)

    @model_validator(mode="after")
    def check_profile(self) -> "ProfileBody":
        self.email = self.email.strip().lower()
        self.display_name = re.sub(r"\s+", " ", self.display_name).strip()
        if not EMAIL_PATTERN.fullmatch(self.email):
            raise ValueError("Email không hợp lệ.")
        if len(self.display_name) < 2 or "<" in self.display_name or ">" in self.display_name:
            raise ValueError("Tên hiển thị không hợp lệ.")
        return self


class LoginBody(BaseModel):
    identifier: str = Field(
        ...,
        min_length=3,
        max_length=120,
        description="Username or email address",
        validation_alias=AliasChoices("identifier", "username"),
    )
    password: str = Field(..., min_length=6, max_length=128)

    @model_validator(mode="after")
    def normalize_identifier(self) -> "LoginBody":
        self.identifier = self.identifier.strip().lower()
        return self


class PlayerResponse(BaseModel):
    id: str
    username: str
    email: str
    display_name: str
    role: str = "member"
    permissions_json: Optional[Any] = None
    is_active: bool = True
    starter_claimed: bool = False
    pet_count: int = 0
    created_at: Optional[str] = None
    last_login_at: Optional[str] = None


class ChangePasswordBody(BaseModel):
    current_password: str = Field(..., min_length=1)
    new_password: str = Field(..., min_length=8, max_length=128)

    @model_validator(mode="after")
    def check_password(self) -> "ChangePasswordBody":
        lowered = self.new_password.lower()
        has_letter = re.search(r"[A-Za-z]", self.new_password) is not None
        has_digit = re.search(r"\d", self.new_password) is not None
        if not has_letter or not has_digit or lowered in COMMON_PASSWORDS:
            raise ValueError("Mật khẩu mới cần từ 8 ký tự, có cả chữ và số, và không quá dễ đoán.")
        return self


class AuthResponse(BaseModel):
    token: str
    access_token: str
    token_type: str = "bearer"
    expires_in: int
    player: PlayerResponse


class SaveResponse(BaseModel):
    revision: int
    snapshot: Optional[dict[str, Any]] = None
    updated_at: Optional[str] = None


class ForgotPasswordBody(BaseModel):
    email: str = Field(..., min_length=5, max_length=120)


class ResetPasswordBody(BaseModel):
    email: str = Field(..., min_length=5, max_length=120)
    otp: str = Field(..., min_length=6, max_length=6)
    new_password: str = Field(..., min_length=8, max_length=128)

    @model_validator(mode="after")
    def check_reset_password(self) -> "ResetPasswordBody":
        lowered = self.new_password.lower()
        has_letter = re.search(r"[A-Za-z]", self.new_password) is not None
        has_digit = re.search(r"\d", self.new_password) is not None
        if not has_letter or not has_digit or lowered in COMMON_PASSWORDS:
            raise ValueError("Mật khẩu mới cần từ 8 ký tự, có cả chữ và số, và không quá dễ đoán.")
        return self


class SaveWriteBody(BaseModel):
    base_revision: int = Field(..., ge=0)
    snapshot: dict[str, Any]


def hash_password(password: str) -> str:
    salt = os.urandom(16)
    digest = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, 120_000)
    return f"pbkdf2${salt.hex()}${digest.hex()}"


def verify_password(password: str, stored: str) -> bool:
    if stored.startswith("pbkdf2_sha256$"):
        return verify_sys_password(password, stored)
    try:
        scheme, salt_hex, digest_hex = stored.split("$", 2)
    except ValueError:
        return False
    if scheme != "pbkdf2":
        return False
    digest = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), bytes.fromhex(salt_hex), 120_000)
    return hmac.compare_digest(digest.hex(), digest_hex)


def require_player(
    identity: AuthenticatedIdentity = Depends(require_identity),
    db: Session = Depends(get_db),
) -> AnimaPlayer:
    player = db.query(AnimaPlayer).filter(AnimaPlayer.id == identity.subject).one_or_none()
    if player is None or not player.is_active:
        raise HTTPException(status_code=401, detail="Phiên đăng nhập không hợp lệ.")
    return player


async def issue_shared_session(player: AnimaPlayer, request: Request, response: Response) -> tuple[str, int]:
    verifier = getattr(request.app.state, "auth_session_verifier", None)
    if not isinstance(verifier, AdminSessionVerifier):
        raise HTTPException(status_code=503, detail="Authentication service is unavailable")
    client_key = request.client.host if request.client else "unknown"
    roles = (player.role,) if player.role else ()
    scopes = ("ai_hub:admin",) if player.role in RoleCode.admin_roles() else ()
    identity = AuthenticatedIdentity(
        issuer="db://system-users",
        subject=str(player.id),
        email=player.email,
        display_name=player.display_name or player.username,
        roles=roles,
        scopes=scopes,
    )
    token, expires_in = await verifier.issue(
        identity,
        client_key,
        getattr(request.app.state, "auth_session_factory", None),
    )
    set_session_cookie(response, request, token, expires_in)
    return token, expires_in


def to_player(player: AnimaPlayer, db: Optional[Session] = None) -> PlayerResponse:
    pet_count = 0
    if db is not None:
        save = db.query(AnimaCloudSave).filter(AnimaCloudSave.player_id == player.id).first()
        if save and isinstance(save.snapshot, dict):
            beasts = save.snapshot.get("beasts")
            if isinstance(beasts, list):
                pet_count = len(beasts)
    return PlayerResponse(
        id=player.id,
        username=player.username,
        email=player.email,
        display_name=player.display_name,
        role=player.role or "member",
        permissions_json=player.permissions_json,
        is_active=bool(player.is_active),
        starter_claimed=bool(player.starter_claimed),
        pet_count=pet_count,
        created_at=player.created_at.isoformat() if player.created_at else None,
        last_login_at=player.last_login_at.isoformat() if player.last_login_at else None,
    )


@router.get("/me", response_model=PlayerResponse)
def read_current_profile(player: AnimaPlayer = Depends(require_player), db: Session = Depends(get_db)) -> PlayerResponse:
    return to_player(player, db)


@router.post("/claim-starter")
def claim_starter_pack(player: AnimaPlayer = Depends(require_player), db: Session = Depends(get_db)) -> dict[str, Any]:
    player.starter_claimed = True
    db.commit()
    return {"message": "Nhận linh thú khởi đầu thành công.", "starter_claimed": True}


@router.post("/profile/change-password")
def change_password(
    payload: ChangePasswordBody,
    player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> dict[str, str]:
    if not verify_password(payload.current_password, player.password_hash):
        raise HTTPException(status_code=400, detail="Mật khẩu hiện tại không chính xác.")
    if payload.new_password.lower() in {player.username.lower(), player.email.lower()}:
        raise HTTPException(status_code=422, detail="Mật khẩu mới không được trùng tên đăng nhập hoặc email.")
    player.password_hash = hash_password(payload.new_password)
    player.updated_at = utc_now_naive()
    db.commit()
    return {"message": "Đổi mật khẩu thành công."}


@router.post("/register", response_model=AuthResponse, status_code=201)
async def register_account(
    payload: AccountBody,
    request: Request,
    response: Response,
    db: Session = Depends(get_db),
) -> AuthResponse:
    limit_auth_attempts(request, "register", 5)
    username = payload.username.strip().lower()
    email = payload.email.strip().lower()
    if "@" not in email:
        raise HTTPException(status_code=422, detail="Email không hợp lệ.")
    if db.query(AnimaPlayer).filter(AnimaPlayer.username == username).first():
        raise HTTPException(status_code=409, detail="Tên đăng nhập đã có trên máy chủ.")
    if db.query(AnimaPlayer).filter(AnimaPlayer.email == email).first():
        raise HTTPException(status_code=409, detail="Email đã có trên máy chủ.")
    player = AnimaPlayer(
        id=str(uuid4()),
        username=username,
        email=email,
        display_name=payload.display_name.strip()[:48],
        password_hash=hash_password(payload.password),
    )
    db.add(player)
    db.commit()
    token, expires_in = await issue_shared_session(player, request, response)
    return AuthResponse(
        token=token,
        access_token=token,
        expires_in=expires_in,
        player=to_player(player, db),
    )


def _add_deprecation_headers(response: Response, sunset: str = "2027-06-01", migration_path: str = "/api/auth/login") -> None:
    """Add Deprecation and Sunset headers to indicate the route is legacy."""
    response.headers["Deprecation"] = "true"
    response.headers["Sunset"] = sunset
    response.headers["Migration-Path"] = migration_path


@router.post("/login", response_model=AuthResponse)
async def login_account(
    payload: LoginBody,
    request: Request,
    response: Response,
    db: Session = Depends(get_db),
) -> AuthResponse:
    limit_auth_attempts(request, "login", 10)
    from app.services.auth_service import login_user
    result = await login_user(
        identifier=payload.identifier,
        password=payload.password,
        request=request,
        response=response,
        db=db,
    )
    auth_response = AuthResponse(
        token=result.token,
        access_token=result.access_token,
        expires_in=result.expires_in,
        player=to_player(result.user, db),
    )
    _add_deprecation_headers(response)
    return auth_response


@router.post("/refresh", response_model=AuthResponse)
@auth_router.post("/refresh", response_model=AuthResponse)
async def refresh_player_session(
    request: Request,
    response: Response,
    player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> AuthResponse:
    old_token = get_session_token(request)
    verifier = get_identity_verifier(request)
    if not isinstance(verifier, AdminSessionVerifier):
        raise HTTPException(status_code=503, detail="Authentication service is unavailable")
    token, expires_in = await verifier.refresh(old_token, request)
    set_session_cookie(response, request, token, expires_in)
    return AuthResponse(
        token=token,
        access_token=token,
        expires_in=expires_in,
        player=to_player(player, db),
    )


@auth_router.post("/logout", status_code=204)
async def logout_session(request: Request, response: Response) -> None:
    try:
        token = get_session_token(request)
    except HTTPException as error:
        if error.status_code != 401:
            raise
        token = None
    verifier = get_identity_verifier(request)
    if token and isinstance(verifier, AdminSessionVerifier):
        await verifier.revoke(token, request)
    delete_session_cookies(response, request)


@router.patch("/profile", response_model=PlayerResponse)
def update_profile(
    payload: ProfileBody,
    player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> PlayerResponse:
    taken = (
        db.query(AnimaPlayer)
        .filter(AnimaPlayer.email == payload.email, AnimaPlayer.id != player.id)
        .first()
    )
    if taken is not None:
        raise HTTPException(status_code=409, detail="Email đã có trên máy chủ.")
    player.email = payload.email
    player.display_name = payload.display_name
    db.commit()
    db.refresh(player)
    return to_player(player, db)


@router.get("/save", response_model=SaveResponse)
def read_save(player: AnimaPlayer = Depends(require_player), db: Session = Depends(get_db)) -> SaveResponse:
    row = db.query(AnimaCloudSave).filter(AnimaCloudSave.player_id == player.id).first()
    if row is None:
        return SaveResponse(revision=0, snapshot=None, updated_at=None)
    return SaveResponse(
        revision=row.revision,
        snapshot=row.snapshot,
        updated_at=row.updated_at.isoformat() if row.updated_at else None,
    )


@router.put("/save", response_model=SaveResponse)
def write_save(
    payload: SaveWriteBody,
    player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> SaveResponse:
    encoded = str(payload.snapshot)
    if len(encoded) > MAX_SNAPSHOT_BYTES:
        raise HTTPException(status_code=413, detail="Bản lưu quá lớn.")

    row = db.query(AnimaCloudSave).filter(AnimaCloudSave.player_id == player.id).first()
    try:
        guard_snapshot(payload.snapshot, row.snapshot if row else None)
    except ValueError as error:
        raise HTTPException(status_code=422, detail=str(error)) from error

    current = row.revision if row else 0
    if payload.base_revision != current:
        raise HTTPException(
            status_code=409,
            detail={"message": "Bản trên máy chủ mới hơn.", "revision": current, "snapshot": row.snapshot if row else None},
        )

    now = utc_now_naive()

    # Atomic conditional write: only update if the revision still matches.
    # This prevents TOCTOU races where two concurrent requests both read
    # the same revision and both attempt to write.
    if row is None:
        # First-time save: use INSERT with a guard against a race where
        # another request inserted between our read and this insert.
        existing = db.query(AnimaCloudSave).filter(
            AnimaCloudSave.player_id == player.id
        ).with_for_update().first()
        if existing is not None:
            # Another request won the race; return their revision.
            raise HTTPException(
                status_code=409,
                detail={"message": "Bản trên máy chủ mới hơn.", "revision": existing.revision, "snapshot": existing.snapshot},
            )
        row = AnimaCloudSave(player_id=player.id, revision=1, snapshot=payload.snapshot, updated_at=now)
        db.add(row)
        db.flush()
    else:
        # Conditional UPDATE: only writes if revision hasn't changed.
        result = db.execute(
            sa.update(AnimaCloudSave)
            .where(
                AnimaCloudSave.player_id == player.id,
                AnimaCloudSave.revision == payload.base_revision,
            )
            .values(revision=payload.base_revision + 1, snapshot=payload.snapshot, updated_at=now)
        )
        if result.rowcount == 0:
            # Another request modified the row between our read and write.
            refreshed = db.query(AnimaCloudSave).filter(
                AnimaCloudSave.player_id == player.id
            ).first()
            raise HTTPException(
                status_code=409,
                detail={
                    "message": "Bản trên máy chủ mới hơn.",
                    "revision": refreshed.revision if refreshed else 0,
                    "snapshot": refreshed.snapshot if refreshed else None,
                },
            )
        row.revision = payload.base_revision + 1
        row.snapshot = payload.snapshot
        row.updated_at = now

    db.commit()
    return SaveResponse(revision=row.revision, snapshot=row.snapshot, updated_at=row.updated_at.isoformat())


@router.post("/forgot-password", response_model=dict[str, str])
def forgot_password(
    payload: ForgotPasswordBody,
    request: Request,
    db: Session = Depends(get_db),
) -> dict[str, str]:
    limit_auth_attempts(request, "forgot-password", 5)
    email = payload.email.strip().lower()
    player = db.query(AnimaPlayer).filter(AnimaPlayer.email == email).first()
    if player is not None:
        otp_service = PasswordResetOtpService(db)
        otp = otp_service.create_otp(email)
        display = player.display_name or player.username
        send_otp_email(to_email=email, display_name=display, otp=otp)
    return {"message": "Nếu email tồn tại trong hệ thống, mã OTP 6 số đã được gửi đến email của bạn."}


@router.post("/reset-password", response_model=dict[str, str])
def reset_password(
    payload: ResetPasswordBody,
    request: Request,
    db: Session = Depends(get_db),
) -> dict[str, str]:
    limit_auth_attempts(request, "reset-password", 10)
    email = payload.email.strip().lower()
    otp = payload.otp.strip()

    otp_service = PasswordResetOtpService(db)
    if not otp_service.verify_and_consume(email, otp):
        raise HTTPException(status_code=400, detail="Mã OTP không chính xác hoặc đã hết hạn (10 phút).")

    player = db.query(AnimaPlayer).filter(AnimaPlayer.email == email).first()
    if player is None:
        raise HTTPException(status_code=404, detail="Tài khoản không tồn tại.")

    if payload.new_password.lower() in {player.username.lower(), player.email.lower()}:
        raise HTTPException(status_code=422, detail="Mật khẩu mới không được trùng tên đăng nhập hoặc email.")

    player.password_hash = hash_password(payload.new_password)
    player.updated_at = utc_now_naive()
    db.commit()
    return {"message": "Đặt lại mật khẩu thành công. Bạn có thể đăng nhập ngay bằng mật khẩu mới."}


# Register core authentication and account routes across /auth and /accounts.
# /auth and /accounts are aliases; both use the same unified login_user service.
for r in (auth_router, accounts_router):
    r.add_api_route("/me", read_current_profile, methods=["GET"], response_model=PlayerResponse)
    r.add_api_route("/profile/change-password", change_password, methods=["POST"], response_model=dict[str, str])
    r.add_api_route("/register", register_account, methods=["POST"], response_model=AuthResponse, status_code=201)
    r.add_api_route("/login", login_account, methods=["POST"], response_model=AuthResponse)
    r.add_api_route("/profile", update_profile, methods=["PATCH"], response_model=PlayerResponse)
    r.add_api_route("/forgot-password", forgot_password, methods=["POST"], response_model=dict[str, str])
    r.add_api_route("/reset-password", reset_password, methods=["POST"], response_model=dict[str, str])

accounts_router.add_api_route("/claim-starter", claim_starter_pack, methods=["POST"], response_model=dict[str, Any])
accounts_router.add_api_route("/save", read_save, methods=["GET"], response_model=SaveResponse)
accounts_router.add_api_route("/save", write_save, methods=["PUT"], response_model=SaveResponse)
