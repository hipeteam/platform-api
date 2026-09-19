import pytest
from pathlib import Path
import shutil
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from app.database.session import Base
from app.integrations.capital_flow.http import LiveSourceError
from app.integrations.capital_flow.storage import RawArtifactStorage
from app.services.capital_flow_persistence import CapitalFlowPersistenceService
from app.integrations.capital_flow.connectors import BisConnector, ImfConnector, WorldBankConnector

pytestmark = pytest.mark.live

@pytest.mark.parametrize("connector", [ImfConnector, BisConnector, WorldBankConnector])
def test_official_source_live_smoke(connector):
    instance = connector()
    try:
        payload = instance.fetch(start=2024, end=2024, countries=("VNM",), indicator="NY.GDP.MKTP.CD")
    except LiveSourceError as exc:
        if connector.__name__ == "ImfConnector" and exc.category == "AUTH_REQUIRED": pytest.skip("IMF official portal access requires documented authentication")
        raise
    except ValueError:
        if connector.__name__ == "BisConnector": pytest.fail("BIS series discovery/configuration failed")
        raise
    result = instance.validate(instance.parse(payload))
    assert result.validation_errors == []
    assert result.observations
    if connector.__name__ in {"WorldBankConnector", "BisConnector"}:
        root = Path(".live-artifacts")
        shutil.rmtree(root, ignore_errors=True)
        root.mkdir(exist_ok=True)
        try:
            engine = create_engine("sqlite://")
            Base.metadata.create_all(engine)
            db = sessionmaker(bind=engine)()
            service = CapitalFlowPersistenceService(db, RawArtifactStorage(str(root)))
            first = service.persist(result, payload, f"live-{instance.key}-1")
            second = service.persist(result, payload, f"live-{instance.key}-2")
            assert first["inserted"] >= 1 and second["unchanged"] >= 1
            db.close(); engine.dispose()
        finally:
            shutil.rmtree(root, ignore_errors=True)
