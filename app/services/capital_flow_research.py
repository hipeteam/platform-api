"""Provider boundary for production research; fixture research stays separate."""
from __future__ import annotations

import json
from dataclasses import dataclass
from datetime import datetime, timezone
from typing import Callable
from urllib.request import Request, urlopen

from app.config.settings import Settings, settings
from app.models.capital_flow_persistence import ResearchRun, ResearchClaim, ResearchCitation, EvidenceDocument
from app.schemas.capital_flow import EvidenceRef, ResearchResponse


@dataclass
class ProviderResult:
    payload: dict
    model: str


def persist_research_run(db, question: str, run_id: str, result: ResearchResponse, app_settings: Settings = settings) -> None:
    """Persist lifecycle metadata only; never persist API keys or raw provider payloads."""
    now = datetime.now(timezone.utc)
    run = db.query(ResearchRun).filter(ResearchRun.run_id == run_id).one_or_none()
    if run is None:
        run = ResearchRun(run_id=run_id, question=question, provider=app_settings.ai_research_provider, model=app_settings.openai_research_model, prompt_version="capital-flow-research-1.0.0", status="running", started_at=now)
        db.add(run)
        db.flush()
    run.status = result.status.lower()
    run.completed_at = now
    if result.status == "FAILED":
        run.error_category = "provider_or_validation"
    elif result.status == "CONFIGURATION_REQUIRED":
        run.error_category = "configuration_required"
    if result.status == "COMPLETED":
        evidence_by_id = {item.claim_id: item for item in result.citations}
        for claim in result.claims:
            persisted_claim = ResearchClaim(research_run_id=run.id, claim_id=claim["id"], claim_text=claim["text"], claim_type="observed", limitations="AI-generated summary; consult cited evidence.")
            db.add(persisted_claim)
            db.flush()
            for citation_id in claim.get("citation_ids", []):
                ref = evidence_by_id[citation_id]
                document_id = None
                if ref.source_document_id.startswith("evidence-document:"):
                    document_id = int(ref.source_document_id.split(":", 1)[1])
                if document_id is None or db.query(EvidenceDocument).filter(EvidenceDocument.id == document_id).one_or_none() is None:
                    raise ValueError("provider citation does not resolve to a persisted evidence document")
                db.add(ResearchCitation(research_claim_id=persisted_claim.id, citation_id=citation_id, evidence_document_id=document_id))
    db.commit()


def _openai_transport(body: dict, api_key: str, timeout: float) -> ProviderResult:
    request = Request("https://api.openai.com/v1/responses", data=json.dumps(body).encode(), method="POST", headers={"Authorization": f"Bearer {api_key}", "Content-Type": "application/json"})
    with urlopen(request, timeout=timeout) as response:  # noqa: S310 - fixed official HTTPS endpoint
        payload = json.loads(response.read())
    text = payload.get("output_text") or ""
    return ProviderResult(json.loads(text), body["model"])


def production_research(question: str, request_id: str, *, evidence: list[EvidenceRef], app_settings: Settings = settings, transport: Callable[..., ProviderResult] = _openai_transport) -> ResearchResponse:
    if app_settings.ai_research_provider != "openai" or not app_settings.openai_api_key:
        return ResearchResponse(question=question, status="CONFIGURATION_REQUIRED", request_id=request_id, claims=[], citations=[], contradictions=[], hypotheses=["Configure an approved research provider before requesting factual research."])
    bounded_evidence = evidence[: max(0, app_settings.ai_research_max_evidence_items)]
    context = [{"id": item.claim_id, "title": item.title, "url": str(item.url), "retrieved_at": item.retrieved_at} for item in bounded_evidence]
    body = {"model": app_settings.openai_research_model, "store": False, "input": [{"role": "system", "content": "Return JSON with claims, contradictions, and hypotheses. Every claim citation_ids entry must match an evidence id. Do not provide investment advice."}, {"role": "user", "content": json.dumps({"question": question, "evidence": context})}], "text": {"format": {"type": "json_schema", "name": "capital_flow_research", "strict": True, "schema": {"type": "object", "properties": {"claims": {"type": "array", "items": {"type": "object", "properties": {"id": {"type": "string"}, "text": {"type": "string"}, "citation_ids": {"type": "array", "items": {"type": "string"}}}, "required": ["id", "text", "citation_ids"], "additionalProperties": False}}, "contradictions": {"type": "array", "items": {"type": "string"}}, "hypotheses": {"type": "array", "items": {"type": "string"}}}, "required": ["claims", "contradictions", "hypotheses"], "additionalProperties": False}}}}
    try:
        result = transport(body, app_settings.openai_api_key, app_settings.ai_research_timeout_seconds)
        citation_ids = {item.claim_id for item in bounded_evidence}
        claims = result.payload.get("claims", [])
        if any(citation not in citation_ids for claim in claims for citation in claim.get("citation_ids", [])):
            return ResearchResponse(question=question, status="FAILED", request_id=request_id, claims=[], citations=[], contradictions=[], hypotheses=["Provider returned an invalid citation reference."])
        return ResearchResponse(question=question, status="COMPLETED", request_id=request_id, claims=claims, citations=bounded_evidence, contradictions=result.payload.get("contradictions", []), hypotheses=result.payload.get("hypotheses", []))
    except Exception:
        return ResearchResponse(question=question, status="FAILED", request_id=request_id, claims=[], citations=[], contradictions=[], hypotheses=["Research provider unavailable or returned an invalid response."])
