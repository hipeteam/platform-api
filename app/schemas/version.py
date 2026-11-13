from datetime import datetime, timezone
from typing import Any, Dict, Optional

from packaging.version import InvalidVersion, Version
from pydantic import BaseModel, ConfigDict, Field, field_serializer, field_validator, model_validator


class ChangelogItem(BaseModel):
    model_config = ConfigDict(extra="forbid", from_attributes=True)

    text: str = Field(min_length=1, max_length=10_000)
    level: int = Field(default=0, ge=0, le=10)
    type: Optional[str] = Field(default=None, max_length=50)


class ChangelogGroup(BaseModel):
    items: list[ChangelogItem]
    count: int


TYPE_ORDER = ["Feature", "Added", "Fix", "Fixed", "Changed", "Update", "General"]


def group_changelog(items: list[ChangelogItem]) -> Dict[str, ChangelogGroup]:
    groups: Dict[str, Any] = {}
    for item in items:
        type_val = item.type or "General"
        if type_val not in groups:
            groups[type_val] = {"items": [], "count": 0}
        groups[type_val]["items"].append(item)
        groups[type_val]["count"] += 1

    sorted_groups = dict(sorted(groups.items(), key=lambda x: (
        TYPE_ORDER.index(x[0]) if x[0] in TYPE_ORDER else len(TYPE_ORDER),
        x[0]
    )))
    return {k: ChangelogGroup(**v) for k, v in sorted_groups.items()}


class VersionBase(BaseModel):
    model_config = ConfigDict(extra="forbid")

    product_slug: str = Field(default="backlog2redmine", max_length=100)
    name: str = Field(min_length=1, max_length=100)
    version_number: str = Field(min_length=1, max_length=50)
    description: Optional[str] = Field(default=None, max_length=20_000)
    download_url: Optional[str] = Field(default=None, max_length=500)

    @field_validator("version_number")
    @classmethod
    def validate_version_number(cls, value: str) -> str:
        normalized = value.strip()
        try:
            Version(normalized)
        except InvalidVersion as exc:
            raise ValueError("version_number must be a valid version") from exc
        return normalized


class VersionCreate(VersionBase):
    is_latest: bool = False
    release_date: Optional[datetime] = None
    changelog: Optional[list[ChangelogItem]] = None


class VersionUpdate(BaseModel):
    model_config = ConfigDict(extra="forbid")

    product_slug: Optional[str] = Field(default=None, max_length=100)
    name: Optional[str] = Field(default=None, min_length=1, max_length=100)
    version_number: Optional[str] = Field(default=None, min_length=1, max_length=50)
    description: Optional[str] = Field(default=None, max_length=20_000)
    is_latest: Optional[bool] = None
    changelog: Optional[list[ChangelogItem]] = None
    download_url: Optional[str] = Field(default=None, max_length=500)
    release_date: Optional[datetime] = None

    @field_validator("version_number")
    @classmethod
    def validate_version_number(cls, value: Optional[str]) -> Optional[str]:
        if value is None:
            return None
        return VersionBase.validate_version_number(value)


class VersionResponse(VersionBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    is_latest: bool
    release_date: Optional[datetime] = None
    created_at: Optional[datetime] = None
    updated_at: Optional[datetime] = None
    changelog: list[ChangelogItem] = Field(default_factory=list)
    changelog_grouped: Dict[str, ChangelogGroup] = Field(default_factory=dict)

    @field_serializer("release_date", "created_at", "updated_at", mode="plain")
    def _serialize_datetime(self, value: Optional[datetime]) -> Optional[str]:
        if value is None:
            return None
        if value.tzinfo is None:
            value = value.replace(tzinfo=timezone.utc)
        return value.isoformat()

    @model_validator(mode="before")
    @classmethod
    def extract_changelog_from_db(cls, data):
        if hasattr(data, "changelog_items"):
            data.changelog = [
                ChangelogItem(text=item.text, type=item.type, level=item.level)
                for item in data.changelog_items
            ]
        return data

    @model_validator(mode="after")
    def compute_grouped_changelog(self) -> "VersionResponse":
        if self.changelog:
            self.changelog_grouped = group_changelog(self.changelog)
        return self


class UserVersionReport(BaseModel):
    model_config = ConfigDict(extra="forbid")

    current_version: str = Field(min_length=1, max_length=50)
    product_slug: str = Field(default="backlog2redmine", max_length=100)
    user_id: Optional[str] = Field(default=None, max_length=200)
    extension_id: Optional[str] = Field(default=None, max_length=200)
    browser: Optional[str] = Field(default=None, max_length=100)

    @field_validator("current_version")
    @classmethod
    def validate_current_version(cls, value: str) -> str:
        return VersionBase.validate_version_number(value)


class VersionComparisonResult(BaseModel):
    current_version: str
    latest_version: str
    is_up_to_date: bool
    changes: list[ChangelogItem] = Field(default_factory=list)
    changes_count: int
    changes_grouped: Dict[str, ChangelogGroup] = Field(default_factory=dict)

    @model_validator(mode="after")
    def compute_grouped_changes(self) -> "VersionComparisonResult":
        if self.changes:
            self.changes_grouped = group_changelog(self.changes)
        return self
