from uuid import uuid4
from app.schemas.capital_flow import EvidenceDetail, EvidenceRef, FlowRow, GraphNode, GraphRelationship, Insight, RadarResponse, ResearchResponse, SeriesPoint

def _evidence() -> list[EvidenceRef]:
    return [EvidenceRef(claim_id='claim-vietnam-flow', source_document_id='fixture-source-2', title='Vietnam trade observation fixture', source_tier=1, url='https://example.com/evidence/fixture-source-2', retrieved_at='2026-09-01T08:00:00Z')]

def get_radar(request_id: str | None = None) -> RadarResponse:
    sources = _evidence()
    return RadarResponse(as_of='2026-08-31', generated_at='2026-09-01T08:00:00Z', request_id=request_id or str(uuid4()), warnings=['NON_PRODUCTION_FIXTURE: Capital Flow ingestion is not configured.'], insights=[Insight(id='global', title='Tracked global flows', value=128.4, unit='USD bn', evidence_state='DERIVED', evidence_quality='MODERATE', claim_id='claim-global-flow'), Insight(id='vietnam', title='Vietnam tracked flows', value=14.8, unit='USD bn', evidence_state='OBSERVED', evidence_quality='STRONG', claim_id='claim-vietnam-flow')], flows=[FlowRow(id='f1', label='Renewable energy', geography='Vietnam', sector='Energy', purpose='Renewable energy investment', flow_type='FDI', value=8.6, unit='USD bn', change=7.2, evidence_state='OBSERVED', evidence_quality='STRONG', claim_id='claim-vietnam-flow'), FlowRow(id='f2', label='Electronics exports', geography='Vietnam', sector='Manufacturing', purpose='Electronics exports', flow_type='Trade', value=31.4, unit='USD bn', change=-2.1, evidence_state='OBSERVED', evidence_quality='STRONG', claim_id='claim-vietnam-flow')], evidence=sources, sources=sources, series=[SeriesPoint(period_start='2026-04-01', period_end='2026-04-30', release_date='2026-05-15', value=104, unit='USD bn', revision=1, status='CURRENT'), SeriesPoint(period_start='2026-08-01', period_end='2026-08-31', release_date='2026-09-15', value=128, unit='USD bn', revision=1, status='CURRENT')], nodes=[GraphNode(id='global-capital', label='Global capital', kind='SOURCE'), GraphNode(id='vietnam', label='Vietnam', kind='DESTINATION')], relationships=[GraphRelationship(id='r1', source_id='global-capital', target_id='vietnam', label='Tracked flow', value=8.6, unit='USD bn', period='Apr–Aug 2026', evidence_state='OBSERVED', evidence_quality='STRONG', claim_id='claim-vietnam-flow')])

def get_evidence(claim_id: str, request_id: str | None = None) -> EvidenceDetail | None:
    data = get_radar(request_id)
    refs = [item for item in data.evidence if item.claim_id == claim_id]
    if not refs: return None
    return EvidenceDetail(claim_id=claim_id, claim_text='Vietnam tracked flows are represented by the observed dataset.', observation_period='Apr–Aug 2026', method='Deterministic source aggregation', method_version='fixture-v1', calculation_inputs=['Published flow observations', 'Release dates', 'Revision number'], limitations=['Non-production fixture; no causal inference'], supporting=refs, conflicting=[], revisions=['Revision 1: current observation'])

def get_research(question: str, request_id: str | None = None) -> ResearchResponse:
    data = get_radar(request_id)
    return ResearchResponse(question=question, status='COMPLETED', request_id=data.request_id, claims=[{'id': 'claim-vietnam-flow', 'text': 'Vietnam tracked flows are represented by the fixture observations.', 'evidence_state': 'OBSERVED', 'citation_ids': ['claim-vietnam-flow']}], citations=data.evidence, contradictions=[], hypotheses=['Causal interpretation is unsupported by the fixture dataset.'])
