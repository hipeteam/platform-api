from app.config.settings import Settings
from app.main import create_app
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool
from fastapi.testclient import TestClient
from app.database.session import Base, get_db
from pathlib import Path
from uuid import uuid4
from app.services.capital_flow_read import CapitalFlowReadService
from tests.support.seed_capital_flow import seed_recorded_sources

def test_database_mode_empty_does_not_fallback_to_fixture():
    engine=create_engine("sqlite://", connect_args={"check_same_thread":False}, poolclass=StaticPool); Base.metadata.create_all(engine); sessions=sessionmaker(bind=engine)
    app=create_app(Settings(_env_file=None, app_env="test", database_url="sqlite://", capital_flow_read_source="database"), engine)
    def override():
        db=sessions()
        try: yield db
        finally: db.close()
    app.dependency_overrides[get_db]=override
    response=TestClient(app).get("/api/capital-flow/overview")
    assert response.status_code == 200 and response.json()["data_mode"] == "database" and response.json()["flows"] == []
    Base.metadata.drop_all(engine); engine.dispose()


def test_database_mode_research_evidence_is_bounded_and_provenanced():
    engine=create_engine("sqlite://", connect_args={"check_same_thread":False}, poolclass=StaticPool); Base.metadata.create_all(engine); sessions=sessionmaker(bind=engine)
    with sessions() as db:
        artifact_dir = Path.cwd() / f".research-evidence-{uuid4().hex}"
        seed_recorded_sources(db, artifact_dir)
        refs = CapitalFlowReadService(db).evidence_refs(1)
    for item in artifact_dir.glob("*"):
        item.unlink()
    artifact_dir.rmdir()
    assert len(refs) == 1
    assert refs[0].claim_id.startswith("observation:")
    assert refs[0].source_document_id.startswith("evidence-document:")
    Base.metadata.drop_all(engine); engine.dispose()
