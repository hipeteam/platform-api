from collections.abc import Iterator

import pytest
from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import Session, sessionmaker
from sqlalchemy.pool import StaticPool

from app.config.settings import Settings
from app.database.session import Base, get_db
from app.main import create_app
from app.security import request_history


@pytest.fixture
def client() -> Iterator[TestClient]:
    test_engine = create_engine(
        "sqlite://",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    testing_session = sessionmaker(bind=test_engine, autoflush=False, expire_on_commit=False)
    test_settings = Settings(
        _env_file=None,
        app_env="test",
        database_url="sqlite://",
        cors_origins="http://testserver",
    )
    app = create_app(app_settings=test_settings, db_engine=test_engine)

    def override_get_db() -> Iterator[Session]:
        db = testing_session()
        try:
            yield db
        finally:
            db.close()

    app.dependency_overrides[get_db] = override_get_db
    request_history.clear()
    with TestClient(app) as test_client:
        test_client.session_factory = testing_session  # type: ignore[attr-defined]
        yield test_client
    app.dependency_overrides.clear()
    Base.metadata.drop_all(bind=test_engine)
    test_engine.dispose()


@pytest.fixture
def db_session(client: TestClient) -> Iterator[Session]:
    """Session bound to the same DB as the test client/app."""
    session_factory = getattr(client, "session_factory", None) or getattr(client.app.state, "db_session_factory", None)
    assert session_factory is not None
    session = session_factory()
    try:
        yield session
    finally:
        session.close()
