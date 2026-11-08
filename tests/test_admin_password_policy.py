import pytest

from app.services.system_user_passwords import hash_password, validate_admin_password, verify_password


@pytest.mark.parametrize("password", ["123456", "password", "admin123", "qwerty123", "Welcome123!", "qwerty@123"])
def test_common_admin_passwords_are_rejected(password):
    with pytest.raises(ValueError):
        validate_admin_password(password)


def test_strong_admin_password_is_accepted():
    assert validate_admin_password("OakRiver!72Cobalt_Sun") == "OakRiver!72Cobalt_Sun"


def test_admin_password_hash_is_salted_and_verified():
    password = "OakRiver!72Cobalt_Sun"
    first = hash_password(password)
    second = hash_password(password)
    assert first != second
    assert verify_password(password, first)
    assert not verify_password("wrong-password", first)
