import re
from uuid import uuid4

from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from app.models.user import RoleCode, User
from app.services.system_user_passwords import hash_password, validate_admin_password, verify_password


_USERNAME_PATTERN = re.compile(r"^[a-z0-9][a-z0-9._-]{2,79}$")
_DUMMY_PASSWORD_HASH = hash_password("not-a-real-system-user-password")


def create_admin_user(db: Session, username: str, password: str, email: str | None = None, display_name: str | None = None) -> User:
    normalized_username = username.strip().lower()
    if not _USERNAME_PATTERN.fullmatch(normalized_username):
        raise ValueError("Username must be 3-80 lowercase letters, digits, dots, underscores, or hyphens")
    validated_password = validate_admin_password(password)
    if validated_password is None:
        raise ValueError("Password is required")
    if db.query(User.id).filter(User.username == normalized_username).first():
        raise ValueError("That system user already exists; the seeder will not overwrite it")

    user = User(
        id=str(uuid4()),
        username=normalized_username,
        email=email or f"{normalized_username}@devnexus.local",
        display_name=display_name or normalized_username.capitalize(),
        password_hash=hash_password(validated_password),
        role=RoleCode.ADMIN.value,
        permissions_json=["*"],
        is_active=True,
    )
    db.add(user)
    try:
        db.commit()
    except IntegrityError as exc:
        db.rollback()
        raise ValueError("That system user already exists; the seeder will not overwrite it") from exc
    db.refresh(user)
    return user


def authenticate_admin_user(db: Session, username: str, password: str) -> User | None:
    normalized_username = username.strip().lower()
    user = db.query(User).filter(User.username == normalized_username).one_or_none()
    password_hash = user.password_hash if user and user.is_active else _DUMMY_PASSWORD_HASH
    password_valid = verify_password(password, password_hash)
    if user is None or not user.is_active or user.role not in RoleCode.admin_roles() or not password_valid:
        return None
    return user
