"""Unified authentication routes.

Single login entry point (POST /api/auth/login) used by both player
(Anima Arena) and admin (AI Hub) clients. Replaces the split
/anima/accounts/login and /ai-hub/auth/login channels over time while
keeping those legacy endpoints operational for backward compatibility.
"""

from fastapi import APIRouter, Depends, HTTPException, Request, Response, status
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.user import User
from app.schemas.auth import UnifiedLoginRequest, UnifiedLoginResponse
from app.services.ai_hub.security import get_identity_verifier, get_session_token
from app.services.auth_service import login_user, logout_user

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
    """Unified login: authenticate by username or email, issue one session."""
    result = await login_user(
        identifier=payload.identifier,
        password=payload.password,
        request=request,
        response=response,
        db=db,
    )
    return UnifiedLoginResponse(
        access_token=result.access_token,
        expires_in=result.expires_in,
        user_id=str(result.user.id),
        username=result.user.username,
        email=result.user.email,
        display_name=result.user.display_name,
        role=result.role,
        must_change_password=result.must_change_password,
    )


@router.post(
    "/logout",
    status_code=status.HTTP_204_NO_CONTENT,
)
async def unified_logout(
    request: Request,
    response: Response,
) -> None:
    """Unified logout: revoke session and clear cookies."""
    await logout_user(request=request, response=response)


@router.get("/me")
async def unified_me(
    request: Request,
    response: Response,
    db: Session = Depends(get_db),
) -> dict:
    """Return the currently authenticated user's identity."""
    try:
        token = get_session_token(request)
    except HTTPException as error:
        if error.status_code != status.HTTP_401_UNAUTHORIZED:
            raise
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
    verifier = get_identity_verifier(request)
    identity = verifier.verify(token, request)
    user = db.query(User).filter(User.id == identity.subject).one_or_none()
    if user is None or not user.is_active:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
    return {
        "issuer": identity.issuer,
        "subject": identity.subject,
        "email": identity.email,
        "display_name": identity.display_name,
        "roles": list(identity.roles),
        "scopes": list(identity.scopes),
        "username": user.username,
        "role": user.role,
    }
