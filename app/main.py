from contextlib import asynccontextmanager
from urllib.parse import urlsplit, urlunsplit
from uuid import uuid4

from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from starlette.middleware.trustedhost import TrustedHostMiddleware
from starlette.responses import JSONResponse
from sqlalchemy import text
from sqlalchemy.engine import Engine

from app.config.settings import Settings, settings
from app.database.session import Base, engine
from app.models import version as version_models  # noqa: F401
from app.models import capital_flow_persistence  # noqa: F401
from app.routes import automation_playground, capital_flow, versions
from app.security import rate_limit_middleware

EXPECTED_ALEMBIC_HEAD = "20260919110000"


def mask_database_url(database_url: str) -> str:
    parsed = urlsplit(database_url)
    if not parsed.scheme or not parsed.netloc:
        return database_url

    host = parsed.hostname or ""
    port = f":{parsed.port}" if parsed.port else ""
    username = parsed.username or ""
    auth = f"{username}:***@" if username else ""
    return urlunsplit((parsed.scheme, f"{auth}{host}{port}", parsed.path, "", ""))


def validate_production_settings(app_settings: Settings) -> None:
    """Reject unsafe production defaults before the app starts serving traffic."""
    if app_settings.app_env.lower() != "production":
        return
    if app_settings.capital_flow_read_source != "database":
        raise RuntimeError("Production requires CAPITAL_FLOW_READ_SOURCE=database")
    if app_settings.database_url.startswith(("sqlite:", "sqlite+")):
        raise RuntimeError("Production requires a server database; SQLite is not supported")
    if not app_settings.trusted_hosts or "*" in {host.strip() for host in app_settings.trusted_hosts.split(",") if host.strip()}:
        raise RuntimeError("Production requires explicit TRUSTED_HOSTS")
    if not app_settings.cors_origins or "*" in {origin.strip() for origin in app_settings.cors_origins.split(",") if origin.strip()}:
        raise RuntimeError("Production requires explicit CORS_ORIGINS")


def create_app(app_settings: Settings = settings, db_engine: Engine = engine) -> FastAPI:
    is_production = app_settings.app_env.lower() == "production"

    @asynccontextmanager
    async def lifespan(_: FastAPI):
        validate_production_settings(app_settings)
        print(f"[INFO] Connecting to database: {mask_database_url(app_settings.database_url)}")
        if not is_production:
            Base.metadata.create_all(bind=db_engine)
        try:
            with db_engine.connect() as connection:
                connection.execute(text("SELECT 1"))
            print("[INFO] Database connection established successfully")
        except Exception:
            print(f"[ERROR] DATABASE_URL: {mask_database_url(app_settings.database_url)}")
            raise
        yield

    app = FastAPI(
        title=app_settings.app_name,
        description="Dev Tool Platform API - Version Management",
        version="1.0.0",
        docs_url=None if is_production else "/docs",
        redoc_url=None if is_production else "/redoc",
        openapi_url=None if is_production else "/openapi.json",
        lifespan=lifespan,
    )
    app.state.settings = app_settings

    app.middleware("http")(rate_limit_middleware)

    origins_list = [
        origin.strip()
        for origin in app_settings.cors_origins.split(",")
        if origin.strip()
    ]
    print(f"[INFO] CORS origins: {origins_list}")

    app.add_middleware(
        CORSMiddleware,
        allow_origins=origins_list,
        allow_origin_regex=app_settings.cors_origin_regex,
        allow_credentials=True,
        allow_methods=["GET", "POST", "PUT", "DELETE", "OPTIONS"],
        allow_headers=["Authorization", "Content-Type", "X-Requested-With"],
        expose_headers=["X-API-Version", "X-Request-ID"],
        max_age=600,
    )
    trusted_hosts = [host.strip() for host in app_settings.trusted_hosts.split(",") if host.strip()]
    app.add_middleware(TrustedHostMiddleware, allowed_hosts=trusted_hosts)

    @app.middleware("http")
    async def add_security_headers(request: Request, call_next):
        request_id = request.headers.get("X-Request-ID") or str(uuid4())
        request.state.request_id = request_id
        content_length = request.headers.get("content-length")
        if content_length and content_length.isdigit() and int(content_length) > app_settings.max_request_body_bytes:
            response = JSONResponse({"detail": "Request body too large"}, status_code=413)
            response.headers["X-Request-ID"] = request_id
            return response
        response = await call_next(request)
        response.headers["X-Request-ID"] = request_id
        response.headers["X-Content-Type-Options"] = "nosniff"
        response.headers["X-Frame-Options"] = "DENY"
        response.headers["Content-Security-Policy"] = "default-src 'self'"
        return response

    app.include_router(versions.router, prefix="/api")
    app.include_router(automation_playground.router, prefix="/api")
    app.include_router(capital_flow.router, prefix="/api")

    @app.get("/api/health")
    def health_check():
        return {"status": "ok", "service": app_settings.app_name}

    @app.get("/api/ready")
    def readiness_check():
        with db_engine.connect() as connection:
            connection.execute(text("SELECT 1"))
            if is_production:
                version = connection.execute(text("SELECT version_num FROM alembic_version LIMIT 1")).scalar_one_or_none()
                if version != EXPECTED_ALEMBIC_HEAD:
                    return JSONResponse({"status": "not_ready", "reason": "DATABASE_MIGRATION_REQUIRED", "expected_revision": EXPECTED_ALEMBIC_HEAD, "current_revision": version}, status_code=503)
        return {"status": "ready", "service": app_settings.app_name}

    return app


app = create_app()
