import hashlib
import hmac
import secrets


PASSWORD_HASH_ITERATIONS = 600_000
PASSWORD_HASH_ALGORITHM = "pbkdf2_sha256"
COMMON_ADMIN_PASSWORDS = {
    "123456", "123456789", "12345678", "1234567890", "password", "password1",
    "admin", "admin123", "administrator", "qwerty", "qwerty123", "letmein",
    "welcome", "welcome123", "iloveyou", "abc123", "changeme", "passw0rd",
    "111111", "000000", "123123", "root", "toor", "test", "guest",
}


def validate_admin_password(password: str | None) -> str | None:
    if password is None:
        return None
    candidate = password.strip()
    if not candidate:
        return None
    normalized = candidate.lower()
    if len(candidate) < 14:
        raise ValueError("Admin password must be at least 14 characters")
    if normalized in COMMON_ADMIN_PASSWORDS or any(
        common in normalized for common in ("password", "admin", "qwerty", "letmein", "welcome", "changeme", "iloveyou")
    ):
        raise ValueError("Admin password is a commonly used password")
    if len(set(normalized)) < 7:
        raise ValueError("Admin password must use more varied characters")
    return candidate


def hash_password(password: str) -> str:
    salt = secrets.token_bytes(16)
    digest = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, PASSWORD_HASH_ITERATIONS)
    return f"{PASSWORD_HASH_ALGORITHM}${PASSWORD_HASH_ITERATIONS}${salt.hex()}${digest.hex()}"


def verify_password(password: str, encoded_hash: str) -> bool:
    try:
        algorithm, iterations_text, salt_hex, expected_hex = encoded_hash.split("$", 3)
        iterations = int(iterations_text)
        if algorithm != PASSWORD_HASH_ALGORITHM or not 100_000 <= iterations <= 2_000_000:
            return False
        salt = bytes.fromhex(salt_hex)
        expected = bytes.fromhex(expected_hex)
    except (ValueError, TypeError):
        return False
    actual = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, iterations)
    return hmac.compare_digest(actual, expected)
