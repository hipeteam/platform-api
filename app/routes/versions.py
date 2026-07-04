from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.security import require_admin_api_key
from app.schemas.version import (
    VersionComparisonResult,
    VersionCreate,
    VersionResponse,
    VersionUpdate,
    UserVersionReport,
)
from app.services.version_service import VersionService

router = APIRouter(prefix="/versions", tags=["versions"])


@router.get("", response_model=list[VersionResponse])
def list_versions(db: Session = Depends(get_db)):
    return VersionService.get_versions(db)


@router.get("/latest", response_model=VersionResponse)
def get_latest_version(db: Session = Depends(get_db)):
    version = VersionService.get_latest_version(db)
    if not version:
        raise HTTPException(status_code=404, detail="No latest version found")
    return version


@router.get("/{version_id}", response_model=VersionResponse)
def get_version(version_id: int, db: Session = Depends(get_db)):
    version = VersionService.get_version(db, version_id)
    if not version:
        raise HTTPException(status_code=404, detail="Version not found")
    return version


@router.get("/{version_id}/download")
def get_download_info(version_id: int, db: Session = Depends(get_db)):
    try:
        return VersionService.get_download_info(db, version_id)
    except ValueError as e:
        raise HTTPException(status_code=404, detail=str(e))


@router.post(
    "",
    response_model=VersionResponse,
    status_code=status.HTTP_201_CREATED,
    dependencies=[Depends(require_admin_api_key)],
)
def create_version(payload: VersionCreate, db: Session = Depends(get_db)):
    return VersionService.create_version(db, payload)


@router.put(
    "/{version_id}",
    response_model=VersionResponse,
    dependencies=[Depends(require_admin_api_key)],
)
def update_version(version_id: int, payload: VersionUpdate, db: Session = Depends(get_db)):
    version = VersionService.get_version(db, version_id)
    if not version:
        raise HTTPException(status_code=404, detail="Version not found")
    return VersionService.update_version(db, version, payload)


@router.delete(
    "/{version_id}",
    status_code=status.HTTP_204_NO_CONTENT,
    dependencies=[Depends(require_admin_api_key)],
)
def delete_version(version_id: int, db: Session = Depends(get_db)):
    success = VersionService.delete_version(db, version_id)
    if not success:
        raise HTTPException(status_code=404, detail="Version not found")
    return None


@router.post("/compare", response_model=VersionComparisonResult)
def compare_version(report: UserVersionReport, db: Session = Depends(get_db)):
    return VersionService.compare_with_latest(db, report.current_version)
