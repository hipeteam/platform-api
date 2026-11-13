"""Canonical login route shared by player and admin clients."""

from fastapi import APIRouter, Depends, Request, Response, status
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.user import RoleCode
from app.routes.anima_accounts import to_player
from app.schemas.auth import UnifiedLoginRequest, UnifiedLoginResponse
from app.services.ai_hub.security import (
    AdminSessionVerifier,
    AuthenticatedIdentity,
    get_identity_verifier,
)
from app.services.ai_hub.workspaces import ensure_admin_workspace
from app.services.auth_service import login_user

router = APIRouter(prefix="/auth", tags=["auth"])


@router.post(
    "/login",
    response_model=UnifiedLoginResponse,
    status_code=status.HTTP_200_OK,
)
async def unified_login(
    payload: UnifiedLoginRequest,
    request: Request,
    response: Response,
    db: Session = Depends(get_db),
) -> UnifiedLoginResponse:
    """Authenticate by username or email and prepare an admin workspace when needed."""
    result = await login_user(
        identifier=payload.username,
        password=payload.password,
        request=request,
        response=response,
        db=db,
    )
    workspace_id = None
    if result.role in {RoleCode.ADMIN.value, RoleCode.OWNER.value}:
        identity = AuthenticatedIdentity(
            issuer="db://system-users",
            subject=str(result.user.id),
            email=result.user.email,
            display_name=result.user.display_name or result.user.username,
            roles=(result.role,),
            scopes=("ai_hub:admin",),
        )
        try:
            membership = ensure_admin_workspace(
                db,
                identity,
                name=request.app.state.settings.ai_hub_admin_workspace_name,
                slug=request.app.state.settings.ai_hub_admin_workspace_slug,
            )
        except Exception:
            verifier = get_identity_verifier(request)
            if isinstance(verifier, AdminSessionVerifier):
                await verifier.revoke(result.token, request)
            raise
        workspace_id = membership.workspace_id

    return UnifiedLoginResponse(
        token=result.token,
        access_token=result.access_token,
        expires_in=result.expires_in,
        user_id=str(result.user.id),
        username=result.user.username,
        email=result.user.email,
        display_name=result.user.display_name,
        role=result.role,
        must_change_password=result.must_change_password,
        player=to_player(result.user, db),
        workspace_id=workspace_id,
    )
