import hashlib, json
from datetime import datetime, timezone
from decimal import Decimal
from sqlalchemy.orm import Session
from app.models.capital_flow_persistence import CalculationResult
from app.services.capital_flow_methods import calculate

class CapitalFlowCalculationService:
    def __init__(self, db: Session): self.db = db
    def calculate_and_persist(self, method_code: str, current: Decimal, period_start, period_end, input_versions: list[int], input_artifacts: list[int], previous: Decimal | None = None, run_id: str = "calculation"):
        value, method, warnings = calculate(method_code, current, previous)
        fingerprint = hashlib.sha256(json.dumps({"method":method.code,"version":method.version,"value":str(value),"inputs":input_versions,"artifacts":input_artifacts}, sort_keys=True).encode()).hexdigest()
        existing = self.db.query(CalculationResult).filter_by(fingerprint=fingerprint).one_or_none()
        if existing: return existing, False
        result = CalculationResult(method_code=method.code, method_version=method.version, output_concept=method.output_concept, output_unit=method.output_unit if method.output_unit != "same_as_input" else "native", output_value=value, period_start=period_start, period_end=period_end, input_observation_version_ids=input_versions, input_artifact_ids=input_artifacts, calculated_at=datetime.now(timezone.utc), calculation_run_id=run_id, status="completed", warning="; ".join(warnings) or None, fingerprint=fingerprint)
        self.db.add(result); self.db.commit(); self.db.refresh(result); return result, True
