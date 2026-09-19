from app.config.settings import Settings
from app.schemas.capital_flow import EvidenceRef
from app.services.capital_flow_research import ProviderResult, production_research


def test_research_requires_configuration_without_secret():
    result = production_research("What changed?", "req-1", evidence=[], app_settings=Settings(openai_api_key=None))
    assert result.status == "CONFIGURATION_REQUIRED"
    assert result.claims == []


def test_research_rejects_invalid_provider_citation():
    evidence = [EvidenceRef(claim_id="evidence-1", source_document_id="doc-1", title="Official source", source_tier=1, url="https://example.gov/data", retrieved_at="2026-09-19T00:00:00Z")]

    def transport(*_args):
        return ProviderResult({"claims": [{"id": "c1", "text": "Unsupported claim", "citation_ids": ["missing"]}], "contradictions": [], "hypotheses": []}, "test-model")

    result = production_research("What changed?", "req-2", evidence=evidence, app_settings=Settings(openai_api_key="test-secret"), transport=transport)
    assert result.status == "FAILED"
    assert result.citations == []


def test_research_accepts_only_existing_citations():
    evidence = [EvidenceRef(claim_id="evidence-1", source_document_id="doc-1", title="Official source", source_tier=1, url="https://example.gov/data", retrieved_at="2026-09-19T00:00:00Z")]

    def transport(*_args):
        return ProviderResult({"claims": [{"id": "c1", "text": "Observed claim", "citation_ids": ["evidence-1"]}], "contradictions": [], "hypotheses": []}, "test-model")

    result = production_research("What changed?", "req-3", evidence=evidence, app_settings=Settings(openai_api_key="test-secret"), transport=transport)
    assert result.status == "COMPLETED"
    assert result.claims[0]["citation_ids"] == ["evidence-1"]
