from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware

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

    # Create database tables
    Base.metadata.create_all(bind=engine)

    app.add_middleware(
        CORSMiddleware,
        allow_origins=["http://localhost:3000", "https://dev-tool-platform.vercel.app"],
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
