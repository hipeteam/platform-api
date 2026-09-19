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
    flow_type: str
    value: float
    unit: str
    change: float
    evidence_state: EvidenceState
    evidence_quality: EvidenceQuality
    claim_id: str

class SeriesPoint(BaseModel):
    period_start: str
    period_end: str
    release_date: str
    value: float | None
    unit: str
    revision: int
    status: Literal['CURRENT', 'REVISED', 'MISSING']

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

class ResearchRequest(BaseModel):
    question: str = Field(min_length=1, max_length=500)

class ResearchResponse(BaseModel):
    question: str
    status: Literal['COMPLETED']
    claims: list[dict]
    citations: list[EvidenceRef]
    contradictions: list[str]
    hypotheses: list[str]
    request_id: str
