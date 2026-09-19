"""Persistent provenance model for Capital Flow Radar.

The model deliberately stores native observations and their normalized/derived
counterpart separately, while retaining every vintage instead of overwriting it.
"""
from sqlalchemy import Boolean, Column, DateTime, ForeignKey, Index, Integer, JSON, Numeric, String, Text, UniqueConstraint
from sqlalchemy.dialects.postgresql import JSONB
from sqlalchemy.orm import relationship
from sqlalchemy.sql import func

from app.database.base import Base

JSON_TYPE = JSON().with_variant(JSONB(), "postgresql")


class DataSource(Base):
    __tablename__ = "data_sources"
    id = Column(Integer, primary_key=True)
    key = Column(String(120), nullable=False, unique=True, index=True)
    name = Column(String(255), nullable=False)
    authority_level = Column(String(40), nullable=False, default="official")
    base_url = Column(String(1000), nullable=False)
    attribution = Column(Text)
    license_class = Column(String(80), nullable=False, default="public")
    metadata_json = Column(JSON_TYPE)
    created_at = Column(DateTime(timezone=True), server_default=func.now(), nullable=False)


class Dataset(Base):
    __tablename__ = "datasets"
    id = Column(Integer, primary_key=True)
    source_id = Column(Integer, ForeignKey("data_sources.id", ondelete="RESTRICT"), nullable=False, index=True)
    key = Column(String(180), nullable=False)
    name = Column(String(255), nullable=False)
    methodology = Column(Text)
    frequency = Column(String(30))
    metadata_json = Column(JSON_TYPE)
    __table_args__ = (UniqueConstraint("source_id", "key", name="uq_datasets_source_key"),)


class Series(Base):
    __tablename__ = "series"
    id = Column(Integer, primary_key=True)
    dataset_id = Column(Integer, ForeignKey("datasets.id", ondelete="RESTRICT"), nullable=False, index=True)
    series_key = Column(String(255), nullable=False)
    concept_key = Column(String(120), nullable=False, index=True)
    country = Column(String(3))
    counterparty_country = Column(String(3))
    instrument = Column(String(120))
    direction = Column(String(40))
    frequency = Column(String(30))
    native_unit = Column(String(80))
    native_currency = Column(String(12))
    method_version = Column(String(100))
    __table_args__ = (UniqueConstraint("dataset_id", "series_key", name="uq_series_dataset_key"),)


class RawArtifact(Base):
    __tablename__ = "raw_artifacts"
    id = Column(Integer, primary_key=True)
    ingestion_run_id = Column(Integer, ForeignKey("ingestion_runs.id", ondelete="RESTRICT"), index=True)
    sha256 = Column(String(64), nullable=False, unique=True, index=True)
    mime_type = Column(String(150), nullable=False)
    source_url = Column(String(2000), nullable=False)
    storage_uri = Column(String(2000))
    retrieved_at = Column(DateTime(timezone=True), nullable=False)
    parser_version = Column(String(100), nullable=False)
    access_classification = Column(String(40), nullable=False, default="internal")
    byte_size = Column(Integer)


class Observation(Base):
    __tablename__ = "observations"
    id = Column(Integer, primary_key=True)
    source_id = Column(Integer, ForeignKey("data_sources.id", ondelete="RESTRICT"), nullable=False, index=True)
    dataset_id = Column(Integer, ForeignKey("datasets.id", ondelete="RESTRICT"), nullable=False, index=True)
    series_id = Column(Integer, ForeignKey("series.id", ondelete="RESTRICT"), nullable=False, index=True)
    raw_artifact_id = Column(Integer, ForeignKey("raw_artifacts.id", ondelete="RESTRICT"), index=True)
    concept_key = Column(String(120), nullable=False, index=True)
    country = Column(String(3)); counterparty_country = Column(String(3)); instrument = Column(String(120)); direction = Column(String(40)); frequency = Column(String(30))
    native_unit = Column(String(80), nullable=False); native_currency = Column(String(12)); native_value = Column(Numeric(30, 10), nullable=False)
    normalized_unit = Column(String(80)); normalized_currency = Column(String(12)); normalized_value = Column(Numeric(30, 10))
    observation_period_start = Column(DateTime(timezone=True), nullable=False); observation_period_end = Column(DateTime(timezone=True), nullable=False)
    release_at = Column(DateTime(timezone=True)); retrieved_at = Column(DateTime(timezone=True), nullable=False)
    vintage = Column(String(80)); revision_number = Column(Integer, nullable=False, default=0); is_preliminary = Column(Boolean, nullable=False, default=False)
    method_version = Column(String(100), nullable=False); quality_status = Column(String(40), nullable=False, default="unreviewed"); source_url = Column(String(2000), nullable=False)
    __table_args__ = (UniqueConstraint("series_id", "observation_period_start", "observation_period_end", "vintage", "revision_number", name="uq_observation_vintage"), Index("ix_observation_period", "observation_period_start", "observation_period_end"))


class ObservationVersion(Base):
    __tablename__ = "observation_versions"
    id = Column(Integer, primary_key=True)
    observation_id = Column(Integer, ForeignKey("observations.id", ondelete="RESTRICT"), nullable=False, index=True)
    raw_artifact_id = Column(Integer, ForeignKey("raw_artifacts.id", ondelete="RESTRICT"), index=True)
    revision_number = Column(Integer, nullable=False)
    observed_at = Column(DateTime(timezone=True), nullable=False)
    change_reason = Column(Text)
    payload_json = Column(JSON_TYPE, nullable=False)
    __table_args__ = (UniqueConstraint("observation_id", "revision_number", name="uq_observation_revision"),)


class IngestionRun(Base):
    __tablename__ = "ingestion_runs"
    id = Column(Integer, primary_key=True)
    run_id = Column(String(80), nullable=False, unique=True, index=True)
    source_key = Column(String(120), nullable=False, index=True)
    status = Column(String(30), nullable=False, default="started")
    request_id = Column(String(80)); dry_run = Column(Boolean, nullable=False, default=False)
    started_at = Column(DateTime(timezone=True), nullable=False); completed_at = Column(DateTime(timezone=True))
    warning_count = Column(Integer, nullable=False, default=0); error_message = Column(Text)


class IngestionError(Base):
    __tablename__ = "ingestion_errors"
    id = Column(Integer, primary_key=True)
    ingestion_run_id = Column(Integer, ForeignKey("ingestion_runs.id", ondelete="CASCADE"), nullable=False, index=True)
    category = Column(String(80), nullable=False)
    message = Column(Text, nullable=False)
    source_reference = Column(String(1000))
    created_at = Column(DateTime(timezone=True), server_default=func.now(), nullable=False)


class ReleaseCalendar(Base):
    __tablename__ = "release_calendars"
    id = Column(Integer, primary_key=True)
    dataset_id = Column(Integer, ForeignKey("datasets.id", ondelete="CASCADE"), nullable=False)
    expected_release_at = Column(DateTime(timezone=True), nullable=False)
    status = Column(String(30), nullable=False, default="expected")
    __table_args__ = (UniqueConstraint("dataset_id", "expected_release_at", name="uq_release_calendar"),)


class Entity(Base):
    __tablename__ = "entities"
    id = Column(Integer, primary_key=True); entity_key = Column(String(180), nullable=False, unique=True); entity_type = Column(String(50), nullable=False); name = Column(String(255), nullable=False); metadata_json = Column(JSON_TYPE)


class Relationship(Base):
    __tablename__ = "relationships"
    id = Column(Integer, primary_key=True); from_entity_id = Column(Integer, ForeignKey("entities.id", ondelete="RESTRICT"), nullable=False); to_entity_id = Column(Integer, ForeignKey("entities.id", ondelete="RESTRICT"), nullable=False); relationship_type = Column(String(80), nullable=False); evidence_id = Column(Integer)
    __table_args__ = (UniqueConstraint("from_entity_id", "to_entity_id", "relationship_type", name="uq_relationship"),)


class EvidenceDocument(Base):
    __tablename__ = "evidence_documents"
    id = Column(Integer, primary_key=True); source_id = Column(Integer, ForeignKey("data_sources.id", ondelete="RESTRICT"), nullable=False); raw_artifact_id = Column(Integer, ForeignKey("raw_artifacts.id", ondelete="RESTRICT")); title = Column(String(500), nullable=False); source_url = Column(String(2000), nullable=False); published_at = Column(DateTime(timezone=True)); retrieved_at = Column(DateTime(timezone=True), nullable=False); content_hash = Column(String(64), nullable=False, index=True); method_version = Column(String(100)); text_content = Column(Text)


class Claim(Base):
    __tablename__ = "claims"
    id = Column(Integer, primary_key=True); claim_key = Column(String(180), nullable=False, unique=True); claim_text = Column(Text, nullable=False); claim_type = Column(String(50), nullable=False); evidence_state = Column(String(30), nullable=False); confidence = Column(Numeric(5, 4)); limitations = Column(Text)


class ClaimEvidence(Base):
    __tablename__ = "claim_evidence"
    claim_id = Column(Integer, ForeignKey("claims.id", ondelete="CASCADE"), primary_key=True); evidence_document_id = Column(Integer, ForeignKey("evidence_documents.id", ondelete="RESTRICT"), primary_key=True); relation = Column(String(30), nullable=False)


class ResearchRun(Base):
    __tablename__ = "research_runs"
    id = Column(Integer, primary_key=True); run_id = Column(String(80), nullable=False, unique=True, index=True); question = Column(Text, nullable=False); provider = Column(String(100)); model = Column(String(150)); prompt_version = Column(String(100)); status = Column(String(30), nullable=False, default="queued"); started_at = Column(DateTime(timezone=True), nullable=False); completed_at = Column(DateTime(timezone=True)); error_category = Column(String(80)); cancellation_requested = Column(Boolean, nullable=False, default=False); retry_of_run_id = Column(String(80), ForeignKey("research_runs.run_id")); input_tokens = Column(Integer); output_tokens = Column(Integer); cost_amount = Column(Numeric(18, 8))


class ResearchClaim(Base):
    __tablename__ = "research_claims"
    id = Column(Integer, primary_key=True); research_run_id = Column(Integer, ForeignKey("research_runs.id", ondelete="CASCADE"), nullable=False); claim_id = Column(String(180), nullable=False); claim_text = Column(Text, nullable=False); claim_type = Column(String(50), nullable=False); confidence = Column(Numeric(5, 4)); limitations = Column(Text); __table_args__ = (UniqueConstraint("research_run_id", "claim_id", name="uq_research_claim"),)


class ResearchCitation(Base):
    __tablename__ = "research_citations"
    id = Column(Integer, primary_key=True); research_claim_id = Column(Integer, ForeignKey("research_claims.id", ondelete="CASCADE"), nullable=False); citation_id = Column(String(180), nullable=False); evidence_document_id = Column(Integer, ForeignKey("evidence_documents.id", ondelete="RESTRICT"), nullable=False); __table_args__ = (UniqueConstraint("research_claim_id", "citation_id", name="uq_research_citation"),)


class CalculationResult(Base):
    __tablename__ = "calculation_results"
    id = Column(Integer, primary_key=True)
    method_code = Column(String(100), nullable=False, index=True); method_version = Column(String(30), nullable=False)
    output_concept = Column(String(120), nullable=False); output_unit = Column(String(80), nullable=False); output_value = Column(Numeric(30, 10), nullable=False)
    period_start = Column(DateTime(timezone=True), nullable=False); period_end = Column(DateTime(timezone=True), nullable=False)
    input_observation_version_ids = Column(JSON_TYPE, nullable=False); input_artifact_ids = Column(JSON_TYPE, nullable=False)
    calculated_at = Column(DateTime(timezone=True), nullable=False); calculation_run_id = Column(String(80), nullable=False); status = Column(String(30), nullable=False, default="completed"); warning = Column(Text); fingerprint = Column(String(64), nullable=False, unique=True, index=True); supersedes_id = Column(Integer, ForeignKey("calculation_results.id", ondelete="RESTRICT"))
