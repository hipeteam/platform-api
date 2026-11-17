from datetime import datetime, timedelta, timezone
import hashlib
import secrets
from uuid import uuid4
from fastapi import APIRouter, Depends, Header, HTTPException, Query, Request, Response, status
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.ai_hub import (
    ActivityEvent,
    CredentialReference,
    GatewayApiKey,
    PlatformQuotaReset,
    Provider,
    ProviderAccount,
    ProviderModel,
    RoutingPolicy,
    UsageEvent,
    UserQuotaRecord,
    UserQuotaAgent,
)
from app.models.user import Role, RoleCode, User, UserCloudSave
from app.schemas.ai_hub import (
    AccountCreateRequest,
    AccountResponse,
    ActivityEventResponse,
    AdminRefreshResponse,
    AdminUserCreateRequest,
    AdminUserItemResponse,
    AdminUserUpdateRequest,
    CurrentIdentityResponse,
    DashboardSummaryResponse,
    GatewayKeyCreateRequest,
    GatewayKeyCreateResponse,
    PlatformQuotaResetRequest,
    PlatformQuotaResetResponse,
    ProviderResponse,
    ProviderModelResponse,
    ProviderModelUpsertRequest,
    QuotaResponse,
    RoleResponse,
    RoutingPolicyRequest,
    RoutingPolicyResponse,
    UsageEventResponse,
    UserQuotaPassiveSyncRequest,
    UserQuotaRequest,
    UserQuotaResponse,
    UserQuotaAgentSyncRequest,
    UserQuotaAgentTokenResponse,
)
from app.services.ai_hub.gateway_keys import create_gateway_key
from app.services.ai_hub.platform_quota_resets import list_platform_quota_resets, save_platform_quota_reset
from app.services.ai_hub.security import (
    AdminSessionVerifier,
    AuthenticatedIdentity,
    delete_session_cookies,
    get_identity_verifier,
    get_session_token,
    require_ai_hub_admin,
    require_identity,
    set_session_cookie,
)
from app.services.ai_hub.usage import list_usage
from app.services.ai_hub.workspaces import require_workspace_membership, require_workspace_role
from app.services.system_user_passwords import hash_password as hash_sys_password

router = APIRouter(prefix="/ai-hub", tags=["ai-hub"])


@router.post("/auth/logout", status_code=204)
async def logout(response: Response, request: Request) -> None:
    try:
        token = get_session_token(request)
    except HTTPException as error:
        if error.status_code != status.HTTP_401_UNAUTHORIZED:
            raise
        token = None
    verifier = get_identity_verifier(request)
    if token and isinstance(verifier, AdminSessionVerifier):
        await verifier.revoke(token, request)
    delete_session_cookies(response, request)


@router.post("/auth/refresh", response_model=AdminRefreshResponse)
async def refresh_session(response: Response, request: Request) -> AdminRefreshResponse:
    """Issue a new session token for the currently authenticated admin, revoking the old one.

    Accepts the token from the session cookie or Authorization header (same as /auth/me).
    Sets a fresh session cookie on the response.
    """
    verifier = get_identity_verifier(request)
    if not isinstance(verifier, AdminSessionVerifier):
        raise HTTPException(status_code=404, detail="Admin session management is not configured")

    old_token = get_session_token(request)

    new_token, expires_in = await verifier.refresh(old_token, request)
    set_session_cookie(response, request, new_token, expires_in)
    return AdminRefreshResponse(access_token=new_token, expires_in=expires_in)


@router.get("/auth/me", response_model=CurrentIdentityResponse)
def current_identity(identity: AuthenticatedIdentity = Depends(require_identity)) -> CurrentIdentityResponse:
    return CurrentIdentityResponse(
        issuer=identity.issuer,
        subject=identity.subject,
        email=identity.email,
        display_name=identity.display_name,
        roles=list(identity.roles),
        scopes=list(identity.scopes),
    )


@router.get("/usage", response_model=list[UsageEventResponse])
def usage_history(
    request: Request,
    workspace_id: int = Query(..., ge=1),
    limit: int = Query(50, ge=1, le=100),
    offset: int = Query(0, ge=0),
    identity: AuthenticatedIdentity = Depends(require_identity),
    db: Session = Depends(get_db),
) -> list[UsageEventResponse]:
    try:
        require_workspace_membership(db, identity, workspace_id)
    except PermissionError as exc:
        raise HTTPException(status_code=403, detail="Workspace access denied") from exc
    return list_usage(db, workspace_id=workspace_id, limit=limit, offset=offset)


@router.get("/providers", response_model=list[ProviderResponse])
def providers(identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> list[Provider]:
    return db.query(Provider).filter(Provider.enabled.is_(True)).order_by(Provider.id.asc()).all()


@router.get("/providers/{provider_id}/models", response_model=list[ProviderModelResponse])
def list_provider_models(
    provider_id: int,
    identity: AuthenticatedIdentity = Depends(require_identity),
    db: Session = Depends(get_db),
) -> list[ProviderModel]:
    if db.query(Provider).filter(Provider.id == provider_id).one_or_none() is None:
        raise HTTPException(status_code=404, detail="Provider not found")
    return (
        db.query(ProviderModel)
        .filter(ProviderModel.provider_id == provider_id)
        .order_by(ProviderModel.model_key.asc())
        .all()
    )


@router.put("/providers/{provider_id}/models/{model_key}", response_model=ProviderModelResponse)
def upsert_provider_model(
    provider_id: int,
    model_key: str,
    payload: ProviderModelUpsertRequest,
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
) -> ProviderModel:
    if db.query(Provider).filter(Provider.id == provider_id).one_or_none() is None:
        raise HTTPException(status_code=404, detail="Provider not found")
    row = (
        db.query(ProviderModel)
        .filter(ProviderModel.provider_id == provider_id, ProviderModel.model_key == model_key)
        .one_or_none()
    )
    if row is None:
        row = ProviderModel(provider_id=provider_id, model_key=model_key)
        db.add(row)
    row.display_name = payload.display_name
    row.alias = payload.alias
    row.enabled = payload.enabled
    row.input_price_per_1m = payload.input_price_per_1m
    row.output_price_per_1m = payload.output_price_per_1m
    row.context_window = payload.context_window
    db.commit()
    db.refresh(row)
    return row


@router.delete("/providers/{provider_id}/models/{model_key}", status_code=204)
def delete_provider_model(
    provider_id: int,
    model_key: str,
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
) -> None:
    row = (
        db.query(ProviderModel)
        .filter(ProviderModel.provider_id == provider_id, ProviderModel.model_key == model_key)
        .one_or_none()
    )
    if row is None:
        raise HTTPException(status_code=404, detail="Provider model not found")
    db.delete(row)
    db.commit()


@router.get("/accounts", response_model=list[AccountResponse])
def accounts(workspace_id: int = Query(..., ge=1), identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> list[AccountResponse]:
    try:
        require_workspace_membership(db, identity, workspace_id)
    except PermissionError as exc:
        raise HTTPException(status_code=403, detail="Workspace access denied") from exc
    rows = db.query(ProviderAccount).filter(ProviderAccount.workspace_id == workspace_id).order_by(ProviderAccount.id.asc()).all()
    credential_account_ids = {
        row[0] for row in db.query(CredentialReference.account_id).filter(CredentialReference.account_id.in_([r.id for r in rows])).all()
    } if rows else set()
    return [AccountResponse(id=row.id, workspace_id=row.workspace_id, provider_id=row.provider_id, name=row.name, state=row.state, enabled=row.enabled, credential_status="CONFIGURED" if row.id in credential_account_ids else "MISSING") for row in rows]


@router.post("/accounts", response_model=AccountResponse, status_code=201)
def create_account(payload: AccountCreateRequest, identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> AccountResponse:
    require_workspace_role(db, identity, payload.workspace_id, {"owner", "admin"})
    if not payload.secret_ref.startswith(("secret://", "env://")):
        raise HTTPException(status_code=422, detail="secret_ref must be a reference")
    if db.query(Provider).filter(Provider.id == payload.provider_id, Provider.enabled.is_(True)).one_or_none() is None:
        raise HTTPException(status_code=404, detail="Provider not found")
    row = ProviderAccount(workspace_id=payload.workspace_id, provider_id=payload.provider_id, name=row.name if False else payload.name, state="UNKNOWN")
    db.add(row)
    db.flush()
    db.add(CredentialReference(account_id=row.id, secret_ref=payload.secret_ref))
    db.commit()
    return AccountResponse(id=row.id, workspace_id=row.workspace_id, provider_id=row.provider_id, name=row.name, state=row.state, enabled=row.enabled, credential_status="CONFIGURED")


@router.get("/activity", response_model=list[ActivityEventResponse])
def activity(workspace_id: int = Query(..., ge=1), limit: int = Query(50, ge=1, le=100), offset: int = Query(0, ge=0), identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> list[ActivityEvent]:
    require_workspace_role(db, identity, workspace_id, {"owner", "admin", "auditor"})
    return db.query(ActivityEvent).filter(ActivityEvent.workspace_id == workspace_id).order_by(ActivityEvent.created_at.desc(), ActivityEvent.id.desc()).offset(offset).limit(limit).all()


def _require_workspace(db: Session, identity: AuthenticatedIdentity, workspace_id: int) -> None:
    try:
        require_workspace_membership(db, identity, workspace_id)
    except PermissionError as exc:
        raise HTTPException(status_code=403, detail="Workspace access denied") from exc


@router.get("/quota", response_model=QuotaResponse)
def quota(workspace_id: int = Query(..., ge=1), identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> QuotaResponse:
    _require_workspace(db, identity, workspace_id)
    return QuotaResponse()


@router.get("/routing", response_model=list[RoutingPolicyResponse])
def routing_policies(workspace_id: int = Query(..., ge=1), identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> list[RoutingPolicy]:
    _require_workspace(db, identity, workspace_id)
    return db.query(RoutingPolicy).filter(RoutingPolicy.workspace_id == workspace_id).order_by(RoutingPolicy.id.asc()).all()


@router.put("/routing", response_model=RoutingPolicyResponse)
def set_routing_policy(payload: RoutingPolicyRequest, identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> RoutingPolicy:
    require_workspace_role(db, identity, payload.workspace_id, {"owner", "admin"})
    row = db.query(RoutingPolicy).filter(RoutingPolicy.workspace_id == payload.workspace_id, RoutingPolicy.provider_id == payload.provider_id).one_or_none()
    if row is None:
        row = RoutingPolicy(workspace_id=payload.workspace_id, provider_id=payload.provider_id)
        db.add(row)
    row.mode = payload.mode
    row.allow_fallback = payload.allow_fallback
    db.commit()
    db.refresh(row)
    return row


@router.post("/gateway-keys", response_model=GatewayKeyCreateResponse, status_code=201)
def create_gateway_key_api(payload: GatewayKeyCreateRequest, identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> GatewayKeyCreateResponse:
    require_workspace_role(db, identity, payload.workspace_id, {"owner", "admin"})
    record, raw_key = create_gateway_key(name=payload.name, workspace_id=payload.workspace_id, scopes=payload.scopes, expires_at=payload.expires_at)
    db.add(record)
    db.commit()
    db.refresh(record)
    return GatewayKeyCreateResponse(id=record.id, name=record.name, key=raw_key, scopes=payload.scopes)


@router.get("/summary", response_model=DashboardSummaryResponse)
def summary(workspace_id: int = Query(..., ge=1), identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> DashboardSummaryResponse:
    _require_workspace(db, identity, workspace_id)
    return DashboardSummaryResponse(
        provider_count=db.query(Provider).filter(Provider.enabled.is_(True)).count(),
        account_count=db.query(ProviderAccount).filter(ProviderAccount.workspace_id == workspace_id).count(),
        usage_event_count=db.query(UsageEvent).filter(UsageEvent.workspace_id == workspace_id).count(),
        active_gateway_key_count=db.query(GatewayApiKey).filter(GatewayApiKey.workspace_id == workspace_id, GatewayApiKey.revoked_at.is_(None)).count(),
    )


@router.get("/platform-quota-resets", response_model=list[PlatformQuotaResetResponse])
def platform_quota_resets(identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> list[PlatformQuotaReset]:
    return list_platform_quota_resets(db)


@router.put("/platform-quota-resets/{platform_key}", response_model=PlatformQuotaResetResponse)
def set_platform_quota_reset(platform_key: str, payload: PlatformQuotaResetRequest, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> PlatformQuotaReset:
    if platform_key != payload.platform_key:
        raise HTTPException(status_code=422, detail="Platform key mismatch")
    return save_platform_quota_reset(db, platform_key, payload)


# --- Roles & User Management (Unified users table) ---

@router.get("/roles", response_model=list[RoleResponse])
def list_roles(identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> list[Role]:
    return db.query(Role).order_by(Role.id.asc()).all()


@router.get("/users", response_model=list[AdminUserItemResponse])
def list_users(
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
    limit: int = Query(default=50, ge=1, le=200),
    offset: int = Query(default=0, ge=0),
) -> list[AdminUserItemResponse]:
    users = db.query(User).order_by(User.created_at.desc()).limit(limit).offset(offset).all()
    # Batch-load cloud saves only for the users being returned (avoids loading
    # all saves into memory when only a page is requested).
    user_ids = [u.id for u in users]
    saves = {
        s.user_id: s
        for s in db.query(UserCloudSave).filter(UserCloudSave.user_id.in_(user_ids)).all()
    } if user_ids else {}
    items: list[AdminUserItemResponse] = []

    for u in users:
        save = saves.get(u.id)
        pet_count = 0
        if save and isinstance(save.snapshot, dict):
            beasts = save.snapshot.get("beasts")
            if isinstance(beasts, list):
                pet_count = len(beasts)
        perms = u.permissions_json if isinstance(u.permissions_json, list) else []
        items.append(
            AdminUserItemResponse(
                id=u.id,
                username=u.username,
                email=u.email,
                display_name=u.display_name,
                role=u.role or "member",
                permissions_json=perms,
                is_active=bool(u.is_active),
                starter_claimed=bool(u.starter_claimed),
                pet_count=pet_count,
                source="player" if u.role == RoleCode.MEMBER.value else "system",
                created_at=u.created_at.isoformat() if u.created_at else None,
                last_login_at=u.last_login_at.isoformat() if u.last_login_at else None,
            )
        )
    return items


@router.post("/users", response_model=AdminUserItemResponse, status_code=201)
def create_user(payload: AdminUserCreateRequest, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> AdminUserItemResponse:
    username = payload.username.strip().lower()
    email = payload.email.strip().lower()
    if db.query(User).filter(User.username == username).first():
        raise HTTPException(status_code=409, detail="Tên đăng nhập đã tồn tại.")
    if db.query(User).filter(User.email == email).first():
        raise HTTPException(status_code=409, detail="Email đã tồn tại.")

    user = User(
        id=str(uuid4()),
        username=username,
        email=email,
        display_name=payload.display_name.strip()[:100],
        password_hash=hash_sys_password(payload.password),
        role=payload.role,
        permissions_json=payload.permissions_json,
        is_active=True,
        starter_claimed=False,
    )
    db.add(user)
    db.commit()
    db.refresh(user)
    return AdminUserItemResponse(
        id=user.id,
        username=user.username,
        email=user.email,
        display_name=user.display_name,
        role=user.role,
        permissions_json=user.permissions_json if isinstance(user.permissions_json, list) else [],
        is_active=user.is_active,
        starter_claimed=user.starter_claimed,
        pet_count=0,
        source="player" if user.role == RoleCode.MEMBER.value else "system",
        created_at=user.created_at.isoformat() if user.created_at else None,
        last_login_at=None,
    )


@router.patch("/users/{user_id}", response_model=AdminUserItemResponse)
async def update_user(user_id: str, payload: AdminUserUpdateRequest, request: Request, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> AdminUserItemResponse:
    user = db.query(User).filter(User.id == user_id).first()
    if not user:
        raise HTTPException(status_code=404, detail="Không tìm thấy người dùng.")

    # --- Self-demotion protection ---
    # An admin cannot demote themselves from admin/owner to a non-admin role.
    if payload.role is not None and user.id == identity.subject:
        current_is_admin = user.role in RoleCode.admin_roles()
        new_is_admin = payload.role in RoleCode.admin_roles()
        if current_is_admin and not new_is_admin:
            raise HTTPException(
                status_code=400,
                detail="Không thể hạ quyền admin của chính mình. Hãy yêu cầu admin khác thực hiện.",
            )

    # --- Last-admin protection: prevent demotion that would leave zero admins ---
    if payload.role is not None and payload.role not in RoleCode.admin_roles() and user.role in RoleCode.admin_roles():
        admin_count = db.query(User).filter(
            User.role.in_([r.value for r in RoleCode.admin_roles()]),
            User.is_active.is_(True),
            User.id != user.id,
        ).count()
        if admin_count == 0:
            raise HTTPException(
                status_code=400,
                detail="Không thể hạ quyền admin cuối cùng. Hãy tạo admin khác trước.",
            )

    # --- Last-admin protection: prevent deactivation of the last active admin ---
    if payload.is_active is False and user.role in RoleCode.admin_roles():
        other_admin_count = db.query(User).filter(
            User.role.in_([r.value for r in RoleCode.admin_roles()]),
            User.is_active.is_(True),
            User.id != user.id,
        ).count()
        if other_admin_count == 0:
            raise HTTPException(
                status_code=400,
                detail="Không thể vô hiệu hóa admin cuối cùng. Hãy tạo admin khác trước.",
            )

    if payload.email is not None:
        taken = db.query(User).filter(User.email == payload.email, User.id != user.id).first()
        if taken:
            raise HTTPException(status_code=409, detail="Email đã được sử dụng.")
        user.email = payload.email
    if payload.display_name is not None:
        user.display_name = payload.display_name
    if payload.role is not None:
        user.role = payload.role
    if payload.permissions_json is not None:
        user.permissions_json = payload.permissions_json
    if payload.is_active is not None:
        user.is_active = payload.is_active
    if payload.password:
        user.password_hash = hash_sys_password(payload.password)

    role_changed = payload.role is not None and payload.role != user.role
    db.commit()
    db.refresh(user)

    # --- Revoke sessions if role changed ---
    if role_changed:
        verifier = getattr(request.app.state, "auth_session_verifier", None)
        if isinstance(verifier, AdminSessionVerifier):
            try:
                await verifier.revoke_all_sessions_for_subject(
                    user.id,
                    getattr(request.app.state, "auth_session_factory", None),
                )
            except Exception:
                pass  # Don't fail the update if session revocation fails

    save = db.query(UserCloudSave).filter(UserCloudSave.user_id == user.id).first()
    pet_count = 0
    if save and isinstance(save.snapshot, dict) and isinstance(save.snapshot.get("beasts"), list):
        pet_count = len(save.snapshot["beasts"])

    return AdminUserItemResponse(
        id=user.id,
        username=user.username,
        email=user.email,
        display_name=user.display_name,
        role=user.role,
        permissions_json=user.permissions_json if isinstance(user.permissions_json, list) else [],
        is_active=user.is_active,
        starter_claimed=user.starter_claimed,
        pet_count=pet_count,
        source="player" if user.role == RoleCode.MEMBER.value else "system",
        created_at=user.created_at.isoformat() if user.created_at else None,
        last_login_at=user.last_login_at.isoformat() if user.last_login_at else None,
    )


@router.delete("/users/{user_id}", status_code=204)
def delete_user(user_id: str, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> None:
    user = db.query(User).filter(User.id == user_id).first()
    if not user:
        raise HTTPException(status_code=404, detail="Không tìm thấy người dùng.")
    if user.username.lower() == "admin":
        raise HTTPException(status_code=400, detail="Không thể xóa tài khoản admin gốc.")

    # --- Last-admin protection ---
    if user.role in RoleCode.admin_roles() and user.is_active:
        other_admin_count = db.query(User).filter(
            User.role.in_([r.value for r in RoleCode.admin_roles()]),
            User.is_active.is_(True),
            User.id != user.id,
        ).count()
        if other_admin_count == 0:
            raise HTTPException(
                status_code=400,
                detail="Không thể xóa admin cuối cùng. Hãy tạo admin khác trước.",
            )

    db.query(UserCloudSave).filter(UserCloudSave.user_id == user.id).delete()
    db.delete(user)
    db.commit()


@router.post("/users/{user_id}/reset-game")
def reset_user_game(user_id: str, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> dict[str, str]:
    user = db.query(User).filter(User.id == user_id).first()
    if not user:
        raise HTTPException(status_code=404, detail="Không tìm thấy người chơi.")

    db.query(UserCloudSave).filter(UserCloudSave.user_id == user.id).delete()
    user.starter_claimed = False
    db.commit()
    return {"message": f"Đã reset tiến trình game của {user.username} về trạng thái tân thủ."}


# --- User Quotas (Codex, Antigravity, Cursor) ---

@router.get("/user-quotas", response_model=list[UserQuotaResponse])
def list_user_quotas(platform_key: str | None = None, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> list[UserQuotaRecord]:
    q = db.query(UserQuotaRecord)
    if platform_key:
        q = q.filter(UserQuotaRecord.platform_key == platform_key)
    return q.order_by(UserQuotaRecord.platform_key.asc(), UserQuotaRecord.account_name.asc()).all()


def _normalize_quota_windows(windows) -> tuple[list[dict[str, object]], list[float], list[datetime]]:
    normalized: list[dict[str, object]] = []
    remaining_values: list[float] = []
    reset_times: list[datetime] = []
    for window in windows:
        resets_at = window.resets_at
        if resets_at and (resets_at.tzinfo is None or resets_at.utcoffset() is None):
            resets_at = resets_at.replace(tzinfo=timezone.utc)

        remaining_percent = None
        if window.usage_known:
            if window.remaining_percent is not None:
                remaining_percent = window.remaining_percent
            elif window.remaining_fraction is not None:
                remaining_percent = window.remaining_fraction * 100
            elif window.used_percent is not None:
                remaining_percent = 100 - window.used_percent
            remaining_percent = round(remaining_percent, 3) if remaining_percent is not None else None
            if remaining_percent is not None:
                remaining_values.append(remaining_percent)

        normalized.append({
            "limit_id": window.limit_id,
            "label": window.label,
            "scope": window.scope,
            "used_percent": round(100 - remaining_percent, 3) if remaining_percent is not None else None,
            "remaining_percent": remaining_percent,
            "usage_known": window.usage_known,
            "window_duration_minutes": window.window_duration_minutes,
            "resets_at": resets_at.isoformat() if resets_at else None,
        })
        if resets_at:
            reset_times.append(resets_at)
    return normalized, remaining_values, reset_times


def _apply_quota_values(record: UserQuotaRecord, windows, *, derive_status: bool = False) -> None:
    normalized, remaining_values, reset_times = _normalize_quota_windows(windows)
    record.quota_windows_json = normalized
    record.quota_limit = 100
    record.quota_unit = "%"
    record.quota_remaining = round(min(remaining_values)) if remaining_values else None
    record.reset_at = min(reset_times) if reset_times else None
    if derive_status and remaining_values:
        record.status = "EXHAUSTED" if min(remaining_values) == 0 else "ACTIVE"


def calculate_default_reset_at(platform_key: str, plan_tier: str | None = None) -> datetime:
    """Calculate default reset timestamp based on platform & plan tier policy:
    - codex, cursor, copilot: Free = 1 month (30 days), Pro = 1 week (7 days)
    - antigravity: 1 week (7 days)
    """
    now = datetime.now(timezone.utc)
    key = (platform_key or "").strip().lower()
    tier = (plan_tier or "").strip().lower()
    is_pro = any(tag in tier for tag in ("pro", "ultra", "plus", "paid", "team"))

    if key == "antigravity":
        return now + timedelta(days=7)
    if key in {"codex", "cursor", "copilot"}:
        return now + timedelta(days=7 if is_pro else 30)
    return now + timedelta(days=7)


@router.post("/user-quotas", response_model=UserQuotaResponse, status_code=201)
def create_user_quota(payload: UserQuotaRequest, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> UserQuotaRecord:
    existing = db.query(UserQuotaRecord).filter(
        UserQuotaRecord.platform_key == payload.platform_key,
        UserQuotaRecord.account_name == payload.account_name,
    ).first()
    if existing:
        raise HTTPException(status_code=409, detail=f"Quota record for {payload.platform_key}/{payload.account_name} already exists.")
    target_reset_at = payload.reset_at
    if target_reset_at is None and not payload.quota_windows:
        target_reset_at = calculate_default_reset_at(payload.platform_key, payload.plan_tier)

    record = UserQuotaRecord(
        platform_key=payload.platform_key,
        account_name=payload.account_name,
        user_email=payload.user_email,
        plan_tier=payload.plan_tier,
        quota_remaining=payload.quota_remaining,
        quota_limit=payload.quota_limit,
        quota_unit=payload.quota_unit,
        reset_at=target_reset_at,
        timezone=payload.timezone,
        status=payload.status,
        note=payload.note,
        source="MANUAL",
    )
    if payload.quota_windows:
        _apply_quota_values(record, payload.quota_windows)
    db.add(record)
    db.commit()
    db.refresh(record)
    return record


@router.put("/user-quotas/{quota_id}", response_model=UserQuotaResponse)
def update_user_quota(quota_id: int, payload: UserQuotaRequest, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> UserQuotaRecord:
    record = db.query(UserQuotaRecord).filter(UserQuotaRecord.id == quota_id).first()
    if not record:
        raise HTTPException(status_code=404, detail="User quota record not found.")
    record.platform_key = payload.platform_key
    record.account_name = payload.account_name
    record.user_email = payload.user_email
    record.plan_tier = payload.plan_tier
    record.quota_remaining = payload.quota_remaining
    record.quota_limit = payload.quota_limit
    record.quota_unit = payload.quota_unit
    record.reset_at = payload.reset_at
    record.timezone = payload.timezone
    record.status = payload.status
    record.note = payload.note
    record.source = "MANUAL"
    record.telemetry_json = None
    record.quota_windows_json = None
    if payload.quota_windows:
        _apply_quota_values(record, payload.quota_windows)
    db.commit()
    db.refresh(record)
    return record


@router.delete("/user-quotas/{quota_id}", status_code=204)
def delete_user_quota(quota_id: int, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> None:
    record = db.query(UserQuotaRecord).filter(UserQuotaRecord.id == quota_id).first()
    if not record:
        raise HTTPException(status_code=404, detail="User quota record not found.")
    db.delete(record)
    db.commit()


@router.post("/user-quotas/{quota_id}/agent-token", response_model=UserQuotaAgentTokenResponse)
def create_user_quota_agent_token(
    quota_id: int,
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
) -> UserQuotaAgentTokenResponse:
    record = db.query(UserQuotaRecord).filter(UserQuotaRecord.id == quota_id).first()
    if not record:
        raise HTTPException(status_code=404, detail="User quota record not found.")
    if record.platform_key != "codex":
        raise HTTPException(status_code=409, detail="Automatic collection is currently available for Codex only.")
    raw_token = f"qsync_{secrets.token_urlsafe(32)}"
    token_hash = hashlib.sha256(raw_token.encode("utf-8")).hexdigest()
    agent = db.query(UserQuotaAgent).filter(UserQuotaAgent.quota_id == quota_id).first()
    if agent:
        agent.token_hash = token_hash
        agent.created_at = datetime.now(timezone.utc)
        agent.last_seen_at = None
    else:
        db.add(UserQuotaAgent(quota_id=quota_id, token_hash=token_hash))
    db.commit()
    return UserQuotaAgentTokenResponse(pairing_token=raw_token, quota_id=quota_id)


@router.delete("/user-quotas/{quota_id}/agent-token", status_code=204)
def revoke_user_quota_agent_token(
    quota_id: int,
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
) -> None:
    agent = db.query(UserQuotaAgent).filter(UserQuotaAgent.quota_id == quota_id).first()
    if agent:
        db.delete(agent)
        db.commit()


@router.post("/quota-agent/sync")
def sync_quota_agent(
    payload: UserQuotaAgentSyncRequest,
    authorization: str | None = Header(default=None),
    db: Session = Depends(get_db),
) -> dict[str, object]:
    if not authorization or not authorization.lower().startswith("bearer "):
        raise HTTPException(status_code=401, detail="Quota agent pairing token required.")
    raw_token = authorization.split(" ", 1)[1].strip()
    if not raw_token.startswith("qsync_"):
        raise HTTPException(status_code=401, detail="Quota agent pairing token is invalid.")
    token_hash = hashlib.sha256(raw_token.encode("utf-8")).hexdigest()
    agent = db.query(UserQuotaAgent).filter(UserQuotaAgent.token_hash == token_hash).first()
    if not agent:
        raise HTTPException(status_code=401, detail="Quota agent pairing token is invalid or revoked.")
    record = db.query(UserQuotaRecord).filter(UserQuotaRecord.id == agent.quota_id).first()
    if not record or record.platform_key != payload.provider:
        raise HTTPException(status_code=409, detail="Quota agent does not match the linked platform.")

    normalized_windows, remaining_values, reset_times = _normalize_quota_windows(payload.windows)
    now = datetime.now(timezone.utc)
    record.quota_remaining = round(min(remaining_values)) if remaining_values else None
    record.quota_limit = 100
    record.quota_unit = "%"
    record.reset_at = min(reset_times) if reset_times else None
    if remaining_values:
        record.status = "EXHAUSTED" if min(remaining_values) == 0 else "ACTIVE"
    record.source = "PASSIVE_SYNC"
    record.quota_windows_json = normalized_windows
    record.telemetry_json = {
        "provider": payload.provider,
        "account_email": payload.account_email,
        "collector_version": payload.collector_version,
        "observed_at": now.isoformat(),
        "windows": normalized_windows,
    }
    if payload.account_email:
        record.user_email = payload.account_email
    if payload.plan_tier:
        record.plan_tier = payload.plan_tier.strip().title()
    agent.last_seen_at = now
    db.commit()
    return {"ok": True, "quota_id": record.id, "observed_at": now.isoformat()}


@router.post("/user-quotas/passive-sync", response_model=UserQuotaResponse)
def passive_sync_user_quota(payload: UserQuotaPassiveSyncRequest, identity: AuthenticatedIdentity = Depends(require_ai_hub_admin), db: Session = Depends(get_db)) -> UserQuotaRecord:
    record = db.query(UserQuotaRecord).filter(
        UserQuotaRecord.platform_key == payload.platform_key,
        UserQuotaRecord.account_name == payload.account_name,
    ).first()
    now_utc = datetime.now(timezone.utc)
    reset_time = None
    if payload.reset_seconds is not None:
        reset_time = now_utc + timedelta(seconds=payload.reset_seconds)

    if not record:
        record = UserQuotaRecord(
            platform_key=payload.platform_key,
            account_name=payload.account_name,
            quota_remaining=payload.remaining_requests if payload.remaining_requests is not None else payload.remaining_tokens,
            quota_unit="requests" if payload.remaining_requests is not None else "tokens",
            reset_at=reset_time,
            status=payload.status,
            source="PASSIVE_SYNC",
            note="Auto-synced from passive rate-limit headers (policy-compliant).",
        )
        db.add(record)
    else:
        if payload.remaining_requests is not None:
            record.quota_remaining = payload.remaining_requests
            record.quota_unit = "requests"
        elif payload.remaining_tokens is not None:
            record.quota_remaining = payload.remaining_tokens
            record.quota_unit = "tokens"
        if reset_time is not None:
            record.reset_at = reset_time
        record.status = payload.status
        record.source = "PASSIVE_SYNC"
        record.telemetry_json = None
        record.quota_windows_json = None

    db.commit()
    db.refresh(record)
    return record


@router.post("/user-quotas/rollover-resets")
def rollover_user_quota_resets(
    identity: AuthenticatedIdentity = Depends(require_ai_hub_admin),
    db: Session = Depends(get_db),
) -> dict[str, object]:
    """Auto-advance expired reset dates according to platform policy:
    - Codex, Cursor, Copilot: Pro = +7 days, Free = +30 days
    - Antigravity: +7 days
    """
    now = datetime.now(timezone.utc)
    records = db.query(UserQuotaRecord).all()
    updated_count = 0

    for record in records:
        if not record.reset_at:
            record.reset_at = calculate_default_reset_at(record.platform_key, record.plan_tier)
            updated_count += 1
            continue

        reset_at = record.reset_at
        if reset_at.tzinfo is None:
            reset_at = reset_at.replace(tzinfo=timezone.utc)

        if reset_at < now:
            key = (record.platform_key or "").strip().lower()
            tier = (record.plan_tier or "").strip().lower()
            is_pro = any(tag in tier for tag in ("pro", "ultra", "plus", "paid", "team"))
            step_days = 7 if (key == "antigravity" or is_pro) else 30

            next_reset = reset_at
            while next_reset < now:
                next_reset += timedelta(days=step_days)

            record.reset_at = next_reset
            if record.quota_windows_json and isinstance(record.quota_windows_json, list):
                windows = [dict(w) for w in record.quota_windows_json if isinstance(w, dict)]
                for w in windows:
                    w["resets_at"] = next_reset.isoformat()
                record.quota_windows_json = windows
            updated_count += 1

    if updated_count > 0:
        db.commit()

    return {"ok": True, "updated_count": updated_count, "evaluated_at": now.isoformat()}
