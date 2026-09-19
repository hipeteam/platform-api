from uuid import uuid4
from fastapi import APIRouter, HTTPException, Query, Request
from app.schemas.capital_flow import RadarResponse, ResearchRequest, ResearchResponse
from app.services.capital_flow import get_radar, get_research

router = APIRouter(prefix='/capital-flow', tags=['capital-flow'])

def _request_id(request: Request) -> str:
    return request.headers.get('X-Request-ID') or str(uuid4())

@router.get('/overview', response_model=RadarResponse)
def overview(request: Request) -> RadarResponse:
    return get_radar(_request_id(request))

@router.get('/flows', response_model=RadarResponse)
def flows(request: Request, geography: str | None = None, flow_type: str | None = Query(default=None, alias='flowType')) -> RadarResponse:
    data = get_radar(_request_id(request))
    data.flows = [row for row in data.flows if (not geography or row.geography == geography) and (not flow_type or row.flow_type == flow_type)]
    return data

@router.get('/themes/{slug}', response_model=RadarResponse)
def theme(slug: str, request: Request) -> RadarResponse:
    if slug not in {'semiconductors', 'renewable-energy'}:
        raise HTTPException(status_code=404, detail='Theme not found')
    return get_radar(_request_id(request))

@router.get('/countries/VN', response_model=RadarResponse)
def vietnam(request: Request) -> RadarResponse:
    data = get_radar(_request_id(request)); data.flows = [row for row in data.flows if row.geography == 'Vietnam']; return data

@router.get('/graph', response_model=RadarResponse)
def graph(request: Request, limit: int = Query(default=100, ge=1, le=100)) -> RadarResponse:
    data = get_radar(_request_id(request)); data.flows = data.flows[:limit]; return data

@router.get('/evidence/{claim_id}', response_model=RadarResponse)
def evidence(claim_id: str, request: Request) -> RadarResponse:
    data = get_radar(_request_id(request)); data.evidence = [item for item in data.evidence if item.claim_id == claim_id]
    if not data.evidence: raise HTTPException(status_code=404, detail='Evidence not found')
    return data

@router.post('/research', response_model=ResearchResponse)
def research(payload: ResearchRequest, request: Request) -> ResearchResponse:
    return get_research(payload.question, _request_id(request))
