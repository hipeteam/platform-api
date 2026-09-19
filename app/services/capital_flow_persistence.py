"""Transactional persistence boundary for connector results."""
from datetime import datetime, timezone
from decimal import Decimal, InvalidOperation
from typing import Any

from sqlalchemy.orm import Session

from app.integrations.capital_flow.base import ConnectorResult
from app.integrations.capital_flow.storage import RawArtifactStorage
from app.models.capital_flow_persistence import (
    DataSource, Dataset, Series, RawArtifact, Observation, ObservationVersion,
    IngestionRun, IngestionError, EvidenceDocument,
)

def _utc(value):
    if isinstance(value, str): value = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if value.tzinfo is None: return value.replace(tzinfo=timezone.utc)
    return value.astimezone(timezone.utc)

def _observation_key(row):
    return (row["series_key"], _utc(row["observation_period_start"]), _utc(row["observation_period_end"]), row.get("vintage"))

class CapitalFlowPersistenceService:
    def __init__(self, db: Session, storage: RawArtifactStorage | None = None):
        self.db, self.storage = db, storage or RawArtifactStorage()

    def persist(self, result: ConnectorResult, payload: bytes, run_id: str, dry_run: bool = False) -> dict[str, int | str]:
        if dry_run: return {"run_id": run_id, "inserted": 0, "unchanged": 0, "revised": 0, "rejected": len(result.validation_errors)}
        started = result.retrieved_at or datetime.now(timezone.utc)
        run = self.db.query(IngestionRun).filter_by(run_id=run_id).one_or_none()
        if not run:
            run = IngestionRun(run_id=run_id, source_key=result.source["key"], status="started", started_at=started)
            self.db.add(run); self.db.flush()
        try:
            source = self.db.query(DataSource).filter_by(key=result.source["key"]).one_or_none()
            if not source:
                source = DataSource(key=result.source["key"], name=result.source["name"], base_url=result.source["base_url"])
                self.db.add(source); self.db.flush()
            dataset = self.db.query(Dataset).filter_by(source_id=source.id, key=result.dataset["key"]).one_or_none()
            if not dataset:
                dataset = Dataset(source_id=source.id, key=result.dataset["key"], name=result.dataset.get("name", result.dataset["key"]), frequency=result.dataset.get("frequency")); self.db.add(dataset); self.db.flush()
            artifact_info = self.storage.put(payload)
            artifact = self.db.query(RawArtifact).filter_by(sha256=artifact_info["sha256"]).one_or_none()
            if not artifact:
                artifact = RawArtifact(ingestion_run_id=run.id, sha256=artifact_info["sha256"], mime_type="application/octet-stream", source_url=result.source["base_url"], storage_uri=artifact_info["storage_uri"], retrieved_at=_utc(started), parser_version=result.parser_version, byte_size=artifact_info["byte_size"])
                self.db.add(artifact); self.db.flush()
            evidence_document = self.db.query(EvidenceDocument).filter_by(content_hash=artifact.sha256).one_or_none()
            if not evidence_document:
                evidence_document = EvidenceDocument(source_id=source.id, raw_artifact_id=artifact.id, title=f"{source.name} {dataset.name}", source_url=result.source["base_url"], retrieved_at=_utc(started), content_hash=artifact.sha256, method_version=result.parser_version)
                self.db.add(evidence_document); self.db.flush()
            inserted = unchanged = revised = rejected = 0
            for row in result.observations:
                try:
                    series = self.db.query(Series).filter_by(dataset_id=dataset.id, series_key=row["series_key"]).one_or_none()
                    if not series:
                        series = Series(dataset_id=dataset.id, series_key=row["series_key"], concept_key=row["concept_key"], country=row.get("country"), counterparty_country=row.get("counterparty_country"), instrument=row.get("instrument"), direction=row.get("direction"), frequency=row.get("frequency"), native_unit=row["native_unit"], native_currency=row.get("native_currency"), method_version=row["method_version"]); self.db.add(series); self.db.flush()
                    key = _observation_key(row)
                    candidates = self.db.query(Observation).filter(Observation.series_id == series.id, Observation.observation_period_start == key[1], Observation.observation_period_end == key[2], Observation.vintage == key[3]).order_by(Observation.revision_number.desc()).all()
                    value = Decimal(str(row["native_value"])).quantize(Decimal("0.0000000001"))
                    if candidates and (candidates[0].raw_artifact_id == artifact.id or candidates[0].native_value == value):
                        unchanged += 1; continue
                    revision = (candidates[0].revision_number + 1) if candidates else 0
                    observation = Observation(source_id=source.id, dataset_id=dataset.id, series_id=series.id, raw_artifact_id=artifact.id, concept_key=row["concept_key"], country=row.get("country"), counterparty_country=row.get("counterparty_country"), instrument=row.get("instrument"), direction=row.get("direction"), frequency=row.get("frequency"), native_unit=row["native_unit"], native_currency=row.get("native_currency"), native_value=value, normalized_unit=row.get("normalized_unit"), normalized_currency=row.get("normalized_currency"), normalized_value=Decimal(str(row["normalized_value"])) if row.get("normalized_value") is not None else None, observation_period_start=key[1], observation_period_end=key[2], release_at=_utc(row["release_at"]) if row.get("release_at") else None, retrieved_at=_utc(row.get("retrieved_at", started)), vintage=key[3], revision_number=revision, is_preliminary=bool(row.get("is_preliminary", False)), method_version=row["method_version"], quality_status=row.get("quality_status", "unreviewed"), source_url=row["source_url"])
                    self.db.add(observation); self.db.flush()
                    self.db.add(ObservationVersion(observation_id=observation.id, raw_artifact_id=artifact.id, revision_number=revision, observed_at=_utc(started), change_reason="upstream_value_changed" if candidates else "initial", payload_json={"native_value": str(value), "source_url": row["source_url"]}))
                    revised += bool(candidates); inserted += not bool(candidates)
                except (KeyError, ValueError, TypeError, InvalidOperation):
                    rejected += 1
            run.status = "partial" if rejected else "completed"; run.completed_at = datetime.now(timezone.utc); run.warning_count = rejected
            self.db.commit()
            return {"run_id": run_id, "artifact_sha256": artifact.sha256, "inserted": inserted, "unchanged": unchanged, "revised": revised, "rejected": rejected}
        except Exception as exc:
            self.db.rollback()
            run = self.db.query(IngestionRun).filter_by(run_id=run_id).one_or_none()
            if run:
                run.status = "failed"; run.error_message = type(exc).__name__; self.db.add(IngestionError(ingestion_run_id=run.id, category="persistence", message=type(exc).__name__)); self.db.commit()
            raise
