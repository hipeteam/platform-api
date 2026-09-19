from datetime import datetime, timezone
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool

from app.config.settings import Settings
from app.database.session import Base
from app.schemas.capital_flow import ResearchResponse
from app.services.capital_flow_research import persist_research_run
from app.models.capital_flow_persistence import DataSource, ResearchRun, ResearchClaim, ResearchCitation, EvidenceDocument


def test_research_lifecycle_persists_safe_status_without_secret():
    engine = create_engine("sqlite://", connect_args={"check_same_thread": False}, poolclass=StaticPool)
    Base.metadata.create_all(engine)
    Session = sessionmaker(bind=engine)
    with Session() as db:
        result = ResearchResponse(question="What changed?", status="CONFIGURATION_REQUIRED", claims=[], citations=[], contradictions=[], hypotheses=[], request_id="research-1")
        persist_research_run(db, result.question, result.request_id, result, Settings(_env_file=None, openai_api_key="secret-value"))
        row = db.query(ResearchRun).one()
        assert row.status == "configuration_required"
        assert row.error_category == "configuration_required"
        assert row.question == "What changed?"
        assert not hasattr(row, "openai_api_key")
    Base.metadata.drop_all(engine)
    engine.dispose()

def test_completed_research_persists_claims_and_citations_to_evidence_documents():
    engine = create_engine("sqlite://", connect_args={"check_same_thread": False}, poolclass=StaticPool)
    Base.metadata.create_all(engine)
    Session = sessionmaker(bind=engine)
    with Session() as db:
        source = DataSource(key="world_bank", name="World Bank", base_url="https://api.worldbank.org/")
        db.add(source); db.flush()
        evidence = EvidenceDocument(source_id=source.id, title="Official observation", source_url="https://api.worldbank.org/", retrieved_at=datetime.now(timezone.utc), content_hash="a" * 64, method_version="test-v1")
        db.add(evidence); db.flush()
        result = ResearchResponse(question="What changed?", status="COMPLETED", claims=[{"id": "c1", "text": "Observed claim", "citation_ids": ["evidence-1"]}], citations=[{"claim_id": "evidence-1", "source_document_id": f"evidence-document:{evidence.id}", "title": "Official observation", "source_tier": 1, "url": "https://api.worldbank.org/", "retrieved_at": "2026-09-19T00:00:00Z"}], contradictions=[], hypotheses=[], request_id="research-2")
        persist_research_run(db, result.question, result.request_id, result, Settings(_env_file=None, openai_api_key="secret-value"))
        assert db.query(ResearchClaim).count() == 1
        assert db.query(ResearchCitation).one().evidence_document_id == evidence.id
    Base.metadata.drop_all(engine)
    engine.dispose()
