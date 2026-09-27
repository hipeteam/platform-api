from typing import Literal
from pydantic import BaseModel, Field, HttpUrl

EvidenceState = Literal['OBSERVED', 'DERIVED', 'INFERRED', 'HYPOTHESIS']
EvidenceQuality = Literal['STRONG', 'MODERATE', 'LIMITED', 'UNSUPPORTED']

class EvidenceRef(BaseModel):
    claim_id: str
    source_document_id: str
    title: str
    source_tier: Literal[1, 2, 3, 4]
    url: HttpUrl
    retrieved_at: str

class Insight(BaseModel):
    id: str
    title: str
    value: float | None
    unit: str
    evidence_state: EvidenceState
    evidence_quality: EvidenceQuality
    claim_id: str

class FlowRow(BaseModel):
    id: str
    label: str
    geography: str
    sector: str
    purpose: str | None = None
    direction: str | None = None
    trend: str | None = None
    flow_type: str
    value: float
    unit: str
    change: float
    evidence_state: EvidenceState
    evidence_quality: EvidenceQuality
    claim_id: str
    concept_type: str | None = None
    frequency: str | None = None
    source: str | None = None
    dataset: str | None = None
    series: str | None = None
    as_of: str | None = None
    retrieved_at: str | None = None
    method_code: str | None = None
    method_version: str | None = None

class SeriesPoint(BaseModel):
    period_start: str
    period_end: str
    release_date: str
    value: float | None
    unit: str
    revision: int
    status: Literal['CURRENT', 'REVISED', 'MISSING']

class GraphNode(BaseModel):
    id: str
    label: str
    kind: Literal['SOURCE', 'DESTINATION']

class GraphRelationship(BaseModel):
    id: str
    source_id: str
    target_id: str
    label: str
    value: float
    unit: str
    period: str
    evidence_state: EvidenceState
    evidence_quality: EvidenceQuality
    claim_id: str

class RadarResponse(BaseModel):
    as_of: str
    generated_at: str
    request_id: str
    warnings: list[str] = Field(default_factory=list)
    insights: list[Insight] = Field(default_factory=list)
    flows: list[FlowRow] = Field(default_factory=list)
    evidence: list[EvidenceRef] = Field(default_factory=list)
    sources: list[EvidenceRef] = Field(default_factory=list)
    series: list[SeriesPoint] = Field(default_factory=list)
    nodes: list[GraphNode] = Field(default_factory=list)
    relationships: list[GraphRelationship] = Field(default_factory=list)
    data_mode: Literal['fixture', 'database'] = 'fixture'
    is_partial: bool = False
    source_status: list[str] = Field(default_factory=list)
    provenance_available: bool = False
    method_code: str | None = None
    method_version: str | None = None
    concept_type: str | None = None
    frequency: str | None = None

class EvidenceDetail(BaseModel):
    claim_id: str
    claim_text: str
    observation_period: str
    method: str
    method_version: str
    calculation_inputs: list[str]
    limitations: list[str]
    supporting: list[EvidenceRef]
    conflicting: list[EvidenceRef]
    revisions: list[str]

class ResearchRequest(BaseModel):
    question: str = Field(min_length=1, max_length=500)

class ResearchClaim(BaseModel):
    id: str
    text: str
    citation_ids: list[str] = Field(default_factory=list)
    evidence_state: EvidenceState | None = None

class ResearchResponse(BaseModel):
    question: str
    status: Literal['QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED', 'CONFIGURATION_REQUIRED']
    claims: list[ResearchClaim]
    citations: list[EvidenceRef]
    contradictions: list[str]
    hypotheses: list[str]
    request_id: str

class ResearchRunStatus(BaseModel):
    run_id: str
    question: str
    status: Literal['QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED', 'CONFIGURATION_REQUIRED', 'queued', 'running', 'completed', 'failed', 'cancelled', 'configuration_required']
    provider: str | None = None
    model: str | None = None
    prompt_version: str | None = None
    started_at: str
    completed_at: str | None = None
    error_category: str | None = None
