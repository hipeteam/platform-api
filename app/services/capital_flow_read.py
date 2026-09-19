from datetime import datetime, timezone
from sqlalchemy.orm import Session
from sqlalchemy import and_, or_
from app.models.capital_flow_persistence import Observation, DataSource, Dataset, Series, RawArtifact, EvidenceDocument, ObservationVersion, CalculationResult, Relationship, Entity
from app.schemas.capital_flow import EvidenceRef, RadarResponse, FlowRow

class CapitalFlowReadService:
    def __init__(self, db: Session): self.db = db
    def radar(self, request_id: str, country: str | None = None, source: str | None = None,
              dataset: str | None = None, series: str | None = None, period_start=None,
              period_end=None, frequency: str | None = None, as_of=None, limit: int = 100,
              offset: int = 0) -> RadarResponse:
        query = self.db.query(Observation, DataSource, Dataset, Series).join(DataSource, Observation.source_id == DataSource.id).join(Dataset, Observation.dataset_id == Dataset.id).join(Series, Observation.series_id == Series.id)
        if country: query = query.filter(Observation.country == country)
        if source: query = query.filter(DataSource.key == source)
        if dataset: query = query.filter(Dataset.key == dataset)
        if series: query = query.filter(Series.series_key == series)
        if frequency: query = query.filter(Observation.frequency == frequency)
        if period_start: query = query.filter(Observation.observation_period_end >= period_start)
        if period_end: query = query.filter(Observation.observation_period_start <= period_end)
        rows = query.order_by(Observation.observation_period_end.desc(), Observation.id.desc()).offset(max(offset, 0)).limit(min(max(limit, 1), 500)).all()
        previous_values = {}
        for observation, _, _, series in rows:
            previous = self.db.query(Observation.native_value).filter(Observation.series_id == series.id, Observation.observation_period_end < observation.observation_period_end).order_by(Observation.observation_period_end.desc()).first()
            previous_values[observation.id] = previous[0] if previous else None
        flows = []
        for o, src, ds, ser in rows:
            claim_id = self.evidence_id(src.key, ds.key, ser.series_key, o.observation_period_end)
            purpose = o.instrument or o.concept_key or "Unclassified purpose"
            previous = previous_values[o.id]
            change = round(float((o.native_value - previous) * 100 / abs(previous)), 2) if previous not in (None, 0) else 0
            trend = "UP" if change > 0 else "DOWN" if change < 0 else "FLAT"
            direction = o.direction or ("INFLOW" if o.native_value > 0 else "OUTFLOW" if o.native_value < 0 else "FLAT")
            flows.append(FlowRow(id=claim_id, label=ser.series_key, geography=o.country or ser.country or "Unknown", sector=purpose, purpose=purpose, direction=direction, trend=trend, flow_type=o.concept_key, value=o.native_value, unit=o.native_unit, change=change, evidence_state="OBSERVED", evidence_quality="STRONG" if o.quality_status == "observed" else "LIMITED", claim_id=claim_id, concept_type=o.concept_key, frequency=o.frequency or ser.frequency, source=src.key, dataset=ds.key, series=ser.series_key, as_of=o.observation_period_end.isoformat(), retrieved_at=o.retrieved_at.isoformat(), method_version=o.method_version))
        as_of = max((o.observation_period_end for o, *_ in rows), default=datetime.now(timezone.utc)).isoformat()
        warnings = [] if rows else ["DATABASE_EMPTY: no persisted observations matched the request"]
        if rows and len(rows) < min(max(limit, 1), 500): warnings.append("PARTIAL_DATASET: fewer persisted observations matched the request than the requested page size")
        return RadarResponse(as_of=as_of, generated_at=datetime.now(timezone.utc).isoformat(), request_id=request_id, warnings=warnings, insights=[], flows=flows, evidence=[], sources=[], series=[], nodes=[], relationships=[], data_mode="database", is_partial=bool(warnings), source_status=["PERSISTED"] if rows else ["EMPTY"], provenance_available=bool(rows), frequency=frequency)

    @staticmethod
    def evidence_id(source: str, dataset: str, series: str, period) -> str:
        return f"observation:{source}:{dataset}:{series}:{period.date().isoformat()}"

    def evidence(self, claim_id: str, request_id: str):
        parts = claim_id.split(":", 4)
        if len(parts) != 5 or parts[0] != "observation":
            return None
        _, source_key, dataset_key, series_key, period = parts
        row = self.db.query(Observation, DataSource, Dataset, Series, RawArtifact).join(DataSource, Observation.source_id == DataSource.id).join(Dataset, Observation.dataset_id == Dataset.id).join(Series, Observation.series_id == Series.id).outerjoin(RawArtifact, Observation.raw_artifact_id == RawArtifact.id).filter(DataSource.key == source_key, Dataset.key == dataset_key, Series.series_key == series_key).all()
        selected = next((r for r in row if r[0].observation_period_end.date().isoformat() == period), None)
        if not selected: return None
        o, src, ds, ser, artifact = selected
        from app.schemas.capital_flow import EvidenceDetail, EvidenceRef
        ref = EvidenceRef(claim_id=claim_id, source_document_id=f"artifact-{artifact.sha256[:16]}" if artifact else "persisted-observation", title=f"{src.name} {ds.name} {ser.series_key}", source_tier=1, url=artifact.source_url if artifact else o.source_url, retrieved_at=o.retrieved_at.isoformat())
        return EvidenceDetail(claim_id=claim_id, claim_text=f"Observed {ser.series_key} for {o.country or ser.country or 'unspecified entity'}", observation_period=o.observation_period_end.date().isoformat(), method="DIRECT_OBSERVATION", method_version=o.method_version, calculation_inputs=[str(o.native_value)], limitations=["Persisted source observation; no causal interpretation."], supporting=[ref], conflicting=[], revisions=[f"revision-{o.revision_number}"])

    def evidence_refs(self, limit: int = 10) -> list[EvidenceRef]:
        """Return bounded, provenance-backed evidence for the research provider."""
        rows = self.db.query(Observation, DataSource, Dataset, Series, RawArtifact, EvidenceDocument).join(DataSource, Observation.source_id == DataSource.id).join(Dataset, Observation.dataset_id == Dataset.id).join(Series, Observation.series_id == Series.id).outerjoin(RawArtifact, Observation.raw_artifact_id == RawArtifact.id).outerjoin(EvidenceDocument, EvidenceDocument.raw_artifact_id == RawArtifact.id).order_by(Observation.observation_period_end.desc(), Observation.id.desc()).limit(min(max(limit, 1), 50)).all()
        refs = []
        for observation, source, dataset, series, artifact, evidence_document in rows:
            claim_id = self.evidence_id(source.key, dataset.key, series.series_key, observation.observation_period_end)
            refs.append(EvidenceRef(claim_id=claim_id, source_document_id=f"evidence-document:{evidence_document.id}" if evidence_document else "persisted-observation", title=f"{source.name} {dataset.name} {series.series_key}", source_tier=1, url=artifact.source_url if artifact else observation.source_url, retrieved_at=observation.retrieved_at.isoformat()))
        return refs
