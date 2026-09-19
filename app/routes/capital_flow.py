from uuid import uuid4
from datetime import datetime, timezone
from fastapi import APIRouter, HTTPException, Query, Request, Depends
from sqlalchemy.orm import Session
from app.config.settings import settings
from app.database.session import get_db
from app.services.capital_flow_read import CapitalFlowReadService
from app.schemas.capital_flow import EvidenceDetail, RadarResponse, ResearchRequest, ResearchResponse, ResearchRunStatus
from app.models.capital_flow_persistence import ResearchRun
from app.services.capital_flow import get_evidence, get_radar, get_research
from app.services.capital_flow_research import persist_research_run, production_research
from app.services.capital_flow_mappings import theme_mapping
from app.integrations.capital_flow.catalog import SOURCE_CATALOG

router = APIRouter(prefix='/capital-flow', tags=['capital-flow'])

@router.get('/sources')
def sources() -> dict:
    """Expose safe source activation metadata without credentials."""
    return {"sources": [{
        "key": key,
        "title": value.get("title"),
        "dataset": value.get("dataset"),
        "frequency": value.get("frequency"),
        "flow_stock": value.get("flow_stock"),
        "status": value.get("status"),
        "documentation": value.get("documentation"),
        "official_data_url_configured": bool(value.get("official_data_url")),
        "parser_version": value.get("parser_version"),
    } for key, value in SOURCE_CATALOG.items()]}

def _request_id(request: Request) -> str:
    return getattr(request.state, 'request_id', None) or request.headers.get('X-Request-ID') or str(uuid4())

def _radar(request_id: str, db: Session, app_settings=settings, **filters):
    if app_settings.capital_flow_read_source == "database": return CapitalFlowReadService(db).radar(request_id, **filters)
    if app_settings.capital_flow_read_source != "fixture": raise RuntimeError("invalid CAPITAL_FLOW_READ_SOURCE")
    return get_radar(request_id)

@router.get('/overview', response_model=RadarResponse)
def overview(request: Request, db: Session = Depends(get_db)) -> RadarResponse:
    return _radar(_request_id(request), db, request.app.state.settings)

@router.get('/flows', response_model=RadarResponse)
def flows(request: Request, geography: str | None = None, flow_type: str | None = Query(default=None, alias='flowType'), source: str | None = None, dataset: str | None = None, series: str | None = None, frequency: str | None = None, start_period: str | None = Query(default=None, alias='startPeriod'), end_period: str | None = Query(default=None, alias='endPeriod'), limit: int = Query(default=100, ge=1, le=500), offset: int = Query(default=0, ge=0), db: Session = Depends(get_db)) -> RadarResponse:
    from datetime import datetime, timezone
    parse = lambda value: datetime.fromisoformat(value.replace('Z', '+00:00')) if value else None
    data = _radar(_request_id(request), db, request.app.state.settings, country=geography, source=source, dataset=dataset, series=series, frequency=frequency, period_start=parse(start_period), period_end=parse(end_period), limit=limit, offset=offset)
    data.flows = [row for row in data.flows if (not geography or row.geography == geography) and (not flow_type or row.flow_type == flow_type)]
    return data

@router.get('/themes/{slug}', response_model=RadarResponse)
def theme(slug: str, request: Request, db: Session = Depends(get_db)) -> RadarResponse:
    if slug not in {'semiconductors', 'renewable-energy'}:
        raise HTTPException(status_code=404, detail='Theme not found')
    data = _radar(_request_id(request), db, request.app.state.settings)
    if request.app.state.settings.capital_flow_read_source == "database":
        data.flows = []
        data.insights = []
        data.warnings = ["NO_APPROVED_THEME_MAPPING: authoritative series mapping is not configured"] if theme_mapping(slug) is None else data.warnings
        data.is_partial = True
    return data

@router.get('/countries/VN', response_model=RadarResponse)
def vietnam(request: Request, db: Session = Depends(get_db)) -> RadarResponse:
    data = _radar(_request_id(request), db, request.app.state.settings, country="VNM"); data.flows = [row for row in data.flows if row.geography in {'Vietnam', 'VNM'}]; return data

@router.get('/graph', response_model=RadarResponse)
def graph(request: Request, limit: int = Query(default=100, ge=1, le=100), db: Session = Depends(get_db)) -> RadarResponse:
    data = _radar(_request_id(request), db, request.app.state.settings, limit=limit)
    if request.app.state.settings.capital_flow_read_source == "database":
        data.warnings = ["NO_APPROVED_RELATIONSHIPS: no persisted relationship mapping is available"]
        data.is_partial = True
    data.flows = data.flows[:limit]
    return data

@router.get('/evidence/{claim_id}', response_model=EvidenceDetail)
def evidence(claim_id: str, request: Request, db: Session = Depends(get_db)) -> EvidenceDetail:
    if request.app.state.settings.capital_flow_read_source == "database":
        data = CapitalFlowReadService(db).evidence(claim_id, _request_id(request))
        if not data: raise HTTPException(status_code=404, detail='Evidence not found')
        return data
    data = get_evidence(claim_id, _request_id(request))
    if not data: raise HTTPException(status_code=404, detail='Evidence not found')
    return data

@router.post('/research', response_model=ResearchResponse)
def research(payload: ResearchRequest, request: Request, db: Session = Depends(get_db)) -> ResearchResponse:
    if request.app.state.settings.capital_flow_read_source == "database":
        evidence_refs = CapitalFlowReadService(db).evidence_refs(request.app.state.settings.ai_research_max_evidence_items)
        request_id = _request_id(request)
        result = production_research(payload.question, request_id, evidence=evidence_refs, app_settings=request.app.state.settings)
        persist_research_run(db, payload.question, request_id, result, request.app.state.settings)
        return result
    return get_research(payload.question, _request_id(request))

def _research_status(run: ResearchRun) -> ResearchRunStatus:
    return ResearchRunStatus(run_id=run.run_id, question=run.question, status=run.status, provider=run.provider, model=run.model, prompt_version=run.prompt_version, started_at=run.started_at.isoformat(), completed_at=run.completed_at.isoformat() if run.completed_at else None, error_category=run.error_category)

@router.get('/research/{run_id}', response_model=ResearchRunStatus)
def research_status(run_id: str, request: Request, db: Session = Depends(get_db)) -> ResearchRunStatus:
    if request.app.state.settings.capital_flow_read_source != "database":
        raise HTTPException(status_code=404, detail='Research run not found')
    run = db.query(ResearchRun).filter(ResearchRun.run_id == run_id).one_or_none()
    if not run:
        raise HTTPException(status_code=404, detail='Research run not found')
    return _research_status(run)

@router.post('/research/{run_id}/cancel', response_model=ResearchRunStatus)
def cancel_research(run_id: str, request: Request, db: Session = Depends(get_db)) -> ResearchRunStatus:
    if request.app.state.settings.capital_flow_read_source != "database":
        raise HTTPException(status_code=404, detail='Research run not found')
    run = db.query(ResearchRun).filter(ResearchRun.run_id == run_id).one_or_none()
    if not run:
        raise HTTPException(status_code=404, detail='Research run not found')
    if run.status in {'queued', 'running'}:
        run.cancellation_requested = True
        run.status = 'cancelled'
        run.completed_at = datetime.now(timezone.utc)
        db.commit()
        db.refresh(run)
    return _research_status(run)
