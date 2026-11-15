from typing import List, Optional
from uuid import UUID

from fastapi import APIRouter, Depends, Response, status
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.agentflow import AgentFlowRuntime
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.execution_service import get_workflow_execution_service
from app.services.agentflow.runtime_auth import require_runtime_token
from app.services.agentflow.runtime_service import runtime_service
from app.schemas.agentflow import (
    AgentFlowRuntimeConnectRequest,
    AgentFlowRuntimeConnectResponse,
    AgentFlowRuntimeCommandsRequest,
    AgentFlowRuntimeCommandsResponse,
    AgentFlowRuntimeCreate,
    AgentFlowRuntimeHeartbeatRequest,
    AgentFlowRuntimeHeartbeatResponse,
    AgentFlowRuntimeResponse,
    AgentFlowRuntimeResultResponse,
    AgentFlowRuntimeResultsRequest,
)

router = APIRouter(prefix="/runtime", tags=["agentflow-runtime"])


# ----------------------------------------------------------------------
# Admin endpoints
# ----------------------------------------------------------------------
@router.post("/pair", response_model=AgentFlowRuntimeResponse, status_code=201)
def pair_runtime(
    payload: AgentFlowRuntimeCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    """Create a runtime pairing token. The token is returned once and never stored in plain text."""
    return runtime_service.create_runtime(db, payload)


@router.get("/status", response_model=AgentFlowRuntimeResponse)
def get_runtime_status(
    runtime_id: Optional[UUID] = None,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return runtime_service.get_runtime_status(db, runtime_id)


@router.get("", response_model=List[AgentFlowRuntimeResponse])
def list_runtimes(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return runtime_service.list_runtimes(db)


@router.delete("/{runtime_id}", status_code=204)
def delete_runtime(
    runtime_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    runtime_service.delete_runtime(db, runtime_id)
    return Response(status_code=204)


# ----------------------------------------------------------------------
# Runtime protocol endpoints (authenticated with the runtime JWT)
# ----------------------------------------------------------------------
@router.post("/connect", response_model=AgentFlowRuntimeConnectResponse)
def connect_runtime(
    payload: AgentFlowRuntimeConnectRequest,
    db: Session = Depends(get_db),
):
    """Exchange a pairing token for a short-lived runtime JWT (also used to refresh)."""
    jwt_token, expires_in, runtime_id = runtime_service.connect_runtime(
        db, payload.pairing_token
    )
    return AgentFlowRuntimeConnectResponse(
        jwt_token=jwt_token,
        expires_in=expires_in,
        runtime_id=runtime_id,
    )


@router.post("/heartbeat", response_model=AgentFlowRuntimeHeartbeatResponse)
def heartbeat_runtime(
    payload: AgentFlowRuntimeHeartbeatRequest,
    runtime: AgentFlowRuntime = Depends(require_runtime_token),
    db: Session = Depends(get_db),
):
    result = runtime_service.heartbeat_runtime(
        db, runtime, payload.status, payload.metadata
    )
    return AgentFlowRuntimeHeartbeatResponse(**result)


@router.post(
    "/commands",
    response_model=AgentFlowRuntimeCommandsResponse,
    responses={204: {"description": "No pending commands"}},
)
def get_commands(
    payload: AgentFlowRuntimeCommandsRequest,
    runtime: AgentFlowRuntime = Depends(require_runtime_token),
    db: Session = Depends(get_db),
):
    """Long-poll for pending execute commands assigned to this runtime."""
    runtime_service.expire_stale_runtimes(db)
    commands = runtime_service.get_pending_commands(
        db,
        runtime.id,
        since=payload.since,
        wait_seconds=payload.wait_seconds,
    )
    if not commands:
        return Response(status_code=status.HTTP_204_NO_CONTENT)
    return AgentFlowRuntimeCommandsResponse(commands=commands)


@router.post("/commands/{command_id}/start", response_model=AgentFlowRuntimeResultResponse)
def start_command(
    command_id: UUID,
    runtime: AgentFlowRuntime = Depends(require_runtime_token),
    db: Session = Depends(get_db),
):
    """Runtime acknowledges it started executing a command."""
    runtime_service.mark_command_processing(db, command_id, runtime.id)
    return AgentFlowRuntimeResultResponse(ok=True, processed=1)


@router.post("/results", response_model=AgentFlowRuntimeResultResponse)
def submit_results(
    payload: AgentFlowRuntimeResultsRequest,
    runtime: AgentFlowRuntime = Depends(require_runtime_token),
    db: Session = Depends(get_db),
):
    """Runtime submits execution results; the run state machine advances here."""
    execution_service = get_workflow_execution_service(db)
    processed = 0
    for result in payload.results:
        command = runtime_service.get_command(db, result.command_id)
        if not command or command.runtime_id != runtime.id:
            continue
        runtime_service.submit_result(
            db,
            result.command_id,
            result.status,
            result.output,
            result.artifacts,
            result.error,
            result.duration_ms,
        )
        execution_service.handle_command_result(
            result.command_id,
            result.status,
            result.output,
            result.artifacts,
            result.error,
            result.duration_ms,
        )
        processed += 1

    return AgentFlowRuntimeResultResponse(ok=True, processed=processed)
