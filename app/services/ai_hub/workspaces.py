from sqlalchemy.orm import Session
from fastapi import HTTPException, status

from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership
from app.services.ai_hub.security import AuthenticatedIdentity


def resolve_identity(db: Session, identity: AuthenticatedIdentity) -> UserIdentity:
    record = (
        db.query(UserIdentity)
        .filter(UserIdentity.issuer == identity.issuer, UserIdentity.subject == identity.subject, UserIdentity.is_active.is_(True))
        .one_or_none()
    )
    if record is None:
        record = UserIdentity(issuer=identity.issuer, subject=identity.subject, email=identity.email, display_name=identity.display_name)
        db.add(record)
        db.flush()
    return record


def require_workspace_membership(db: Session, identity: AuthenticatedIdentity, workspace_id: int) -> WorkspaceMembership:
    user = resolve_identity(db, identity)
    membership = (
        db.query(WorkspaceMembership)
        .filter(
            WorkspaceMembership.workspace_id == workspace_id,
            WorkspaceMembership.user_identity_id == user.id,
            WorkspaceMembership.is_active.is_(True),
        )
        .one_or_none()
    )
    if membership is None and ("admin" in identity.roles or "ai_hub:admin" in identity.scopes):
        workspace = db.query(Workspace).filter(Workspace.id == workspace_id).one_or_none()
        if workspace is not None:
            membership = (
                db.query(WorkspaceMembership)
                .filter(
                    WorkspaceMembership.workspace_id == workspace.id,
                    WorkspaceMembership.user_identity_id == user.id,
                )
                .one_or_none()
            )
            if membership is None:
                membership = WorkspaceMembership(workspace_id=workspace.id, user_identity_id=user.id, role="owner", is_active=True)
                db.add(membership)
            else:
                membership.role = "owner"
                membership.is_active = True
            db.flush()
    if membership is None:
        raise PermissionError("Workspace access denied")
    return membership


def require_workspace_role(db: Session, identity: AuthenticatedIdentity, workspace_id: int, roles: set[str]) -> WorkspaceMembership:
    try:
        membership = require_workspace_membership(db, identity, workspace_id)
    except PermissionError as exc:
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="Workspace access denied") from exc
    if membership.role not in roles:
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="Insufficient workspace role")
    return membership


def ensure_admin_workspace(
    db: Session,
    identity: AuthenticatedIdentity,
    *,
    name: str,
    slug: str,
) -> WorkspaceMembership:
    """Create the deterministic local workspace membership used by dev login."""
    workspace = db.query(Workspace).filter(Workspace.slug == slug).one_or_none()
    if workspace is None:
        workspace = Workspace(name=name, slug=slug)
        db.add(workspace)
        db.flush()
    user = resolve_identity(db, identity)
    membership = (
        db.query(WorkspaceMembership)
        .filter(
            WorkspaceMembership.workspace_id == workspace.id,
            WorkspaceMembership.user_identity_id == user.id,
        )
        .one_or_none()
    )
    if membership is None:
        membership = WorkspaceMembership(workspace_id=workspace.id, user_identity_id=user.id, role="owner", is_active=True)
        db.add(membership)
        db.commit()
        db.refresh(membership)
    elif membership.role != "owner" or not membership.is_active:
        membership.role = "owner"
        membership.is_active = True
        db.commit()
        db.refresh(membership)
    return membership
