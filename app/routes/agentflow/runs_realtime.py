from typing import AsyncGenerator, List, Optional
from uuid import UUID

from fastapi import APIRouter, Depends, Query, Request, WebSocket, WebSocketDisconnect
from fastapi.responses import StreamingResponse
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.agentflow import AgentFlowRun
from app.services.ai_hub.security import AuthenticatedIdentity, require_ai_hub_admin
from app.services.agentflow.realtime import (
    connected_event,
    run_event_manager,
    sse_frame,
    sse_keepalive,
)

router = APIRouter(prefix="/runs", tags=["agentflow-runs-realtime"])


def _assert_runs_exist(db: Session, run_ids: List[UUID]) -> None:
    for run_id in run_ids:
        exists = (
            db.query(AgentFlowRun.id)
            .filter(AgentFlowRun.id == run_id)
            .first()
        )
        if not exists:
            raise ValueError("Run not found")


def _ws_admin_identity(websocket: WebSocket) -> AuthenticatedIdentity:
    """Authenticate a WebSocket using the AI Hub session cookie or bearer token.

    WebSocket routes cannot use ``Request``-based dependencies, so the identity
    verifier is invoked directly against the websocket connection.
    """
    verifier = getattr(websocket.app.state, "ai_hub_identity_verifier", None)
    if verifier is None:
        raise WebSocketDisconnect(code=4401, reason="Authentication not configured")

    app_settings = getattr(websocket.app.state, "settings", None)
    cookie_names = (
        getattr(app_settings, "session_cookie_name", "devnexus_session"),
        getattr(app_settings, "ai_hub_session_cookie_name", "ai_hub_session"),
    )
    token = None
    header = websocket.headers.get("Authorization", "")
    scheme, _, header_token = header.partition(" ")
    if scheme.lower() == "bearer" and header_token.strip():
        token = header_token.strip()
    if not token:
        for cookie_name in cookie_names:
            if websocket.cookies.get(cookie_name):
                token = websocket.cookies[cookie_name]
                break
    if not token:
        raise WebSocketDisconnect(code=4401, reason="Authentication required")

    try:
        identity = verifier.verify(token, websocket)  # type: ignore[arg-type]
    except Exception:
        raise WebSocketDisconnect(code=4401, reason="Invalid session")

    roles = {role.lower() for role in identity.roles}
    if not roles.intersection({"admin", "owner"}) and "ai_hub:admin" not in identity.scopes:
        raise WebSocketDisconnect(code=4403, reason="AI Hub admin access required")
    return identity


@router.websocket("/{run_id}/events")
async def run_events_websocket(
    websocket: WebSocket,
    run_id: UUID,
    db: Session = Depends(get_db),
):
    try:
        _ws_admin_identity(websocket)
        _assert_runs_exist(db, [run_id])
    except WebSocketDisconnect as exc:
        await websocket.close(code=exc.code, reason=exc.reason)
        return
    except ValueError:
        await websocket.close(code=4404, reason="Run not found")
        return

    conn_id = await run_event_manager.connect(websocket, [run_id])
    try:
        await run_event_manager.run_connection_loop(conn_id)
    finally:
        run_event_manager.disconnect(conn_id)


@router.websocket("/events")
async def runs_events_websocket(
    websocket: WebSocket,
    run_ids: Optional[str] = Query(default=None),
    db: Session = Depends(get_db),
):
    parsed: List[UUID] = []
    for raw in (run_ids or "").split(","):
        raw = raw.strip()
        if not raw:
            continue
        try:
            parsed.append(UUID(raw))
        except ValueError:
            await websocket.close(code=4400, reason="Invalid run id")
            return

    try:
        _ws_admin_identity(websocket)
        _assert_runs_exist(db, parsed)
    except WebSocketDisconnect as exc:
        await websocket.close(code=exc.code, reason=exc.reason)
        return
    except ValueError:
        await websocket.close(code=4404, reason="Run not found")
        return

    conn_id = await run_event_manager.connect(websocket, parsed)
    try:
        await run_event_manager.run_connection_loop(conn_id)
    finally:
        run_event_manager.disconnect(conn_id)


async def _sse_event_generator(
    run_ids: List[UUID], request: Request
) -> AsyncGenerator[str, None]:
    conn_id = run_event_manager.subscribe_sse(run_ids)
    try:
        yield sse_frame(connected_event(run_ids))
        while True:
            if await request.is_disconnected():
                break
            payload = await run_event_manager.next_sse_event(conn_id, timeout=30.0)
            if payload is None:
                break
            yield payload if payload else sse_keepalive()
    finally:
        run_event_manager.unsubscribe_sse(conn_id)


@router.get("/{run_id}/events/stream")
async def run_events_sse(
    run_id: UUID,
    request: Request,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    _assert_runs_exist(db, [run_id])
    return StreamingResponse(
        _sse_event_generator([run_id], request),
        media_type="text/event-stream",
        headers={
            "Cache-Control": "no-cache",
            "Connection": "keep-alive",
            "X-Accel-Buffering": "no",
        },
    )


@router.get("/events/stream")
async def runs_events_sse(
    request: Request,
    run_ids: Optional[str] = Query(default=None),
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    parsed: List[UUID] = []
    for raw in (run_ids or "").split(","):
        raw = raw.strip()
        if raw:
            parsed.append(UUID(raw))
    _assert_runs_exist(db, parsed)
    return StreamingResponse(
        _sse_event_generator(parsed, request),
        media_type="text/event-stream",
        headers={
            "Cache-Control": "no-cache",
            "Connection": "keep-alive",
            "X-Accel-Buffering": "no",
        },
    )
