from typing import Optional

from packaging import version as packaging_version
from sqlalchemy.orm import Session, selectinload

from app.models.version import Version, VersionChangelogItem
from app.schemas.version import (
    ChangelogItem,
    VersionComparisonResult,
    VersionCreate,
    VersionUpdate,
    group_changelog,
)

# Backlog2Redmine release configuration (hardcoded since B2R is a specific product)
B2R_GITHUB_ORG = "conghiep1997"
B2R_GITHUB_REPO = "b2r"
B2R_ASSET_PATTERN = "Backlog2Redmine-v{version}.zip"


def resolve_product(product_slug: Optional[str], name: Optional[str] = None) -> str:
    raw = (product_slug or "").strip().lower()
    if raw in ("b2r", "backlog2redmine"):
        return "backlog2redmine"
    if "table-schema" in raw or (name and "table schema" in name.lower()):
        return "table-schema"
    if raw:
        return raw
    return "backlog2redmine"


PRODUCT_CONFIG = {
    "backlog2redmine": {
        "name_prefix": "Backlog2Redmine",
        "github_org": B2R_GITHUB_ORG,
        "github_repo": B2R_GITHUB_REPO,
        "asset_pattern": B2R_ASSET_PATTERN,
    },
    "table-schema": {
        "name_prefix": "Table Schema",
        "github_org": "conghiep1997",
        "github_repo": "table-schema",
        "asset_pattern": "tableschema-v{version}.zip",
    },
}


class VersionService:
    @staticmethod
    def build_download_url(version_number: str, product_slug: str = "backlog2redmine") -> str:
        slug = resolve_product(product_slug)
        config = PRODUCT_CONFIG.get(slug, {
            "name_prefix": slug.title(),
            "github_org": B2R_GITHUB_ORG,
            "github_repo": slug,
            "asset_pattern": f"{slug}-v{{version}}.zip",
        })
        asset_name = config["asset_pattern"].replace("{version}", version_number)
        return f"https://github.com/{config['github_org']}/{config['github_repo']}/releases/download/v{version_number}/{asset_name}"

    @staticmethod
    def get_versions(
        db: Session,
        product_slug: Optional[str] = None,
        limit: int = 50,
        offset: int = 0,
    ) -> list[Version]:
        query = db.query(Version).options(selectinload(Version.changelog_items))
        if product_slug:
            query = query.filter(Version.product_slug == resolve_product(product_slug))
        versions = query.all()
        sorted_versions = sorted(
            versions,
            key=lambda release: packaging_version.Version(release.version_number),
            reverse=True,
        )
        return sorted_versions[offset : offset + limit]

    @staticmethod
    def get_version(db: Session, version_id: int) -> Optional[Version]:
        return db.query(Version).filter(Version.id == version_id).first()

    @staticmethod
    def get_latest_version(db: Session, product_slug: str = "backlog2redmine") -> Optional[Version]:
        slug = resolve_product(product_slug)
        version = (
            db.query(Version)
            .filter(Version.product_slug == slug, Version.is_latest.is_(True))
            .order_by(Version.release_date.desc(), Version.created_at.desc(), Version.id.desc())
            .first()
        )
        if version and not version.download_url:
            version.download_url = VersionService.build_download_url(version.version_number, slug)
        return version

    @staticmethod
    def create_version(db: Session, payload: VersionCreate) -> Version:
        product_slug = resolve_product(payload.product_slug, payload.name)
        config = PRODUCT_CONFIG.get(product_slug, {
            "name_prefix": product_slug.title(),
        })
        canonical_name = f"{config['name_prefix']} v{payload.version_number}"
        canonical_download_url = VersionService.build_download_url(payload.version_number, product_slug)

        existing_version = (
            db.query(Version)
            .filter(Version.product_slug == product_slug, Version.version_number == payload.version_number)
            .first()
        )

        latest = VersionService.get_latest_version(db, product_slug=product_slug)
        if payload.is_latest and latest and packaging_version.Version(latest.version_number) > packaging_version.Version(payload.version_number):
            payload = payload.model_copy(update={"is_latest": False})

        if existing_version:
            update_payload = VersionUpdate(**payload.model_dump(exclude_unset=True))
            update_payload.product_slug = product_slug
            update_payload.name = canonical_name
            update_payload.download_url = canonical_download_url
            if existing_version.release_date is not None:
                update_payload.release_date = existing_version.release_date
            return VersionService.update_version(db, existing_version, update_payload)

        if payload.is_latest:
            db.query(Version).filter(
                Version.product_slug == product_slug,
                Version.is_latest.is_(True)
            ).update({Version.is_latest: False}, synchronize_session=False)
            db.flush()

        data = payload.model_dump(exclude={"changelog"})
        data["product_slug"] = product_slug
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
                Version.product_slug == version.product_slug,
                Version.is_latest.is_(True),
                Version.id != version.id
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
        product_slug = version.product_slug
        db.delete(version)
        db.flush()
        if was_latest:
            next_latest = (
                db.query(Version)
                .filter(Version.product_slug == product_slug)
                .order_by(Version.release_date.desc(), Version.created_at.desc(), Version.id.desc())
                .first()
            )
            if next_latest:
                next_latest.is_latest = True
        db.commit()
        return True

    @staticmethod
    def compare_with_latest(db: Session, current_version_str: str, product_slug: str = "backlog2redmine") -> VersionComparisonResult:
        slug = resolve_product(product_slug)
        latest = VersionService.get_latest_version(db, product_slug=slug)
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
            download_url = VersionService.build_download_url(version.version_number, version.product_slug)

        return {
            "version_id": version.id,
            "product_slug": version.product_slug,
            "version_number": version.version_number,
            "name": version.name,
            "download_url": download_url,
            "release_date": version.release_date.replace(tzinfo=timezone.utc).isoformat() if version.release_date and version.release_date.tzinfo is None else (version.release_date.isoformat() if version.release_date else None),
            "changelog": changelog,
            "changelog_grouped": group_changelog(changelog),
        }
