import asyncio
from contextlib import asynccontextmanager
from urllib.parse import urlsplit, urlunsplit

from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from starlette.responses import JSONResponse
from sqlalchemy import text
from sqlalchemy.engine import Engine
from sqlalchemy.orm import sessionmaker

from app.config.cors import parse_allowed_origins
from app.config.settings import Settings, settings
from app.database.session import Base, engine, dispose_engine
from app.errors import APIError, ERR_INTERNAL_SERVER_ERROR, HTTP_500_INTERNAL_SERVER_ERROR
from app.models import version as version_models  # noqa: F401
from app.models import ai_hub as ai_hub_models  # noqa: F401
from app.models import capital_flow_persistence as capital_flow_models  # noqa: F401
from app.models import love_pet as love_pet_models  # noqa: F401
from app.models import battle_pet as battle_pet_models  # noqa: F401
from app.models import slither_arena as slither_arena_models  # noqa: F401
from app.models import anima_account as anima_account_models  # noqa: F401
from app.models import system_user as system_user_models  # noqa: F401
from app.routes import (
    ai_hub,
    anima_accounts,
    battle_pets,
    capital_flow,
    faction_survival,
    gateway,
    love_lab,
    pet_world,
    realtime_ops,
    slither_arena,
    versions,
)
from app.security import rate_limit_middleware, sanitize_request_id
from app.observability import configure_logging, record_event
from app.services.ai_hub.security import AdminSessionVerifier
from app.services.faction_survival.room_manager import FactionSurvivalRoomManager
from app.services.realtime_scheduler import RealtimeScheduler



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

    if app_settings.capital_flow_read_source != "database":
        raise RuntimeError("Production requires CAPITAL_FLOW_READ_SOURCE=database")
    if app_settings.database_url.startswith(("sqlite:", "sqlite+")):
        raise RuntimeError("Production requires a server database; SQLite is not supported")
    try:
        origins = parse_allowed_origins(app_settings.cors_origins)
    except ValueError as exc:
        raise RuntimeError("Production requires explicit CORS_ORIGINS") from exc
    if not origins:
        raise RuntimeError("Production requires explicit CORS_ORIGINS")
    if not any(urlsplit(origin).scheme == "https" for origin in origins):
        raise RuntimeError("Production CORS_ORIGINS must include an HTTPS frontend origin")
    if (
        not app_settings.faction_survival_ticket_secret
        or len(app_settings.faction_survival_ticket_secret) < 32
        or "placeholder" in app_settings.faction_survival_ticket_secret.lower()
    ):
        raise RuntimeError("Production requires FACTION_SURVIVAL_TICKET_SECRET with at least 32 characters")


def create_app(app_settings: Settings = settings, db_engine: Engine = engine) -> FastAPI:
    configure_logging()
    is_production = app_settings.app_env.lower() == "production"
    faction_survival_room_manager = FactionSurvivalRoomManager()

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
        except Exception:
            record_event("database_connection_failed", status="FAILED")
            raise
        tick_task = asyncio.create_task(_run_faction_survival_ticks(faction_survival_room_manager))
        try:
            yield
        finally:
            tick_task.cancel()
            try:
                await tick_task
            except asyncio.CancelledError:
                pass
            faction_survival_room_manager.shutdown()
            dispose_engine()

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
    app.state.faction_survival_room_manager = faction_survival_room_manager
    app.state.realtime_scheduler = RealtimeScheduler(app_settings)
    auth_session_factory = sessionmaker(bind=db_engine, autoflush=False, expire_on_commit=False)
    app.state.auth_session_factory = auth_session_factory
    app.state.faction_survival_ticket_validator = faction_survival.create_ticket_validator(
        app_settings.faction_survival_ticket_secret,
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

    @app.middleware("http")
    async def add_security_headers(request: Request, call_next):
        request_id = sanitize_request_id(request.headers.get("X-Request-ID"))
        request.state.request_id = request_id
        record_event("request_started", request_id=request_id, path=request.url.path, method=request.method)
        content_length = request.headers.get("content-length")
        if content_length and content_length.isdigit() and int(content_length) > app_settings.max_request_body_bytes:
            response = JSONResponse({"detail": "Request body too large"}, status_code=413)
            response.headers["X-Request-ID"] = request_id
            record_event("request_too_large", request_id=request_id, status="REJECTED")
            return response
        response = await call_next(request)
        response.headers["X-Request-ID"] = request_id
        response.headers["X-Content-Type-Options"] = "nosniff"
        response.headers["X-Frame-Options"] = "DENY"
        response.headers["Content-Security-Policy"] = "default-src 'self'"
        record_event("request_completed", request_id=request_id, status_code=response.status_code)
        return response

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
    app.include_router(capital_flow.router, prefix="/api")
    app.include_router(ai_hub.router, prefix="/api")
    app.include_router(gateway.router)
    app.include_router(love_lab.router, prefix="/api")
    app.include_router(pet_world.router, prefix="/api")
    app.include_router(battle_pets.router, prefix="/api")
    app.include_router(faction_survival.router, prefix="/api")
    app.include_router(realtime_ops.router)
    app.include_router(slither_arena.router, prefix="/api")
    app.include_router(anima_accounts.auth_router, prefix="/api")
    app.include_router(anima_accounts.accounts_router, prefix="/api")
    app.include_router(anima_accounts.router, prefix="/api")

    @app.get("/api/health")
    def health_check():
        """Liveness probe: process is alive, no dependency checks."""
        return {"status": "ok", "service": app_settings.app_name}

    @app.get("/api/ready")
    def readiness_check():
        """Readiness probe: required dependencies are available.

        Only checks dependencies required for service operation.
        Optional/unconfigured dependencies (Redis, Google Drive, email provider)
        are not reported as failures.
        """
        checks = {}
        overall_ready = True

        # Required: database connectivity
        try:
            with db_engine.connect() as connection:
                connection.execute(text("SELECT 1"))
            checks["database"] = "ok"
        except Exception:
            checks["database"] = "unavailable"
            overall_ready = False

        # Required in production: migration head matches expected revision
        if is_production and overall_ready:
            try:
                with db_engine.connect() as connection:
                    version = connection.execute(
                        text("SELECT version_num FROM alembic_version LIMIT 1")
                    ).scalar_one_or_none()
                expected_revision = app_settings.alembic_expected_head
                if version != expected_revision:
                    checks["migrations"] = "behind"
                    overall_ready = False
                else:
                    checks["migrations"] = "ok"
            except Exception:
                checks["migrations"] = "unavailable"
                overall_ready = False

        # Optional/unconfigured dependencies are NOT reported as failures:
        # Redis (H2/H3 blocked — not configured), Google Drive (optional),
        # email provider (optional — SMTP credentials may be absent).

        if overall_ready:
            return {"status": "ready", "service": app_settings.app_name, "checks": checks}
        return JSONResponse(
            {"status": "not_ready", "service": app_settings.app_name, "checks": checks},
            status_code=503,
        )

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
        except Exception:
            record_event("faction_survival_tick_failed", status="FAILED")
            raise
        if loop.time() - next_tick >= interval:
            next_tick = loop.time()


app = create_app()
