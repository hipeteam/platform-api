import pytest

from app.database.session import get_db
from app.models.system_user import SystemUser
from app.services.system_users import authenticate_admin_user, create_admin_user


def test_seeded_system_user_stores_hash_and_authenticates(client):
    db = next(client.app.dependency_overrides[get_db]())
    try:
        user = create_admin_user(db, "Admin", "OakRiver!72Cobalt_Sun")
        assert user.username == "admin"
        assert user.role == "admin"
        assert user.password_hash != "OakRiver!72Cobalt_Sun"
        assert user.password_hash.startswith("pbkdf2_sha256$600000$")
        assert authenticate_admin_user(db, "ADMIN", "OakRiver!72Cobalt_Sun").id == user.id
        assert authenticate_admin_user(db, "admin", "wrong-password") is None
    finally:
        db.close()


def test_seeder_refuses_to_overwrite_existing_admin(client):
    db = next(client.app.dependency_overrides[get_db]())
    try:
        user = create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
        original_hash = user.password_hash
        with pytest.raises(ValueError, match="already exists"):
            create_admin_user(db, "ADMIN", "OakRiver!73Cobalt_Sun")
        assert db.query(SystemUser).filter_by(username="admin").one().password_hash == original_hash
    finally:
        db.close()


def test_inactive_admin_cannot_authenticate(client):
    db = next(client.app.dependency_overrides[get_db]())
    try:
        user = create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
        user.is_active = False
        db.commit()
        assert authenticate_admin_user(db, "admin", "OakRiver!72Cobalt_Sun") is None
    finally:
        db.close()
