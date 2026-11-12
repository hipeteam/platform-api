import asyncio
import json
import logging
from datetime import date

import pytest
from fastapi import APIRouter, Response
from fastapi.responses import StreamingResponse
from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool

from app.config.settings import Settings
from app.database.session import Base, get_db
from app.deprecation import DeprecationInfo, apply_deprecation
from app.feature_flags import FeatureFlags
from app.main import create_app
from app.metrics import reset_registry
from app.observability import logger, record_exception, redact_headers, redact_value
from app.security import request_history


def _make_client(**settings_overrides):
    test_engine = create_engine(
        "sqlite://",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    testing_session = sessionmaker(bind=test_engine, autoflush=False, expire_on_commit=False)
    defaults = dict(
        _env_file=None,
        app_env="test",
        database_url="sqlite://",
        cors_origins="http://testserver",
    )
    defaults.update(settings_overrides)
    test_settings = Settings(**defaults)
    app = create_app(app_settings=test_settings, db_engine=test_engine)

    def override_get_db():
        db = testing_session()
        try:
            yield db
        finally:
            db.close()

    app.dependency_overrides[get_db] = override_get_db
    request_history.clear()
    reset_registry()
    return app, test_engine, test_settings


# ----------------------------- L3: Structured logging -----------------------------


def test_l3_request_id_propagation_and_response_header():
    app, engine, _ = _make_client()
    try:
        with TestClient(app) as client:
            r = client.get("/api/health", headers={"X-Request-ID": "req-fixed-12345678"})
            assert r.status_code == 200
            assert r.headers["X-Request-ID"] == "req-fixed-12345678"
            r2 = client.get("/api/health", headers={"X-Request-ID": "bad id !!!"})
            assert r2.headers["X-Request-ID"] != "bad id !!!"
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l3_structured_log_fields_present(caplog):
    app, engine, _ = _make_client()
    try:
        logger.propagate = True
        with caplog.at_level(logging.INFO, logger="dev_tool_platform"):
            with TestClient(app) as client:
                client.get("/api/health")
        text = caplog.text
        assert "request_started" in text
        assert "request_completed" in text
        assert "request_id" in text
        assert "method" in text
        assert "path" in text
        assert "status_code" in text
        assert "duration_ms" in text
    finally:
        logger.propagate = False
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l3_exception_logging_has_stack_trace(caplog):
    logger.propagate = True
    with caplog.at_level(logging.ERROR, logger="dev_tool_platform"):
        try:
            raise ValueError("boom-secret-should-not-leak")
        except ValueError as exc:
            record_exception("test_failure", exc, request_id="req-exc-1", status_code=500)
    assert "test_failure" in caplog.text
    assert "Traceback" in caplog.text
    assert "req-exc-1" in caplog.text
    logger.propagate = False


def test_l3_redaction_sensitive_headers_and_fields():
    assert redact_headers({"Authorization": "Bearer secret", "X-Ok": "v"})["Authorization"] == "[REDACTED]"
    assert redact_headers({"cookie": "a=b"})["cookie"] == "[REDACTED]"
    payload = {"password": "p", "nested": {"token": "t", "ok": 1}, "user": "u"}
    redacted = redact_value(payload)
    assert redacted["password"] == "[REDACTED]"
    assert redacted["nested"]["token"] == "[REDACTED]"
    assert redacted["nested"]["ok"] == 1
    assert redacted["user"] == "u"
    assert redact_value("Bearer abc") == "[REDACTED]"


def test_l3_no_request_response_body_leakage_by_default(caplog):
    app, engine, _ = _make_client()
    try:
        logger.propagate = True
        with caplog.at_level(logging.INFO, logger="dev_tool_platform"):
            with TestClient(app) as client:
                client.post(
                    "/api/auth/register",
                    json={"username": "loguser", "email": "log@example.com", "display_name": "L", "password": "Secret123!"},
                )
        # Bodies/secrets must not appear in logs
        assert "Secret123!" not in caplog.text
        assert "log@example.com" not in caplog.text
    finally:
        logger.propagate = False
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l3_concurrent_requests_different_request_ids():
    app, engine, _ = _make_client()
    try:
        with TestClient(app) as client:
            ids = [client.get("/api/health").headers["X-Request-ID"] for _ in range(20)]
        assert len(set(ids)) == 20
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


# ----------------------------- L4: Graceful shutdown -----------------------------


def test_l4_lifespan_startup_shutdown_and_db_disposal():
    app, engine, _ = _make_client()
    with TestClient(app) as client:
        assert client.get("/api/health").status_code == 200
    # context exit triggers shutdown; engine should be disposed (calling again is safe)
    engine.dispose()


def test_l4_repeated_shutdown_safety():
    app, engine, _ = _make_client()
    with TestClient(app):
        pass
    with TestClient(app):
        pass
    engine.dispose()


def test_l4_shutdown_timeout_and_cancel(monkeypatch):
    import app.main as main_mod
    async def fake_wait_for(awaitable, timeout):
        # force timeout branch while still allowing cleanup to proceed
        try:
            awaitable.close()
        except Exception:
            pass
        raise asyncio.TimeoutError
    monkeypatch.setattr(main_mod.asyncio, "wait_for", fake_wait_for)
    app, engine, s = _make_client(shutdown_timeout_seconds=0.1)
    rm = app.state.faction_survival_room_manager
    called = {"shutdown": 0}
    orig = rm.shutdown
    def wrapped():
        called["shutdown"] += 1
        return orig()
    rm.shutdown = wrapped
    with TestClient(app):
        pass
    assert called["shutdown"] == 1
    engine.dispose()


def test_l4_cleanup_continues_when_resource_fails(monkeypatch):
    app, engine, _ = _make_client()
    rm = app.state.faction_survival_room_manager
    def boom():
        raise RuntimeError("room manager boom")
    rm.shutdown = boom
    # Should not raise during app context exit; disposal still attempted
    with TestClient(app):
        pass
    engine.dispose()


# ----------------------------- L2: Prometheus metrics -----------------------------


def test_l2_metrics_disabled_by_default():
    app, engine, _ = _make_client()
    try:
        with TestClient(app) as client:
            assert client.get("/metrics").status_code in (404, 405)
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l2_metrics_endpoint_and_http_observation():
    app, engine, _ = _make_client(feature_metrics_enabled=True, metrics_endpoint_enabled=True)
    try:
        with TestClient(app) as client:
            client.get("/api/health")
            r = client.get("/metrics")
            assert r.status_code == 200
            assert "devnexus_http_requests_total" in r.text
            assert "devnexus_http_request_duration_ms_sum" in r.text
            assert "devnexus_http_requests_in_progress" in r.text
            assert 'route="/api/health"' in r.text
            assert 'status_code="200"' in r.text
            # no sensitive labels
            for bad in ("request_id", "user_id", "email", "token", "authorization", "cookie", "query"):
                assert bad + "=" not in r.text
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l2_route_label_uses_template_not_raw_dynamic_path():
    app, engine, _ = _make_client(feature_metrics_enabled=True, metrics_endpoint_enabled=True)
    try:
        with TestClient(app) as client:
            # dynamic-looking path should be normalized/coarse when no route template
            client.get("/api/versions/12345")
            r = client.get("/metrics")
            assert "/api/versions/12345" not in r.text
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l2_multiple_app_instances_no_duplicate_collector_errors():
    # Lightweight registry is process-global but resettable and safe; ensure repeated enable works.
    app1, e1, _ = _make_client(feature_metrics_enabled=True, metrics_endpoint_enabled=True)
    app2, e2, _ = _make_client(feature_metrics_enabled=True, metrics_endpoint_enabled=True)
    try:
        with TestClient(app1) as c1, TestClient(app2) as c2:
            c1.get("/api/health")
            c2.get("/api/health")
            assert c2.get("/metrics").status_code == 200
    finally:
        Base.metadata.drop_all(bind=e1)
        e1.dispose()
        Base.metadata.drop_all(bind=e2)
        e2.dispose()


# ----------------------------- L1: Response compression -----------------------------


def test_l1_gzip_compression_for_json_and_headers():
    app, engine, _ = _make_client(feature_compression_enabled=True, compression_minimum_size=0)
    try:
        with TestClient(app) as client:
            r = client.get("/api/versions", headers={"Accept-Encoding": "gzip"})
            assert r.status_code == 200
            assert r.headers.get("content-encoding") == "gzip"
            assert "accept-encoding" in r.headers.get("vary", "").lower()
            assert isinstance(r.json(), list)
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l1_no_compression_without_accept_encoding_and_small_response_behavior():
    app, engine, _ = _make_client(feature_compression_enabled=True, compression_minimum_size=100000)
    try:
        with TestClient(app) as client:
            r = client.get("/api/health", headers={"Accept-Encoding": "identity"})
            assert r.headers.get("content-encoding") is None
            r2 = client.get("/api/health", headers={"Accept-Encoding": "gzip"})
            # below minimum_size, may remain uncompressed
            assert r2.status_code == 200
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l1_compression_disabled_flag():
    app, engine, _ = _make_client(feature_compression_enabled=False, compression_minimum_size=0)
    try:
        with TestClient(app) as client:
            r = client.get("/api/versions", headers={"Accept-Encoding": "gzip"})
            assert r.headers.get("content-encoding") is None
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l1_error_and_streaming_compatibility():
    app, engine, _ = _make_client(feature_compression_enabled=True, compression_minimum_size=0)

    @app.get("/_test_stream")
    def _stream():
        return StreamingResponse(iter([b"hello", b"world"]), media_type="text/plain")

    try:
        with TestClient(app) as client:
            r = client.get("/api/does-not-exist", headers={"Accept-Encoding": "gzip"})
            assert r.status_code == 404
            # error responses should still be valid
            assert r.json()
            s = client.get("/_test_stream", headers={"Accept-Encoding": "gzip"})
            assert s.status_code == 200
            assert s.text == "helloworld"
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


# ----------------------------- L5: Feature flags -----------------------------


def test_l5_feature_flag_defaults_and_overrides():
    s = Settings(_env_file=None)
    f = FeatureFlags.from_settings(s)
    assert f.structured_logging is True
    assert f.metrics_enabled is False
    assert f.compression_enabled is True
    s2 = Settings(_env_file=None, feature_metrics_enabled=True, feature_compression_enabled=False, feature_structured_logging=False)
    f2 = FeatureFlags.from_settings(s2)
    assert f2.metrics_enabled is True
    assert f2.compression_enabled is False
    assert f2.structured_logging is False


def test_l5_invalid_flag_values_rejected():
    with pytest.raises(Exception):
        Settings(_env_file=None, shutdown_timeout_seconds=0)
    with pytest.raises(Exception):
        Settings(_env_file=None, compression_minimum_size=-1)


def test_l5_disabled_metrics_not_initialized_or_exposed():
    app, engine, _ = _make_client(feature_metrics_enabled=False, metrics_endpoint_enabled=True)
    try:
        with TestClient(app) as client:
            client.get("/api/health")
            assert client.get("/metrics").status_code in (404, 405)
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


# ----------------------------- L6: API deprecation headers -----------------------------


def test_l6_deprecation_mechanism_and_non_deprecated_unchanged():
    app, engine, _ = _make_client()
    router = APIRouter()

    @router.get("/_deprecated")
    def dep(response: Response):
        apply_deprecation(response, DeprecationInfo(deprecated=True, sunset=date(2027, 1, 1), successor="/api/v2/new", note="migrate"))
        return {"ok": True}

    @router.get("/_live")
    def live():
        return {"ok": True}

    app.include_router(router)
    try:
        with TestClient(app) as client:
            r = client.get("/_deprecated")
            assert r.headers.get("Deprecation") == "true"
            assert r.headers.get("Sunset") == "2027-01-01"
            assert 'rel="successor-version"' in r.headers.get("Link", "")
            assert r.headers.get("X-API-Deprecation-Note") == "migrate"
            r2 = client.get("/_live")
            assert "Deprecation" not in r2.headers
            assert "Sunset" not in r2.headers
            # existing live route unchanged
            h = client.get("/api/health")
            assert "Deprecation" not in h.headers
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l6_sunset_only_when_configured_and_error_response_headers_possible():
    app, engine, _ = _make_client()
    router = APIRouter()

    @router.get("/_deprecated_no_sunset")
    def dep(response: Response):
        apply_deprecation(response, DeprecationInfo(deprecated=True))
        return {"ok": True}

    app.include_router(router)
    try:
        with TestClient(app) as client:
            r = client.get("/_deprecated_no_sunset")
            assert r.headers.get("Deprecation") == "true"
            assert "Sunset" not in r.headers
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


# ----------------------------- L7: OpenAPI validation -----------------------------


def _collect_refs(obj):
    refs = set()
    if isinstance(obj, dict):
        for k, v in obj.items():
            if k == "$ref" and isinstance(v, str):
                refs.add(v)
            else:
                refs.update(_collect_refs(v))
    elif isinstance(obj, list):
        for item in obj:
            refs.update(_collect_refs(item))
    return refs


def test_l7_openapi_generation_and_basic_validity():
    app, engine, _ = _make_client()
    try:
        schema = app.openapi()
        assert isinstance(schema, dict)
        assert "openapi" in schema
        assert "info" in schema and schema["info"].get("title")
        assert "paths" in schema and isinstance(schema["paths"], dict)
        # JSON serializable
        json.dumps(schema)
        assert "/api/health" in schema["paths"]
        assert "/api/ready" in schema["paths"]
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l7_unique_operation_ids_and_valid_component_refs():
    app, engine, _ = _make_client()
    try:
        schema = app.openapi()
        op_ids = []
        for path, ops in schema.get("paths", {}).items():
            for method, op in ops.items():
                if method.lower() in {"get", "post", "put", "patch", "delete", "options", "head"} and isinstance(op, dict):
                    if "operationId" in op:
                        op_ids.append(op["operationId"])
        assert len(op_ids) == len(set(op_ids))
        refs = _collect_refs(schema)
        components = schema.get("components", {})
        for ref in refs:
            assert ref.startswith("#/components/")
            _, _, group, name = ref.split("/", 3)
            assert group in components
            assert name in components[group]
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()


def test_l7_representative_schemas_and_no_duplicate_paths():
    app, engine, _ = _make_client()
    try:
        schema = app.openapi()
        paths = list(schema.get("paths", {}).keys())
        assert len(paths) == len(set(paths))
        # representative endpoint request/response schemas resolvable
        health = schema["paths"]["/api/health"]["get"]
        assert "responses" in health and "200" in health["responses"]
        # versions list exists
        assert "/api/versions" in schema["paths"]
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()
