"""Performance regression tests for key API endpoints.

These tests measure response times for representative endpoints using the
existing FastAPI TestClient and pytest infrastructure. They serve as
regression tests — any significant degradation in response time should be
investigated.

These are NOT load tests: they run sequentially in a single process.
A dedicated load-testing framework (locust, k6, pytest-benchmark) is not
configured in this repository; adding one would require a new dependency
and owner approval.
"""

import time
from statistics import mean

import pytest
from fastapi.testclient import TestClient

from app.config.settings import Settings
from app.database.session import Base, get_db, engine
from app.main import create_app
from app.security import request_history


def _make_client(tmp_path):
    test_engine = engine
    testing_session = __import__("sqlalchemy.orm", fromlist=["sessionmaker"]).sessionmaker(
        bind=test_engine, autoflush=False, expire_on_commit=False
    )
    test_settings = Settings(
        _env_file=None,
        app_env="test",
        database_url="sqlite://",
        cors_origins="http://testserver",
        capital_flow_read_source="fixture",
    )
    app = create_app(app_settings=test_settings, db_engine=test_engine)

    def override_get_db():
        db = testing_session()
        try:
            yield db
        finally:
            db.close()

    app.dependency_overrides[get_db] = override_get_db
    request_history.clear()
    return TestClient(app)


@pytest.fixture
def perf_client(tmp_path):
    Base.metadata.create_all(bind=engine)
    client = _make_client(tmp_path)
    yield client
    Base.metadata.drop_all(bind=engine)
    engine.dispose()


def _time_request(client, method, path, **kwargs):
    start = time.perf_counter()
    response = getattr(client, method)(path, **kwargs)
    elapsed_ms = (time.perf_counter() - start) * 1000
    return response, elapsed_ms


def _warm_up(client):
    """Warm up the client with a couple of requests to avoid cold-start skew."""
    client.get("/api/health")
    client.get("/api/health")


def test_health_endpoint_response_time(perf_client):
    """Health endpoint should respond quickly (< 20ms after warm-up)."""
    _warm_up(perf_client)
    _, elapsed_ms = _time_request(perf_client, "get", "/api/health")
    assert elapsed_ms < 20, f"Health endpoint took {elapsed_ms:.1f}ms (target < 20ms)"


def test_ready_endpoint_response_time(perf_client):
    """Readiness endpoint should respond quickly (< 250ms after warm-up)."""
    _warm_up(perf_client)
    _, elapsed_ms = _time_request(perf_client, "get", "/api/ready")
    assert elapsed_ms < 250, f"Ready endpoint took {elapsed_ms:.1f}ms (target < 250ms)"


def test_versions_endpoint_response_time(perf_client):
    """Versions list endpoint should respond quickly (< 300ms after warm-up)."""
    _warm_up(perf_client)
    _, elapsed_ms = _time_request(perf_client, "get", "/api/versions")
    assert elapsed_ms < 300, f"Versions endpoint took {elapsed_ms:.1f}ms (target < 300ms)"


def test_battle_starters_endpoint_response_time(perf_client):
    """Battle starters endpoint should respond quickly (< 150ms after warm-up)."""
    _warm_up(perf_client)
    _, elapsed_ms = _time_request(perf_client, "get", "/battle-pets/starters")
    assert elapsed_ms < 150, f"Starters endpoint took {elapsed_ms:.1f}ms (target < 150ms)"


def test_response_times_regression(perf_client):
    """Repeated calls should stay within baseline thresholds.

    Runs 20 sequential requests to the health endpoint and asserts the
    mean response time stays under 10ms and the p95 under 25ms.
    """
    timings = []
    for _ in range(20):
        _, elapsed_ms = _time_request(perf_client, "get", "/api/health")
        timings.append(elapsed_ms)

    avg_ms = mean(timings)
    p95_ms = sorted(timings)[int(len(timings) * 0.95) - 1]

    assert avg_ms < 10, f"Average health response time {avg_ms:.1f}ms exceeds 10ms baseline"
    assert p95_ms < 25, f"p95 health response time {p95_ms:.1f}ms exceeds 25ms baseline"
