from datetime import datetime
from typing import Any, Dict, Optional

from pydantic import BaseModel, model_validator


class ChangelogItem(BaseModel):
    text: str
    level: int = 0
    type: Optional[str] = None

    class Config:
        from_attributes = True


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
    name: str
    version_number: str
    description: Optional[str] = None
    download_url: Optional[str] = None


class VersionCreate(VersionBase):
    is_latest: Optional[bool] = False
    release_date: Optional[datetime] = None
    changelog: Optional[list[ChangelogItem]] = None


class VersionUpdate(BaseModel):
    name: Optional[str] = None
    version_number: Optional[str] = None
    description: Optional[str] = None
    is_latest: Optional[bool] = None
    changelog: Optional[list[ChangelogItem]] = None
    download_url: Optional[str] = None
    release_date: Optional[datetime] = None


class VersionResponse(VersionBase):
    id: int
    is_latest: bool
    release_date: Optional[datetime] = None
    created_at: Optional[datetime] = None
    updated_at: Optional[datetime] = None
    changelog: list[ChangelogItem] = []
    changelog_grouped: Dict[str, ChangelogGroup] = {}

    @model_validator(mode="before")
    @classmethod
    def extract_changelog_from_db(cls, data):
        if hasattr(data, "changelog_items"):
            items = [
                ChangelogItem(
                    text=item.text,
                    type=item.type,
                    level=item.level
                )
                for item in data.changelog_items
            ]
            data.changelog = items
        return data

    @model_validator(mode="after")
    def compute_grouped_changelog(self) -> "VersionResponse":
        if self.changelog:
            self.changelog_grouped = group_changelog(self.changelog)
        return self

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
    changes: list[ChangelogItem] = []
    changes_count: int
    changes_grouped: Dict[str, ChangelogGroup] = {}

    @model_validator(mode="after")
    def compute_grouped_changes(self) -> "VersionComparisonResult":
        if self.changes:
            self.changes_grouped = group_changelog(self.changes)
        return self
