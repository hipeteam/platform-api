from datetime import datetime
from typing import Optional

from pydantic import BaseModel


class VersionBase(BaseModel):
    name: str
    version_number: str
    description: Optional[str] = None
    changelog: Optional[list[str]] = None
    download_url_override: Optional[str] = None
    github_release_tag: Optional[str] = None
    file_size: Optional[str] = None
    checksum: Optional[str] = None


class VersionCreate(VersionBase):
    is_latest: Optional[bool] = False
    release_date: Optional[datetime] = None


class VersionUpdate(BaseModel):
    name: Optional[str] = None
    version_number: Optional[str] = None
    description: Optional[str] = None
    is_latest: Optional[bool] = None
    changelog: Optional[list[str]] = None
    download_url_override: Optional[str] = None
    github_release_tag: Optional[str] = None
    file_size: Optional[str] = None
    checksum: Optional[str] = None
    release_date: Optional[datetime] = None
    download_url: Optional[str] = None


class VersionResponse(VersionBase):
    id: int
    is_latest: bool
    release_date: Optional[datetime] = None
    created_at: Optional[datetime] = None
    updated_at: Optional[datetime] = None
    download_url: Optional[str] = None

    class Config:
        from_attributes = True


class UserVersionReport(BaseModel):
    current_version: str
    user_id: Optional[str] = None
    extension_id: Optional[str] = None
    browser: Optional[str] = None


class VersionComparisonResult(BaseModel):
    current_version: str
    latest_version: str
    is_up_to_date: bool
    changes: list[str]
    changes_count: int
