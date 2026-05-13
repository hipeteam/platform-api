import os
from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from sqlalchemy import text

from app.config.settings import settings
from app.database.session import Base, engine
from app.models.version import Version
from app.routes import versions
from app.security import rate_limit_middleware


def create_app() -> FastAPI:
    app = FastAPI(
        title=settings.app_name,
        description="Dev Tool Platform API - Version Management",
        version="1.0.0",
        docs_url="/docs",
        redoc_url="/redoc",
    )

    # Apply middlewares
    app.middleware("http")(rate_limit_middleware)  # Rate limiting

    # Create database tables and verify DB connection
    try:
        print(f"[INFO] Connecting to database: {settings.database_url[:50]}...")
        Base.metadata.create_all(bind=engine)
        with engine.connect() as connection:
            connection.execute(text("SELECT 1"))
        print("[INFO] Database connection established successfully")
    except Exception as e:
        print(f"[ERROR] Database startup failed: {e}")
        print(f"[ERROR] DATABASE_URL: {settings.database_url}")
        raise

    # Get CORS origins from environment variable
    cors_origins = os.getenv("CORS_ORIGINS", 
        "http://localhost:3000,http://127.0.0.1:3000,chrome-extension://kehffnbinemkckookpkmlkbnlfekmgni")
    origins_list = [origin.strip() for origin in cors_origins.split(",") if origin.strip()]
    print(f"[INFO] CORS origins: {origins_list}")

    # Enhanced CORS security
    app.add_middleware(
        CORSMiddleware,
        allow_origins=origins_list,
        allow_origin_regex=r"https://dev-tool-fegit-.*\.web\.app",
        allow_credentials=True,
        allow_methods=["GET", "POST", "OPTIONS"],
        allow_headers=["Authorization", "Content-Type", "X-Requested-With"],
        expose_headers=["X-API-Version", "X-Request-ID"],
        max_age=600  # 10 minutes preflight cache
    )

    # Additional security middlewares
    @app.middleware("http")
    async def add_security_headers(request: Request, call_next):
        response = await call_next(request)
        response.headers["X-Content-Type-Options"] = "nosniff"
        response.headers["X-Frame-Options"] = "DENY"
        response.headers["Content-Security-Policy"] = "default-src 'self'"
        return response

    app.include_router(versions.router, prefix="/api")

    @app.get("/api/health")
    def health_check():
        return {"status": "ok", "service": settings.app_name}

    return app


app = create_app()
