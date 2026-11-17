import asyncio
import time
from contextlib import asynccontextmanager
from urllib.parse import urlsplit, urlunsplit

from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.middleware.gzip import GZipMiddleware
from starlette.responses import JSONResponse, PlainTextResponse
from sqlalchemy import text
from sqlalchemy.engine import Engine
from sqlalchemy.orm import sessionmaker

from app.config.cors import parse_allowed_origins
from app.config.settings import Settings, settings
from app.database.session import Base, dispose_engine, engine
from app.errors import APIError, ERR_INTERNAL_SERVER_ERROR, HTTP_500_INTERNAL_SERVER_ERROR
from app.feature_flags import FeatureFlags
from app.metrics import get_registry, safe_route_template
from app.models import ai_hub as ai_hub_models  # noqa: F401
from app.models import anima_account as anima_account_models  # noqa: F401
from app.models import battle_pet as battle_pet_models  # noqa: F401
from app.models import love_pet as love_pet_models  # noqa: F401
from app.models import slither_arena as slither_arena_models  # noqa: F401
from app.models import system_user as system_user_models  # noqa: F401
from app.models import version as version_models  # noqa: F401
from app.models import happy_club as happy_club_models  # noqa: F401
from app.models import agentflow as agentflow_models  # noqa: F401
from app.observability import configure_logging, record_event, record_exception
from app.routes import (
    agentflow,
    ai_hub,
    anima_accounts,
    auth,
    battle_pets,
    faction_survival,
    gateway,
    happy_club,
    love_lab,
    pet_world,
    slither_arena,
    versions,
)
from app.security import rate_limit_middleware, sanitize_request_id
from app.services.ai_hub.security import AdminSessionVerifier
from app.services.faction_survival.room_manager import FactionSurvivalRoomManager
from app.services.happy_club.realtime import HappyClubRealtimeManager
from app.services.happy_club.rooms import happy_club_room_store


def mask_database_url(database_url: str) -> str:
    parsed = urlsplit(database_url)
    if not parsed.scheme or not parsed.netloc:
        return database_url

    host = parsed.hostname or ""
    port = f":{parsed.port}" if parsed.port else ""
    netloc = f"***:***@{host}{port}" if (parsed.username or parsed.password) else f"{host}{port}"
    return urlunsplit((parsed.scheme, netloc, parsed.path, parsed.query, parsed.fragment))


def validate_production_settings(app_settings: Settings) -> None:
    if app_settings.app_env.lower() != "production":
        return

    if app_settings.get_database_url().startswith(("sqlite:", "sqlite+")):
        raise RuntimeError("Production requires a server database; SQLite is not supported")
    try:
        origins = parse_allowed_origins(app_settings.cors_origins)
    except ValueError as exc:
        raise RuntimeError("Production requires explicit CORS_ORIGINS") from exc
    if not origins:
        raise RuntimeError("Production requires explicit CORS_ORIGINS")
    if not any(urlsplit(origin).scheme == "https" for origin in origins):
        raise RuntimeError("Production CORS_ORIGINS must include an HTTPS frontend origin")



def create_app(app_settings: Settings = settings, db_engine: Engine = engine) -> FastAPI:
    flags = FeatureFlags.from_settings(app_settings)
    structured = None
    fmt = str(getattr(app_settings, "log_format", "auto") or "auto").lower()
    if fmt == "json":
        structured = True
    elif fmt in {"text", "readable", "console"}:
        structured = False
    elif not flags.structured_logging:
        structured = False
    configure_logging(structured=structured, level=getattr(app_settings, "log_level", "INFO"))

    is_production = app_settings.app_env.lower() == "production"
    faction_survival_room_manager = FactionSurvivalRoomManager()
    happy_club_realtime_manager = HappyClubRealtimeManager()

    @asynccontextmanager
    async def lifespan(_: FastAPI):
        validate_production_settings(app_settings)
        record_event("database_connecting", status="STARTED")
        if app_settings.app_env.lower() == "test":
            Base.metadata.create_all(bind=db_engine)
        try:
            with db_engine.connect() as connection:
                connection.execute(text("SELECT 1"))
            record_event("database_connected", status="READY")
        except Exception as exc:
            record_exception("database_connection_failed", exc, status="FAILED")
            raise
        try:
            happy_club_realtime_manager._db_session_factory = getattr(app.state, "db_session_factory", None)
        except Exception:
            pass
        tick_task = asyncio.create_task(_run_faction_survival_ticks(faction_survival_room_manager))
        happy_club_cleanup_task = asyncio.create_task(_run_happy_club_cleanup(happy_club_realtime_manager))
        try:
            yield
        finally:
            record_event("shutdown_started", status="STARTED")
            shutdown_timeout = float(getattr(app_settings, "shutdown_timeout_seconds", 10.0) or 10.0)
            errors: list[Exception] = []
            # Stop accepting new background work and signal owned tasks to stop.
            try:
                tick_task.cancel()
            except Exception as exc:  # pragma: no cover - defensive
                errors.append(exc)
                record_exception("shutdown_tick_cancel_failed", exc, status="FAILED")
            try:
                happy_club_cleanup_task.cancel()
            except Exception as exc:  # pragma: no cover - defensive
                errors.append(exc)
                record_exception("shutdown_happy_club_cleanup_cancel_failed", exc, status="FAILED")
            try:
                await asyncio.wait_for(asyncio.shield(happy_club_cleanup_task), timeout=shutdown_timeout)
            except asyncio.CancelledError:
                record_event("shutdown_happy_club_cleanup_cancelled", status="OK")
            except asyncio.TimeoutError:
                record_event("shutdown_happy_club_cleanup_timeout", status="TIMEOUT")
            except Exception as exc:
                record_exception("shutdown_happy_club_cleanup_failed", exc, status="FAILED")
            try:
                await asyncio.wait_for(asyncio.shield(tick_task), timeout=shutdown_timeout)
            except asyncio.CancelledError:
                record_event("shutdown_tick_task_cancelled", status="OK")
            except asyncio.TimeoutError:
                record_event("shutdown_tick_task_timeout", status="TIMEOUT")
                try:
                    tick_task.cancel()
                except Exception:
                    pass
            except Exception as exc:
                errors.append(exc)
                record_exception("shutdown_tick_task_failed", exc, status="FAILED")
            try:
                faction_survival_room_manager.shutdown()
                record_event("shutdown_room_manager", status="OK")
            except Exception as exc:
                errors.append(exc)
                record_exception("shutdown_room_manager_failed", exc, status="FAILED")
            try:
                await asyncio.wait_for(
                    asyncio.shield(happy_club_realtime_manager.shutdown()),
                    timeout=shutdown_timeout,
                )
                record_event("shutdown_happy_club_realtime", status="OK")
            except asyncio.TimeoutError:
                record_event("shutdown_happy_club_realtime_timeout", status="TIMEOUT")
            except Exception as exc:
                errors.append(exc)
                record_exception("shutdown_happy_club_realtime_failed", exc, status="FAILED")
            try:
                dispose_engine()
                record_event("shutdown_database_disposed", status="OK")
            except Exception as exc:
                errors.append(exc)
                record_exception("shutdown_database_dispose_failed", exc, status="FAILED")
            record_event("shutdown_completed", status="FAILED" if errors else "OK")
            # Do not mask original application exceptions; lifespan cleanup errors are logged.

    app = FastAPI(
        title=app_settings.app_name,
        description="DevNexus API - Developer Platform & Gateway",
        version="1.0.1",
        docs_url=None if is_production else "/docs",
        redoc_url=None if is_production else "/redoc",
        openapi_url=None if is_production else "/openapi.json",
        lifespan=lifespan,
    )
    app.state.settings = app_settings
    app.state.feature_flags = flags
    app.state.faction_survival_room_manager = faction_survival_room_manager
    app.state.happy_club_realtime_manager = happy_club_realtime_manager
    auth_session_factory = sessionmaker(bind=db_engine, autoflush=False, expire_on_commit=False)
    app.state.auth_session_factory = auth_session_factory
    app.state.db_session_factory = auth_session_factory
    try:
        happy_club_realtime_manager._db_session_factory = auth_session_factory
    except Exception:
        pass
    app.state.faction_survival_ticket_validator = faction_survival.create_ticket_validator(
        session_factory=auth_session_factory,
    )
    app.state.auth_session_verifier = AdminSessionVerifier(
        app_settings.ai_hub_admin_token_ttl_seconds,
        session_factory=auth_session_factory,
    )
    if app_settings.app_env.lower() != "test":
        app.state.ai_hub_identity_verifier = app.state.auth_session_verifier

    origins_list = parse_allowed_origins(app_settings.cors_origins)
    app.state.cors_origins = origins_list
    record_event("cors_configured", status="READY")

    app.middleware("http")(rate_limit_middleware)

    metrics_enabled = flags.metrics_enabled and bool(getattr(app_settings, "metrics_endpoint_enabled", False))

    @app.middleware("http")
    async def add_security_headers(request: Request, call_next):
        started = time.perf_counter()
        request_id = sanitize_request_id(request.headers.get("X-Request-ID"))
        request.state.request_id = request_id
        route_template = safe_route_template(request)
        record_event(
            "request_started",
            request_id=request_id,
            path=route_template,
            method=request.method,
        )
        if metrics_enabled:
            get_registry().inc_in_progress()
        try:
            content_length = request.headers.get("content-length")
            if content_length and content_length.isdigit() and int(content_length) > app_settings.max_request_body_bytes:
                response = JSONResponse({"detail": "Request body too large"}, status_code=413)
                status_code = 413
                record_event("request_too_large", request_id=request_id, path=route_template, method=request.method, status_code=413)
            else:
                response = await call_next(request)
                status_code = response.status_code
            duration_ms = round((time.perf_counter() - started) * 1000, 2)
            response.headers["X-Request-ID"] = request_id
            response.headers["X-Content-Type-Options"] = "nosniff"
            response.headers["X-Frame-Options"] = "DENY"
            response.headers["Content-Security-Policy"] = "default-src 'self'"
            record_event(
                "request_completed",
                request_id=request_id,
                path=route_template,
                method=request.method,
                status_code=status_code,
                duration_ms=duration_ms,
            )
            if metrics_enabled:
                get_registry().observe_http(method=request.method, route=route_template, status_code=status_code, duration_ms=duration_ms)
            return response
        except Exception as exc:
            duration_ms = round((time.perf_counter() - started) * 1000, 2)
            record_exception(
                "request_failed",
                exc,
                request_id=request_id,
                path=route_template,
                method=request.method,
                duration_ms=duration_ms,
            )
            raise
        finally:
            if metrics_enabled:
                get_registry().dec_in_progress()

    # Compression (framework-provided). Respects Accept-Encoding; excludes very small
    # responses via minimum_size. WebSockets are not HTTP responses; streaming/binary
    # responses remain correct as handled by Starlette's GZipMiddleware.
    if flags.compression_enabled:
        app.add_middleware(GZipMiddleware, minimum_size=int(getattr(app_settings, "compression_minimum_size", 500) or 0))

    app.add_middleware(
        CORSMiddleware,
        allow_origins=origins_list,
        allow_credentials=True,
        allow_methods=["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"],
        allow_headers=["*"],
        expose_headers=["X-API-Version", "X-Request-ID"],
        max_age=600,
    )

    @app.exception_handler(APIError)
    async def api_error_handler(request: Request, exc: APIError) -> JSONResponse:
        request_id = getattr(request.state, "request_id", None)
        record_exception(
            "api_error",
            exc,
            request_id=request_id,
            path=safe_route_template(request),
            method=request.method,
            status_code=exc.status_code,
            error_code=getattr(exc, "error_code", None),
        )
        response = JSONResponse(
            status_code=exc.status_code,
            content=exc.to_dict(),
        )
        if request_id:
            response.headers["X-Request-ID"] = request_id
        return response

    @app.exception_handler(Exception)
    async def unhandled_exception_handler(request: Request, exc: Exception) -> JSONResponse:
        request_id = getattr(request.state, "request_id", None)
        record_exception(
            "unhandled_exception",
            exc,
            request_id=request_id,
            path=safe_route_template(request),
            method=request.method,
            status_code=HTTP_500_INTERNAL_SERVER_ERROR,
        )
        response = JSONResponse(
            status_code=HTTP_500_INTERNAL_SERVER_ERROR,
            content={
                "error": {
                    "code": ERR_INTERNAL_SERVER_ERROR,
                    "message": "An internal server error occurred.",
                    "status_code": HTTP_500_INTERNAL_SERVER_ERROR,
                }
            },
        )
        if request_id:
            response.headers["X-Request-ID"] = request_id
        return response

    app.include_router(versions.router, prefix="/api")
    app.include_router(ai_hub.router, prefix="/api")
    app.include_router(gateway.router)
    app.include_router(love_lab.router, prefix="/api")
    app.include_router(pet_world.router, prefix="/api")
    app.include_router(battle_pets.router, prefix="/api")
    app.include_router(faction_survival.router, prefix="/api")
    app.include_router(happy_club.router, prefix="/api")
    app.include_router(slither_arena.router, prefix="/api")
    app.include_router(auth.router, prefix="/api")
    app.include_router(anima_accounts.auth_router, prefix="/api")
    app.include_router(anima_accounts.accounts_router, prefix="/api")
    app.include_router(anima_accounts.router, prefix="/api")
    app.include_router(agentflow.router, prefix="/api")

    @app.get("/api/health")
    def health_check():
        """Liveness probe: process is alive, no dependency checks."""
        return {"status": "ok", "service": app_settings.app_name}

    @app.get("/api/ready")
    async def readiness_check():
        """Readiness probe (D1): required dependencies/capabilities only.

        /api/health remains liveness-only. Readiness reflects actual capabilities.
        Optional/unconfigured dependencies (Google Drive, email provider) do not fail readiness.
        """
        checks = {}
        overall_ready = True

        # Required capability: database connectivity (also required for shared counter store).
        try:
            with db_engine.connect() as connection:
                connection.execute(text("SELECT 1"))
            checks["database"] = "ok"
            checks["counter_store"] = "ok"
        except Exception:
            checks["database"] = "unavailable"
            checks["counter_store"] = "unavailable"
            overall_ready = False

        # Required in production: migration head matches expected revision.
        if is_production and overall_ready:
            try:
                with db_engine.connect() as connection:
                    version = connection.execute(
                        text("SELECT version_num FROM alembic_version LIMIT 1")
                    ).scalar_one_or_none()
                expected_revision = app_settings.alembic_expected_head
                if version != expected_revision:
                    checks["migrations"] = "behind"
                    checks["counter_store"] = "schema_mismatch"
                    overall_ready = False
                else:
                    checks["migrations"] = "ok"
            except Exception:
                checks["migrations"] = "unavailable"
                checks["counter_store"] = "unknown"
                overall_ready = False

        if overall_ready:
            return {"status": "ready", "service": app_settings.app_name, "checks": checks}
        return JSONResponse(
            {"status": "not_ready", "service": app_settings.app_name, "checks": checks},
            status_code=503,
        )

    if metrics_enabled:
        @app.get("/metrics")
        def metrics_endpoint():
            """Prometheus-compatible metrics. No secrets, no PII, bounded labels only."""
            return PlainTextResponse(get_registry().render_prometheus(), media_type="text/plain; version=0.0.4; charset=utf-8")

    return app


async def _run_faction_survival_ticks(manager: FactionSurvivalRoomManager) -> None:
    loop = asyncio.get_running_loop()
    interval = 1 / 30
    next_tick = loop.time()
    while True:
        next_tick += interval
        await asyncio.sleep(max(0, next_tick - loop.time()))
        try:
            manager.tick()
        except asyncio.CancelledError:
            raise
        except Exception as exc:
            record_exception("faction_survival_tick_failed", exc, status="FAILED")
            raise
        if loop.time() - next_tick >= interval:
            next_tick = loop.time()


async def _run_happy_club_cleanup(realtime_manager: HappyClubRealtimeManager) -> None:
    """Periodically promote hosts after the grace window and reap stale rooms.

    Runs every 5s. Host migration is deterministic (earliest-joined active member
    wins) and stale LOBBY/FINISHED rooms are closed to avoid timer/memory leaks.
    """
    loop = asyncio.get_running_loop()
    interval = 5.0
    next_tick = loop.time()
    while True:
        next_tick += interval
        await asyncio.sleep(max(0, next_tick - loop.time()))
        try:
            happy_club_room_store.cleanup_stale_rooms()
            for room_code in happy_club_room_store.iter_room_codes():
                if happy_club_room_store.migrate_host_if_grace_expired(room_code):
                    await realtime_manager.broadcast_room(room_code)
        except asyncio.CancelledError:
            raise
        except Exception as exc:
            record_exception("happy_club_cleanup_failed", exc, status="FAILED")
        if loop.time() - next_tick >= interval:
            next_tick = loop.time()


app = create_app()
