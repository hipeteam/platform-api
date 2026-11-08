"""Love Lab API Routes: Authentication, Secret Unlock, Experience Creation and Public Viewing."""

import secrets
from typing import Any, Dict, List, Optional
from fastapi import APIRouter, Depends, HTTPException, Request, Response, status
from pydantic import BaseModel, Field
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.love_pet import (
    LoveExperience,
    LoveExperienceStatus,
    LoveExperienceType,
)
from app.models.user import User
from app.services.love_lab.security import (
    LOVE_LAB_COOKIE_NAME,
    SESSION_TTL_SECONDS,
    generate_session_token,
    verify_love_lab_password,
    verify_session_token,
)
from app.services.system_users import authenticate_admin_user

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
    token = request.cookies.get(LOVE_LAB_COOKIE_NAME)
    if not token:
        auth_header = request.headers.get("Authorization")
        if auth_header and auth_header.startswith("Bearer "):
            token = auth_header.split(" ", 1)[1]
    if not token:
        return None
    # 1. Signed token check
    if verify_session_token(token):
        parts = token.split(":")
        subject = parts[0]
        user = db.query(User).filter((User.id == subject) | (User.username == subject)).first()
        if user and user.role == "admin":
            return user
        # Legacy fallback if subject is creator or admin
        admin_row = db.query(User).filter(User.role == "admin").first()
        return admin_row
    # 2. Check AI Hub admin verifier
    verifier = getattr(request.app.state, "ai_hub_identity_verifier", None)
    if verifier:
        try:
            identity = verifier.verify(token)
            if identity and "admin" in identity.roles:
                user = db.query(User).filter(User.id == identity.subject).first()
                if user:
                    return user
                return db.query(User).filter(User.role == "admin").first()
        except Exception:
            pass
    # 3. Check Anima account token
    try:
        from app.routes.anima_accounts import player_from_token
        player = player_from_token(token, db)
        if player and player.role == "admin":
            return player
    except Exception:
        pass
    return None


def require_love_lab_session(request: Request, db: Session = Depends(get_db)) -> User:
    admin = get_current_love_lab_admin(request, db)
    if admin is None:
        token = request.cookies.get(LOVE_LAB_COOKIE_NAME) or (request.headers.get("Authorization") or "").replace("Bearer ", "").strip()
        if token and verify_session_token(token):
            fallback_admin = db.query(User).filter(User.role == "admin").first()
            if fallback_admin:
                return fallback_admin
            return User(id="admin", username="admin", role="admin")
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Xưởng Tình Yêu yêu cầu quyền Quản trị viên (Admin). Vui lòng đăng nhập tài khoản Admin.",
        )
    return admin


# -----------------------------------------------------------------------------
# Auth & Security Endpoints
# -----------------------------------------------------------------------------

@router.post("/unlock", response_model=UnlockResponse)
def unlock_love_lab(payload: UnlockRequest, response: Response, db: Session = Depends(get_db)):
    """Verify Admin credentials (or fallback PIN) and set signed HttpOnly session cookie."""
    admin_user = authenticate_admin_user(db, payload.username or "admin", payload.password)
    is_legacy_valid = verify_love_lab_password(payload.password)
    if admin_user is None and not is_legacy_valid:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Thông tin xác thực Quản trị viên không chính xác. Quyền truy cập bị từ chối.",
        )
    subject = str(admin_user.id) if admin_user else "admin"
    token = generate_session_token(subject)
    response.set_cookie(
        key=LOVE_LAB_COOKIE_NAME,
        value=token,
        max_age=SESSION_TTL_SECONDS,
        httponly=True,
        samesite="lax",
        secure=False,
    )
    return UnlockResponse(
        authenticated=True,
        message="Mở khóa Xưởng Tình Yêu thành công. Chào mừng Quản trị viên!",
        token=token,
    )


@router.post("/lock")
def lock_love_lab(response: Response):
    """End the Love Lab session."""
    response.delete_cookie(LOVE_LAB_COOKIE_NAME)
    return {"authenticated": False, "message": "Love Lab locked."}


@router.get("/session", response_model=SessionCheckResponse)
def check_session(request: Request, db: Session = Depends(get_db)):
    """Check if current client has a valid Love Lab session."""
    admin = get_current_love_lab_admin(request, db)
    if admin is not None:
        return SessionCheckResponse(authenticated=True)
    token = request.cookies.get(LOVE_LAB_COOKIE_NAME)
    if not token:
        auth_header = request.headers.get("Authorization")
        if auth_header and auth_header.startswith("Bearer "):
            token = auth_header.split(" ", 1)[1]
    is_valid = verify_session_token(token)
    return SessionCheckResponse(authenticated=is_valid)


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
    from datetime import datetime
    exp = db.query(LoveExperience).filter(LoveExperience.slug == slug).first()
    if not exp:
        raise HTTPException(status_code=404, detail="Experience not found")
    if not exp.accepted_at:
        exp.accepted_at = datetime.utcnow()
        db.commit()
    return {"success": True, "message": "Celebration recorded!"}
