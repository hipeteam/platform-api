from datetime import datetime, timezone
from decimal import Decimal

from sqlalchemy.exc import IntegrityError

from app.models.capital_flow_persistence import DataSource, Dataset, Observation, Series


def test_observation_preserves_revisions_and_is_idempotent(client):
    from app.database.session import get_db
    # Use the app's configured test database through the dependency override.
    db = next(client.app.dependency_overrides[get_db]())
    source = DataSource(key="test-source", name="Test Source", base_url="https://example.test")
    db.add(source); db.flush()
    dataset = Dataset(source_id=source.id, key="test-dataset", name="Dataset")
    db.add(dataset); db.flush()
    series = Series(dataset_id=dataset.id, series_key="series-1", concept_key="TEST_CONCEPT", native_unit="USD")
    db.add(series); db.flush()
    common = dict(source_id=source.id, dataset_id=dataset.id, series_id=series.id, concept_key="TEST_CONCEPT", native_unit="USD", native_value=Decimal("10"), observation_period_start=datetime(2025,1,1,tzinfo=timezone.utc), observation_period_end=datetime(2025,1,31,tzinfo=timezone.utc), retrieved_at=datetime.now(timezone.utc), method_version="test-v1", quality_status="observed", source_url="https://example.test/data")
    db.add(Observation(**common, vintage="2025-01", revision_number=0)); db.commit()
    revised = {**common, "native_value": Decimal("11")}
    db.add(Observation(**revised, vintage="2025-01", revision_number=1)); db.commit()
    assert db.query(Observation).count() == 2
    try:
        db.add(Observation(**common, vintage="2025-01", revision_number=1)); db.commit()
    except IntegrityError:
        db.rollback()
    else:
        raise AssertionError("duplicate observation vintage was accepted")
    db.close()
