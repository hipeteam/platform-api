from sqlalchemy import Boolean, Column, DateTime, Integer, JSON, String, Text
from sqlalchemy.sql import func

from app.database.base import Base


class Version(Base):
    __tablename__ = "versions"

    id = Column(Integer, primary_key=True, index=True)
    name = Column(String(100), nullable=False, index=True)
    description = Column(Text, nullable=True)
    version_number = Column(String(50), nullable=False, unique=True, index=True)
    is_active = Column(Boolean, default=True)
    is_latest = Column(Boolean, default=False, index=True)
    release_date = Column(DateTime(timezone=True), nullable=True)
    changelog = Column(JSON, nullable=True, default=list)
    google_drive_file_id = Column(String(100), nullable=True, index=True)
    download_url_override = Column(String(500), nullable=True)
    file_size = Column(String(20), nullable=True)
    checksum = Column(String(100), nullable=True)
    created_at = Column(DateTime(timezone=True), server_default=func.now())
    updated_at = Column(DateTime(timezone=True), onupdate=func.now())
