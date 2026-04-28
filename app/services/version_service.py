from datetime import datetime, timezone
from typing import Optional

from packaging import version as packaging_version
from sqlalchemy.orm import Session

from app.config.settings import settings
from app.models.version import Version
from app.schemas.version import (
    VersionComparisonResult,
    VersionCreate,
    VersionUpdate,
)


class VersionService:
    @staticmethod
    def get_versions(db: Session) -> list[Version]:
        return db.query(Version).order_by(Version.created_at.desc()).all()

    @staticmethod
    def get_version(db: Session, version_id: int) -> Optional[Version]:
        return db.query(Version).filter(Version.id == version_id).first()

    @staticmethod
    def get_latest_version(db: Session) -> Optional[Version]:
        version = db.query(Version).filter(Version.is_latest == True).first()
        if version:
            download_url = None
            if version.download_url_override:
                download_url = version.download_url_override
            elif version.github_release_tag:
                asset_name = settings.github_release_asset_pattern.replace("{version}", version.version_number)
                download_url = f"https://github.com/{settings.github_org}/{settings.github_repo}/releases/download/{version.github_release_tag}/{asset_name}"
            else:
                asset_name = settings.github_release_asset_pattern.replace("{version}", version.version_number)
                download_url = f"https://github.com/{settings.github_org}/{settings.github_repo}/releases/download/v{version.version_number}/{asset_name}"
            version.download_url = download_url
        return version

    @staticmethod
    def create_version(db: Session, payload: VersionCreate) -> Version:
        if payload.is_latest:
            existing = db.query(Version).filter(Version.is_latest == True).first()
            if existing:
                existing.is_latest = False
                db.add(existing)

        version = Version(**payload.model_dump())
        db.add(version)
        db.commit()
        db.refresh(version)
        return version

    @staticmethod
    def update_version(db: Session, version: Version, payload: VersionUpdate) -> Version:
        update_data = payload.model_dump(exclude_unset=True)

        if update_data.get("is_latest") and not version.is_latest:
            existing = db.query(Version).filter(Version.is_latest == True).first()
            if existing and existing.id != version.id:
                existing.is_latest = False
                db.add(existing)

        for key, value in update_data.items():
            setattr(version, key, value)

        db.commit()
        db.refresh(version)
        return version

    @staticmethod
    def delete_version(db: Session, version_id: int) -> bool:
        version = db.query(Version).filter(Version.id == version_id).first()
        if not version:
            return False
        db.delete(version)
        db.commit()
        return True

    @staticmethod
    def compare_with_latest(db: Session, current_version_str: str) -> VersionComparisonResult:
        latest = VersionService.get_latest_version(db)
        if not latest:
            return VersionComparisonResult(
                current_version=current_version_str,
                latest_version="0.0.0",
                is_up_to_date=False,
                changes=[],
                changes_count=0,
            )

        try:
            current_ver = packaging_version.parse(current_version_str)
            latest_ver = packaging_version.parse(latest.version_number)
            is_up_to_date = current_ver >= latest_ver
        except Exception:
            is_up_to_date = current_version_str == latest.version_number

        changes = latest.changelog or []

        return VersionComparisonResult(
            current_version=current_version_str,
            latest_version=latest.version_number,
            is_up_to_date=is_up_to_date,
            changes=changes,
            changes_count=len(changes),
        )

    @staticmethod
    def get_download_info(db: Session, version_id: int) -> dict:
        version = db.query(Version).filter(Version.id == version_id).first()
        if not version:
            raise ValueError("Version not found")

        download_url = None
        if version.download_url_override:
            download_url = version.download_url_override
        elif version.github_release_tag:
            asset_name = settings.github_release_asset_pattern.replace("{version}", version.version_number)
            download_url = f"https://github.com/{settings.github_org}/{settings.github_repo}/releases/download/{version.github_release_tag}/{asset_name}"
        else:
            asset_name = settings.github_release_asset_pattern.replace("{version}", version.version_number)
            download_url = f"https://github.com/{settings.github_org}/{settings.github_repo}/releases/download/v{version.version_number}/{asset_name}"

        return {
            "version_id": version.id,
            "version_number": version.version_number,
            "name": version.name,
            "download_url": download_url,
            "checksum": version.checksum or "sha256:placeholder",
            "release_date": version.release_date.isoformat() if version.release_date else None,
            "changelog": version.changelog or [],
            "file_size": version.file_size or "Unknown",
            "google_drive_file_id": version.google_drive_file_id,
        }
