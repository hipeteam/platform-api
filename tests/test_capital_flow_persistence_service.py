from datetime import datetime, timezone
from decimal import Decimal
from pathlib import Path
import shutil

from app.integrations.capital_flow.base import ConnectorResult
from app.models.capital_flow_persistence import IngestionRun, RawArtifact, Observation, ObservationVersion
from app.services.capital_flow_persistence import CapitalFlowPersistenceService
from app.integrations.capital_flow.storage import RawArtifactStorage

def result(value="10"):
    return ConnectorResult(
        source={"key":"world_bank", "name":"World Bank", "base_url":"https://api.worldbank.org"},
        dataset={"key":"TEST", "name":"Test", "frequency":"annual"},
        observations=[{"series_key":"TEST.VNM", "concept_key":"WB_TEST", "country":"VNM", "frequency":"annual", "native_unit":"USD", "native_value":value, "observation_period_start":"2024-01-01T00:00:00+00:00", "observation_period_end":"2024-12-31T23:59:59+00:00", "method_version":"test-v1", "quality_status":"observed", "source_url":"https://api.worldbank.org/test"}],
        retrieved_at=datetime.now(timezone.utc), parser_version="test-v1")

def test_persistence_is_idempotent_and_revises(client):
    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    root = Path(".test-artifacts"); shutil.rmtree(root, ignore_errors=True)
    service = CapitalFlowPersistenceService(db, RawArtifactStorage(str(root)))
    first = service.persist(result(), b"payload-v1", "run-1")
    same = service.persist(result(), b"payload-v1", "run-2")
    revised = service.persist(result("11"), b"payload-v2", "run-3")
    assert first["inserted"] == 1 and same["unchanged"] == 1 and revised["revised"] == 1
    assert db.query(Observation).count() == 2
    assert db.query(ObservationVersion).count() == 2
    assert db.query(RawArtifact).count() == 2
    assert db.query(IngestionRun).count() == 3
    db.close()
    shutil.rmtree(root, ignore_errors=True)

def test_failed_persistence_rolls_back_and_records_safe_error(client):
    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    root = Path(".test-artifacts"); shutil.rmtree(root, ignore_errors=True)
    service = CapitalFlowPersistenceService(db, RawArtifactStorage(str(root)))
    bad = result(); bad.observations[0]["native_value"] = object()
    # Invalid data is rejected at row level but does not partially insert an observation.
    summary = service.persist(bad, b"bad-payload", "run-bad")
    assert summary["rejected"] == 1
    assert db.query(Observation).count() == 0
    assert db.query(IngestionRun).filter_by(run_id="run-bad").one().status == "partial"
    db.close()
    shutil.rmtree(root, ignore_errors=True)
