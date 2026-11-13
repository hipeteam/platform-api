"""Love Lab API Routes: Authentication, Secret Unlock, Experience Creation and Public Viewing."""

import secrets
from typing import Any, Dict, List, Optional

from app.utils.datetime import utc_now_naive

from fastapi import APIRouter, Depends, HTTPException, Request, Response, status
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.love_pet import (
    LoveExperience,
    LoveExperienceStatus,
    LoveExperienceType,
)
from app.models.user import RoleCode, User
from app.services.system_users import authenticate_admin_user
from app.services.ai_hub.security import (
    AdminSessionVerifier,
    AuthenticatedIdentity,
    delete_session_cookies,
    get_identity_verifier,
    get_session_token,
    is_admin_identity,
    require_identity,
    set_session_cookie,
)

router = APIRouter(prefix="/love-lab", tags=["Love Lab"])


# -----------------------------------------------------------------------------
# Schemas
# -----------------------------------------------------------------------------

class UnlockRequest(BaseModel):
    username: Optional[str] = "admin"
    password: str = Field(..., min_length=1, max_length=128)


class UnlockResponse(BaseModel):
    authenticated: bool
    message: str
    token: Optional[str] = None
    access_token: Optional[str] = None
    expires_in: Optional[int] = None


class SessionCheckResponse(BaseModel):
    authenticated: bool


class ExperienceCreatePayload(BaseModel):
    type: LoveExperienceType = LoveExperienceType.CONFESSION
    title: str = Field("Our Little Secret", max_length=255)
    recipient_name: str = Field("My Love", max_length=100)
    theme_config: Dict[str, Any] = Field(default_factory=dict)
    content_config: Dict[str, Any] = Field(default_factory=dict)
    recipient_passcode: Optional[str] = None


class ExperienceUpdatePayload(BaseModel):
    title: Optional[str] = Field(None, max_length=255)
    recipient_name: Optional[str] = Field(None, max_length=100)
    theme_config: Optional[Dict[str, Any]] = None
    content_config: Optional[Dict[str, Any]] = None
    status: Optional[LoveExperienceStatus] = None


class ExperienceSummary(BaseModel):
    id: str
    type: str
    title: str
    slug: str
    recipient_name: str
    status: str
    view_count: int
    accepted_at: Optional[str] = None
    created_at: str
    updated_at: str


class PublicExperienceResponse(BaseModel):
    id: str
    type: str
    title: str
    slug: str
    recipient_name: str
    theme_config: Dict[str, Any]
    content_config: Dict[str, Any]
    has_passcode: bool
    accepted_at: Optional[str] = None


def get_current_love_lab_admin(request: Request, db: Session) -> Optional[User]:
    try:
        identity = get_identity_verifier(request).verify(get_session_token(request), request)
    except HTTPException as error:
        if error.status_code == status.HTTP_401_UNAUTHORIZED:
            return None
        raise
    if not is_admin_identity(identity):
        return None
    return db.query(User).filter(User.id == identity.subject, User.is_active.is_(True)).one_or_none()


def require_love_lab_session(
    identity: AuthenticatedIdentity = Depends(require_identity),
    db: Session = Depends(get_db),
) -> User:
    if not is_admin_identity(identity):
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="Admin access required")
    admin = db.query(User).filter(User.id == identity.subject, User.is_active.is_(True)).one_or_none()
    if admin is None:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
    return admin


# -----------------------------------------------------------------------------
# Auth & Security Endpoints
# -----------------------------------------------------------------------------

@router.post("/unlock", response_model=UnlockResponse)
async def unlock_love_lab(payload: UnlockRequest, response: Response, request: Request, db: Session = Depends(get_db)):
    """Compatibility login endpoint that issues the shared administrator session."""
    verifier = getattr(request.app.state, "auth_session_verifier", None)
    if not isinstance(verifier, AdminSessionVerifier):
        raise HTTPException(status_code=503, detail="Authentication service is unavailable")
    client_key = request.client.host if request.client else "unknown"
    await verifier.check_login_allowed(client_key)
    admin_user = authenticate_admin_user(db, payload.username or "admin", payload.password)
    if admin_user is None:
        await verifier.record_failed_login(client_key)
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Thông tin xác thực Quản trị viên không chính xác. Quyền truy cập bị từ chối.",
        )
    identity = AuthenticatedIdentity(
        issuer="db://system-users",
        subject=str(admin_user.id),
        email=admin_user.email,
        display_name=admin_user.display_name or admin_user.username,
        roles=(admin_user.role,),
        scopes=("ai_hub:admin",) if admin_user.role in RoleCode.admin_roles() else (),
    )
    token, expires_in = await verifier.issue(
        identity,
        client_key,
        getattr(request.app.state, "auth_session_factory", None),
    )
    set_session_cookie(response, request, token, expires_in)
    return UnlockResponse(
        authenticated=True,
        message="Mở khóa Xưởng Tình Yêu thành công. Chào mừng Quản trị viên!",
        token=token,
        access_token=token,
        expires_in=expires_in,
    )


@router.post("/lock")
async def lock_love_lab(response: Response, request: Request):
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
    return {"authenticated": False, "message": "Love Lab locked."}


@router.get("/session", response_model=SessionCheckResponse)
def check_session(request: Request, db: Session = Depends(get_db)):
    """Compatibility check for the shared administrator session."""
    admin = get_current_love_lab_admin(request, db)
    if admin is not None:
        return SessionCheckResponse(authenticated=True)
    return SessionCheckResponse(authenticated=False)


# -----------------------------------------------------------------------------
# Protected Studio Endpoints (Requires valid 1997 unlock session)
# -----------------------------------------------------------------------------

@router.get("/experiences", response_model=List[ExperienceSummary], dependencies=[Depends(require_love_lab_session)])
def list_experiences(limit: int = 100, db: Session = Depends(get_db)):
    """List all created experiences for the studio creator."""
    items = db.query(LoveExperience).order_by(LoveExperience.created_at.desc()).limit(limit).all()
    return [
        ExperienceSummary(
            id=item.id,
            type=item.type.value if hasattr(item.type, "value") else str(item.type),
            title=item.title,
            slug=item.slug,
            recipient_name=item.recipient_name,
            status=item.status.value if hasattr(item.status, "value") else str(item.status),
            view_count=item.view_count,
            accepted_at=item.accepted_at.isoformat() if item.accepted_at else None,
            created_at=item.created_at.isoformat(),
            updated_at=item.updated_at.isoformat(),
        )
        for item in items
    ]


@router.post("/experiences", response_model=ExperienceSummary)
def create_experience(payload: ExperienceCreatePayload, admin: User = Depends(require_love_lab_session), db: Session = Depends(get_db)):
    """Create a new experience draft with a cryptographically secure random slug."""
    random_slug = secrets.token_urlsafe(12)
    owner_id = str(admin.id) if admin and hasattr(admin, "id") and admin.id != "admin" else None
    exp = LoveExperience(
        owner_id=owner_id,
        type=payload.type,
        title=payload.title,
        recipient_name=payload.recipient_name,
        slug=random_slug,
        status=LoveExperienceStatus.DRAFT,
        theme_config=payload.theme_config or {
            "palette": "rose_gold",
            "particles": "floating_hearts",
            "font_family": "serif",
        },
        content_config=payload.content_config or {
            "question": "Will you be my Valentine?",
            "message": "Every moment with you feels like magic...",
            "yes_text": "YES! A thousand times YES ❤️",
            "no_button_behavior": "dodge",
        },
    )
    db.add(exp)
    db.commit()
    db.refresh(exp)
    return ExperienceSummary(
        id=exp.id,
        type=exp.type.value if hasattr(exp.type, "value") else str(exp.type),
        title=exp.title,
        slug=exp.slug,
        recipient_name=exp.recipient_name,
        status=exp.status.value if hasattr(exp.status, "value") else str(exp.status),
        view_count=exp.view_count,
        accepted_at=None,
        created_at=exp.created_at.isoformat(),
        updated_at=exp.updated_at.isoformat(),
    )


@router.put("/experiences/{experience_id}", response_model=ExperienceSummary, dependencies=[Depends(require_love_lab_session)])
def update_experience(experience_id: str, payload: ExperienceUpdatePayload, db: Session = Depends(get_db)):
    """Update experience content, theme or publish status."""
    exp = db.query(LoveExperience).filter(LoveExperience.id == experience_id).first()
    if not exp:
        raise HTTPException(status_code=404, detail="Experience not found")
    if payload.title is not None:
        exp.title = payload.title
    if payload.recipient_name is not None:
        exp.recipient_name = payload.recipient_name
    if payload.theme_config is not None:
        exp.theme_config = payload.theme_config
    if payload.content_config is not None:
        exp.content_config = payload.content_config
    if payload.status is not None:
        exp.status = payload.status
    db.commit()
    db.refresh(exp)
    return ExperienceSummary(
        id=exp.id,
        type=exp.type.value if hasattr(exp.type, "value") else str(exp.type),
        title=exp.title,
        slug=exp.slug,
        recipient_name=exp.recipient_name,
        status=exp.status.value if hasattr(exp.status, "value") else str(exp.status),
        view_count=exp.view_count,
        accepted_at=exp.accepted_at.isoformat() if exp.accepted_at else None,
        created_at=exp.created_at.isoformat(),
        updated_at=exp.updated_at.isoformat(),
    )


# -----------------------------------------------------------------------------
# Public Recipient View Endpoint (Protected only by random slug / optional passcode)
# -----------------------------------------------------------------------------

@router.get("/public/{slug}", response_model=PublicExperienceResponse)
def get_public_experience(slug: str, db: Session = Depends(get_db)):
    """View an experience by its secret unguessable slug."""
    exp = db.query(LoveExperience).filter(LoveExperience.slug == slug).first()
    if not exp:
        raise HTTPException(status_code=404, detail="Experience not found or link has expired.")
    # Increment view count
    exp.view_count += 1
    db.commit()
    return PublicExperienceResponse(
        id=exp.id,
        type=exp.type.value if hasattr(exp.type, "value") else str(exp.type),
        title=exp.title,
        slug=exp.slug,
        recipient_name=exp.recipient_name,
        theme_config=exp.theme_config or {},
        content_config=exp.content_config or {},
        has_passcode=bool(exp.recipient_passcode_hash),
        accepted_at=exp.accepted_at.isoformat() if exp.accepted_at else None,
    )


@router.post("/public/{slug}/accept")
def record_public_acceptance(slug: str, db: Session = Depends(get_db)):
    """Record when the recipient happily clicks YES!"""
    exp = db.query(LoveExperience).filter(LoveExperience.slug == slug).first()
    if not exp:
        raise HTTPException(status_code=404, detail="Experience not found")
    if not exp.accepted_at:
        exp.accepted_at = utc_now_naive()
        db.commit()
    return {"success": True, "message": "Celebration recorded!"}
