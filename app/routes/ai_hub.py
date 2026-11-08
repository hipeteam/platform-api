from fastapi import APIRouter, Depends, HTTPException, Query, Request, Response
from sqlalchemy.orm import Session
from datetime import datetime, timezone

from app.database.session import get_db
from app.models.ai_hub import ActivityEvent, CredentialReference, GatewayApiKey, PlatformQuotaReset, Provider, ProviderAccount, RoutingPolicy, UsageEvent
from app.schemas.ai_hub import AccountCreateRequest, AccountResponse, ActivityEventResponse, CurrentIdentityResponse, DashboardSummaryResponse, DevAdminLoginRequest, DevAdminLoginResponse, GatewayKeyCreateRequest, GatewayKeyCreateResponse, PlatformQuotaResetRequest, PlatformQuotaResetResponse, ProviderResponse, QuotaResponse, RoutingPolicyRequest, RoutingPolicyResponse, UsageEventResponse
from app.services.ai_hub.security import AdminPasswordTokenVerifier, AdminSessionVerifier, AuthenticatedIdentity, require_ai_hub_admin, require_identity
from app.services.ai_hub.gateway_keys import create_gateway_key
from app.services.ai_hub.usage import list_usage
from app.services.ai_hub.workspaces import ensure_dev_admin_workspace, require_workspace_membership, require_workspace_role
from app.services.ai_hub.platform_quota_resets import list_platform_quota_resets, save_platform_quota_reset
from app.services.system_users import authenticate_admin_user

router = APIRouter(prefix="/ai-hub", tags=["ai-hub"])


@router.post("/auth/dev-login", response_model=DevAdminLoginResponse)
@router.post("/auth/login", response_model=DevAdminLoginResponse)
def dev_login(payload: DevAdminLoginRequest, response: Response, request: Request, db: Session = Depends(get_db)) -> DevAdminLoginResponse:
    verifier = getattr(request.app.state, "ai_hub_identity_verifier", None)
    client_key = request.client.host if request.client else "unknown"
    if isinstance(verifier, AdminPasswordTokenVerifier):
        token, expires_in = verifier.issue(payload.username, payload.password, client_key)
        identity = verifier.identity()
    elif isinstance(verifier, AdminSessionVerifier):
        verifier.check_login_allowed(client_key)
        user = authenticate_admin_user(db, payload.username, payload.password)
        if user is None:
            verifier.record_failed_login(client_key)
            raise HTTPException(status_code=401, detail="Invalid admin credentials")
        user.last_login_at = datetime.now(timezone.utc)
        identity = AuthenticatedIdentity(
            issuer="db://system-users",
            subject=str(user.id),
            display_name=user.username,
            roles=(user.role,),
            scopes=("ai_hub:admin",) if user.role == "admin" else (),
        )
        token, expires_in = verifier.issue(identity, client_key)
    else:
        raise HTTPException(status_code=404, detail="Admin login is not configured")
    app_settings = request.app.state.settings
    try:
        membership = ensure_dev_admin_workspace(
            db,
            identity,
            name=app_settings.ai_hub_dev_admin_workspace_name,
            slug=app_settings.ai_hub_dev_admin_workspace_slug,
        )
    except Exception:
        verifier.revoke(token)
        raise
    _set_session_cookie(response, request, token, expires_in)
    return DevAdminLoginResponse(access_token=token, expires_in=expires_in, workspace_id=membership.workspace_id)


def _set_session_cookie(response: Response, request: Request, token: str, expires_in: int) -> None:
    app_settings = request.app.state.settings
    response.set_cookie(
        key=app_settings.ai_hub_session_cookie_name,
        value=token,
        max_age=expires_in,
        httponly=True,
        secure=app_settings.ai_hub_session_cookie_secure or app_settings.app_env.lower() == "production",
        samesite="none" if app_settings.app_env.lower() == "production" else app_settings.ai_hub_session_cookie_samesite,
        path="/",
    )


@router.post("/auth/logout", status_code=204)
def logout(response: Response, request: Request) -> None:
    cookie_name = request.app.state.settings.ai_hub_session_cookie_name
    token = request.cookies.get(cookie_name)
    if not token:
        scheme, _, bearer = request.headers.get("Authorization", "").partition(" ")
        if scheme.lower() == "bearer":
            token = bearer.strip()
    verifier = getattr(request.app.state, "ai_hub_identity_verifier", None)
    if token and isinstance(verifier, (AdminPasswordTokenVerifier, AdminSessionVerifier)):
        verifier.revoke(token)
    response.delete_cookie(cookie_name, path="/")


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


@router.get("/accounts", response_model=list[AccountResponse])
def accounts(workspace_id: int = Query(..., ge=1), identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> list[AccountResponse]:
    try:
        require_workspace_membership(db, identity, workspace_id)
    except PermissionError as exc:
        raise HTTPException(status_code=403, detail="Workspace access denied") from exc
    rows = db.query(ProviderAccount).filter(ProviderAccount.workspace_id == workspace_id).order_by(ProviderAccount.id.asc()).all()
    return [AccountResponse(id=row.id, workspace_id=row.workspace_id, provider_id=row.provider_id, name=row.name, state=row.state, enabled=row.enabled, credential_status="CONFIGURED" if db.query(CredentialReference).filter(CredentialReference.account_id == row.id).first() else "MISSING") for row in rows]


@router.post("/accounts", response_model=AccountResponse, status_code=201)
def create_account(payload: AccountCreateRequest, identity: AuthenticatedIdentity = Depends(require_identity), db: Session = Depends(get_db)) -> AccountResponse:
    require_workspace_role(db, identity, payload.workspace_id, {"owner", "admin"})
    if not payload.secret_ref.startswith(("secret://", "env://")):
        raise HTTPException(status_code=422, detail="secret_ref must be a reference")
    if db.query(Provider).filter(Provider.id == payload.provider_id, Provider.enabled.is_(True)).one_or_none() is None:
        raise HTTPException(status_code=404, detail="Provider not found")
    row = ProviderAccount(workspace_id=payload.workspace_id, provider_id=payload.provider_id, name=payload.name, state="UNKNOWN")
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
