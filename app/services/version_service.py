from datetime import datetime, timezone
from typing import Optional

from packaging import version as packaging_version
from sqlalchemy.orm import Session, selectinload

from app.config.settings import settings
from app.models.version import Version, VersionChangelogItem
from app.schemas.version import (
    ChangelogItem,
    VersionComparisonResult,
    VersionCreate,
    VersionUpdate,
    group_changelog,
)


class VersionService:
    @staticmethod
    def build_download_url(version_number: str) -> str:
        asset_name = settings.github_release_asset_pattern.replace("{version}", version_number)
        return f"https://github.com/{settings.github_org}/{settings.github_repo}/releases/download/v{version_number}/{asset_name}"

    @staticmethod
    def get_versions(db: Session) -> list[Version]:
        versions = db.query(Version).options(selectinload(Version.changelog_items)).all()
        return sorted(versions, key=lambda release: packaging_version.Version(release.version_number), reverse=True)

    @staticmethod
    def get_version(db: Session, version_id: int) -> Optional[Version]:
        return db.query(Version).filter(Version.id == version_id).first()

    @staticmethod
    def get_latest_version(db: Session) -> Optional[Version]:
        version = (
            db.query(Version)
            .filter(Version.is_latest.is_(True))
            .order_by(Version.release_date.desc(), Version.created_at.desc(), Version.id.desc())
            .first()
        )
        if version and not version.download_url:
            version.download_url = VersionService.build_download_url(version.version_number)
        return version

    @staticmethod
    def create_version(db: Session, payload: VersionCreate) -> Version:
        # The public release endpoint only accepts metadata; canonical identity and
        # download location are derived server-side so callers cannot inject links.
        canonical_name = f"Backlog2Redmine v{payload.version_number}"
        canonical_download_url = VersionService.build_download_url(payload.version_number)
        existing_version = db.query(Version).filter(Version.version_number == payload.version_number).first()

        latest = VersionService.get_latest_version(db)
        if payload.is_latest and latest and packaging_version.Version(latest.version_number) > packaging_version.Version(payload.version_number):
            payload = payload.model_copy(update={"is_latest": False})

        if existing_version:
            update_payload = VersionUpdate(**payload.model_dump(exclude_unset=True))
            update_payload.name = canonical_name
            update_payload.download_url = canonical_download_url
            # A CI retry may refresh metadata, but it must not rewrite the
            # original publication date of an already registered release.
            if existing_version.release_date is not None:
                update_payload.release_date = existing_version.release_date
            return VersionService.update_version(db, existing_version, update_payload)

        if payload.is_latest:
            db.query(Version).filter(Version.is_latest.is_(True)).update(
                {Version.is_latest: False}, synchronize_session=False
            )
            db.flush()

        data = payload.model_dump(exclude={"changelog"})
        data["name"] = canonical_name
        data["download_url"] = canonical_download_url
        version = Version(**data)
        db.add(version)
        db.flush()

        if payload.changelog:
            for idx, item in enumerate(payload.changelog):
                db.add(VersionChangelogItem(
                    version_id=version.id,
                    type=item.type,
                    text=item.text,
                    level=item.level,
                    order_index=idx
                ))

        db.commit()
        db.refresh(version)
        return version

    @staticmethod
    def update_version(db: Session, version: Version, payload: VersionUpdate) -> Version:
        update_data = payload.model_dump(exclude_unset=True, exclude={"changelog"})

        if update_data.get("is_latest") and not version.is_latest:
            db.query(Version).filter(
                Version.is_latest.is_(True), Version.id != version.id
            ).update({Version.is_latest: False}, synchronize_session=False)
            db.flush()

        for key, value in update_data.items():
            setattr(version, key, value)

        if payload.changelog is not None:
            # Delete old items and add new ones
            db.query(VersionChangelogItem).filter(VersionChangelogItem.version_id == version.id).delete()
            for idx, item in enumerate(payload.changelog):
                db.add(VersionChangelogItem(
                    version_id=version.id,
                    type=item.type,
                    text=item.text,
                    level=item.level,
                    order_index=idx
                ))

        db.commit()
        db.refresh(version)
        return version

    @staticmethod
    def delete_version(db: Session, version_id: int) -> bool:
        version = db.query(Version).filter(Version.id == version_id).first()
        if not version:
            return False
        was_latest = version.is_latest
        db.delete(version)
        db.flush()
        if was_latest:
            next_latest = (
                db.query(Version)
                .order_by(Version.release_date.desc(), Version.created_at.desc(), Version.id.desc())
                .first()
            )
            if next_latest:
                next_latest.is_latest = True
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

        changes = [
            ChangelogItem(text=item.text, type=item.type, level=item.level)
            for item in latest.changelog_items
        ]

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

        changelog = [
            ChangelogItem(text=item.text, type=item.type, level=item.level)
            for item in version.changelog_items
        ]

        download_url = None
        if version.download_url:
            download_url = version.download_url
        else:
            download_url = VersionService.build_download_url(version.version_number)

        return {
            "version_id": version.id,
            "version_number": version.version_number,
            "name": version.name,
            "download_url": download_url,
            "release_date": version.release_date.isoformat() if version.release_date else None,
            "changelog": changelog,
            "changelog_grouped": group_changelog(changelog),
        }
