from sqlalchemy import Boolean, Column, DateTime, ForeignKey, Index, Integer, String, Text, text
from sqlalchemy.orm import relationship
from sqlalchemy.sql import func

from app.database.base import Base


class Version(Base):
    __tablename__ = "versions"
    __table_args__ = (
        Index(
            "uq_versions_product_single_latest",
            "product_slug",
            "is_latest",
            unique=True,
            postgresql_where=text("is_latest = true"),
            sqlite_where=text("is_latest = 1"),
        ),
        Index(
            "uq_versions_product_version_number",
            "product_slug",
            "version_number",
            unique=True,
        ),
    )

    id = Column(Integer, primary_key=True, index=True)
    product_slug = Column(String(100), nullable=False, default="backlog2redmine", server_default="backlog2redmine", index=True)
    name = Column(String(100), nullable=False, index=True)
    description = Column(Text, nullable=True)
    version_number = Column(String(50), nullable=False, index=True)
    is_latest = Column(Boolean, default=False, index=True)
    release_date = Column(DateTime(timezone=True), nullable=True)
    download_url = Column(String(500), nullable=True)
    created_at = Column(DateTime(timezone=True), server_default=func.now())
    updated_at = Column(DateTime(timezone=True), onupdate=func.now())

    changelog_items = relationship(
        "VersionChangelogItem",
        back_populates="version",
        cascade="all, delete-orphan",
        order_by="VersionChangelogItem.order_index"
    )


class VersionChangelogItem(Base):
    __tablename__ = "version_changelog_items"

    id = Column(Integer, primary_key=True, index=True)
    version_id = Column(Integer, ForeignKey("versions.id", ondelete="CASCADE"), nullable=False, index=True)
    type = Column(String(50), nullable=True, default=None)
    text = Column(Text, nullable=False)
    level = Column(Integer, default=0)
    order_index = Column(Integer, default=0)

    version = relationship("Version", back_populates="changelog_items")
