import hmac
from datetime import datetime, timezone

from fastapi import APIRouter, HTTPException, Request

from app.services.realtime_scheduler import RealtimeScheduler

router = APIRouter(prefix="/api", tags=["Realtime operations"])


@router.post("/scheduler/event-wake")
def scheduler_event_wake(request: Request) -> dict:
    secret = request.app.state.settings.scheduler_secret
    if (
        not secret
        or len(secret) < 32
        or "placeholder" in secret.lower()
    ):
        raise HTTPException(status_code=503, detail="Realtime scheduler is not configured")

    authorization = request.headers.get("authorization", "")
    bearer_token = authorization[7:] if authorization.startswith("Bearer ") else ""
    supplied_secret = bearer_token or request.headers.get("x-scheduler-secret", "")
    if not hmac.compare_digest(supplied_secret.encode("utf-8"), secret.encode("utf-8")):
        raise HTTPException(status_code=401, detail="Unauthorized")

    return {
        "success": True,
        "result": request.app.state.realtime_scheduler.handle_scheduler_trigger(),
    }


@router.get("/scheduler/status")
def scheduler_status(request: Request) -> dict:
    scheduler: RealtimeScheduler = request.app.state.realtime_scheduler
    return scheduler.get_status()


@router.post("/admin/wake")
def admin_wake(request: Request) -> dict:
    api_key = request.app.state.settings.admin_api_key
    if not api_key or len(api_key) < 32 or "placeholder" in api_key.lower():
        raise HTTPException(status_code=503, detail="Realtime admin wake is not configured")

    authorization = request.headers.get("authorization", "")
    bearer_token = authorization[7:] if authorization.startswith("Bearer ") else ""
    supplied_key = request.headers.get("x-admin-key", "") or bearer_token
    if not hmac.compare_digest(supplied_key.encode("utf-8"), api_key.encode("utf-8")):
        raise HTTPException(status_code=401, detail="Unauthorized")

    return {
        "success": True,
        "status": "READY",
    }


@router.post("/realtime/wake")
def realtime_wake() -> dict:
    return {
        "status": "READY",
        "timestamp": datetime.now(timezone.utc).isoformat(),
    }
