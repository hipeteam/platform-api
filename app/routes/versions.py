from typing import Optional

from fastapi import APIRouter, Depends, HTTPException, Query, status
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.schemas.version import (
    VersionComparisonResult,
    VersionCreate,
    VersionResponse,
    UserVersionReport,
)
from app.services.version_service import VersionService

router = APIRouter(prefix="/versions", tags=["versions"])


@router.get("", response_model=list[VersionResponse])
def list_versions(
    product: Optional[str] = None,
    db: Session = Depends(get_db),
    limit: int = Query(default=50, ge=1, le=200),
    offset: int = Query(default=0, ge=0),
):
    return VersionService.get_versions(db, product_slug=product, limit=limit, offset=offset)


@router.get("/latest", response_model=VersionResponse)
def get_latest_version(product: Optional[str] = "backlog2redmine", db: Session = Depends(get_db)):
    version = VersionService.get_latest_version(db, product_slug=product or "backlog2redmine")
    if not version:
        raise HTTPException(status_code=404, detail="No latest version found")
    return version


@router.get("/{version_id}", response_model=VersionResponse)
def get_version(version_id: int, db: Session = Depends(get_db)):
    try:
        version = VersionService.get_version(db, version_id)
    except (SQLAlchemyError, OverflowError):
        raise HTTPException(status_code=404, detail="Version not found")
    if not version:
        raise HTTPException(status_code=404, detail="Version not found")
    return version


@router.get("/{version_id}/download")
def get_download_info(version_id: int, db: Session = Depends(get_db)):
    try:
        return VersionService.get_download_info(db, version_id)
    except ValueError as e:
        raise HTTPException(status_code=404, detail=str(e))
    except (SQLAlchemyError, OverflowError):
        raise HTTPException(status_code=404, detail="Version not found")


@router.post(
    "",
    response_model=VersionResponse,
    status_code=status.HTTP_201_CREATED,
)
def create_version(payload: VersionCreate, db: Session = Depends(get_db)):
    return VersionService.create_version(db, payload)


@router.post("/compare", response_model=VersionComparisonResult)
def compare_version(report: UserVersionReport, db: Session = Depends(get_db)):
    return VersionService.compare_with_latest(
        db, report.current_version, product_slug=report.product_slug
    )
