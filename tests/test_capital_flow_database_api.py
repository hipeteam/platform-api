from pathlib import Path
import shutil
from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool
from app.config.settings import Settings
from app.database.session import Base, get_db
from app.main import create_app
from tests.support.seed_capital_flow import seed_recorded_sources

def test_recorded_sources_are_read_through_database_api_without_fixture_fallback():
    engine = create_engine("sqlite://", connect_args={"check_same_thread": False}, poolclass=StaticPool)
    Base.metadata.create_all(engine)
    sessions = sessionmaker(bind=engine)
    app = create_app(Settings(_env_file=None, app_env="test", database_url="sqlite://", capital_flow_read_source="database"), engine)
    def override():
        db = sessions()
        try: yield db
        finally: db.close()
    app.dependency_overrides[get_db] = override
    artifact_dir = Path('.test-db-artifacts-f2')
    shutil.rmtree(artifact_dir, ignore_errors=True)
    artifact_dir.mkdir(parents=True, exist_ok=True)
    try:
        db = sessions()
        seed_recorded_sources(db, artifact_dir)
        db.close()
        client = TestClient(app)
        overview = client.get("/api/capital-flow/overview")
        assert overview.status_code == 200
        payload = overview.json()
        assert payload["data_mode"] == "database"
        assert payload["flows"] and "Fixture dataset" not in " ".join(payload["warnings"])
        vietnam = client.get("/api/capital-flow/countries/VN").json()
        assert vietnam["flows"] and all(row["geography"] in {"VNM", "VN"} for row in vietnam["flows"])
        evidence_id = payload["flows"][0]["claim_id"]
        evidence = client.get(f"/api/capital-flow/evidence/{evidence_id}")
        assert evidence.status_code == 200
        assert evidence.json()["supporting"][0]["source_tier"] == 1
        assert client.get("/api/capital-flow/evidence/unknown").status_code == 404
        assert client.get("/api/capital-flow/graph").json()["warnings"] == ["NO_APPROVED_RELATIONSHIPS: no persisted relationship mapping is available"]
    finally:
        shutil.rmtree(artifact_dir, ignore_errors=True)
        Base.metadata.drop_all(engine)
        engine.dispose()
