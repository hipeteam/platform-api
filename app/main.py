import os
from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware
from sqlalchemy import text

from app.config.settings import settings
from app.database.session import Base, engine
from app.models.version import Version
from app.routes import versions


def create_app() -> FastAPI:
    app = FastAPI(
        title=settings.app_name,
        description="Dev Tool Platform API - Version Management",
        version="1.0.0",
        docs_url="/docs",
        redoc_url="/redoc",
    )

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
    cors_origins = os.getenv("CORS_ORIGINS", "http://localhost:3000,http://127.0.0.1:3000")
    origins_list = [origin.strip() for origin in cors_origins.split(",") if origin.strip()]
    print(f"[INFO] CORS origins: {origins_list}")

    app.add_middleware(
        CORSMiddleware,
        allow_origins=origins_list,
        allow_credentials=True,
        allow_methods=["*"],
        allow_headers=["*"],
    )

    app.include_router(versions.router, prefix="/api")

    @app.get("/api/health")
    def health_check():
        return {"status": "ok", "service": settings.app_name}

    return app


app = create_app()
