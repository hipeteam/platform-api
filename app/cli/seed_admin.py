import argparse
from getpass import getpass

from sqlalchemy import inspect

from app.database.session import SessionLocal
from app.models.system_user import SystemUser  # noqa: F401 - ensure model metadata is loaded
from app.services.system_users import create_admin_user


def main() -> int:
    parser = argparse.ArgumentParser(description="Create the initial global system admin account")
    parser.add_argument("--username", help="Admin username; if omitted, prompt interactively")
    args = parser.parse_args()

    username = args.username or input("Admin username [admin]: ").strip() or "admin"
    password = getpass("Admin password (input hidden): ")
    confirmation = getpass("Confirm admin password: ")
    if password != confirmation:
        parser.error("The passwords did not match")

    with SessionLocal() as db:
        if not inspect(db.bind).has_table("system_users"):
            parser.error("The system_users table is missing; run `python -m alembic upgrade head` first")
        try:
            user = create_admin_user(db, username, password)
        except ValueError as exc:
            parser.error(str(exc))
    print(f"Created system admin '{user.username}' (id={user.id}). The password was stored as a salted hash.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
