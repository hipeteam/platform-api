from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import UserIdentity


def test_external_identity_uses_issuer_and_subject_as_unique_key():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[UserIdentity.__table__])
    session = sessionmaker(bind=engine)()
    try:
        session.add(UserIdentity(issuer="https://id.example", subject="user-1", email="user@example.com"))
        session.commit()

        duplicate = UserIdentity(issuer="https://id.example", subject="user-1")
        session.add(duplicate)
        try:
            session.commit()
        except Exception:
            session.rollback()
        else:
            raise AssertionError("issuer and subject must be unique")
    finally:
        session.close()
        engine.dispose()
