from typing import Optional, List, Tuple
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException
from datetime import datetime, timedelta, timezone
import hashlib
import secrets
import time

import jwt

from app.config.settings import settings
from app.models.agentflow import (
    AgentFlowRuntime,
    AgentFlowRuntimeCommand,
    RuntimeCommandStatus,
)
from app.schemas.agentflow import AgentFlowRuntimeCreate
from app.utils.datetime import utc_now_naive

RUNTIME_SCOPE = "agentflow:runtime"
RUNTIME_TOKEN_TTL_SECONDS = 15 * 60
RUNTIME_HEARTBEAT_TIMEOUT_SECONDS = 120
_DEV_FALLBACK_SECRET = "agentflow-local-dev-runtime-secret"


def _jwt_secret() -> str:
    secret = (
        getattr(settings, "agentflow_runtime_jwt_secret", None)
        or getattr(settings, "scheduler_secret", None)
        or getattr(settings, "faction_survival_ticket_secret", None)
    )
    if not secret:
        if settings.app_env.lower() == "production":
            raise HTTPException(
                status_code=503,
                detail="AgentFlow runtime signing secret is not configured",
            )
        return _DEV_FALLBACK_SECRET
    return secret


def _hash(value: str) -> str:
    return hashlib.sha256(value.encode()).hexdigest()


class RuntimeService:
    # ------------------------------------------------------------------
    # Admin-side runtime management
    # ------------------------------------------------------------------
    def create_runtime(self, db: Session, payload: AgentFlowRuntimeCreate) -> AgentFlowRuntime:
        pairing_token = secrets.token_urlsafe(32)
        runtime = AgentFlowRuntime(
            name=payload.name,
            pairing_token_hash=_hash(pairing_token),
            status="pending",
        )
        db.add(runtime)
        db.commit()
        db.refresh(runtime)
        # Transient attribute, only returned once, never persisted in plain text.
        runtime.pairing_token = pairing_token  # type: ignore[attr-defined]
        return runtime

    def get_runtime(self, db: Session, runtime_id: UUID) -> AgentFlowRuntime:
        runtime = db.query(AgentFlowRuntime).filter(AgentFlowRuntime.id == runtime_id).first()
        if not runtime:
            raise HTTPException(status_code=404, detail="Runtime not found")
        return runtime

    def get_runtime_status(self, db: Session, runtime_id: Optional[UUID] = None) -> AgentFlowRuntime:
        self.expire_stale_runtimes(db)
        if runtime_id:
            return self.get_runtime(db, runtime_id)

        runtime = (
            db.query(AgentFlowRuntime)
            .order_by(AgentFlowRuntime.created_at.desc())
            .first()
        )
        if runtime:
            return runtime

        # No runtime has been paired yet: return a stable synthetic placeholder so the
        # Admin UI can render a "not paired" state instead of failing.
        now = utc_now_naive()
        return AgentFlowRuntime(
            id=UUID("00000000-0000-0000-0000-000000000000"),
            name="local-windows",
            pairing_token_hash="",
            status="disconnected",
            last_heartbeat=None,
            jwt_token_hash=None,
            created_at=now,
            updated_at=now,
        )

    def list_runtimes(self, db: Session) -> List[AgentFlowRuntime]:
        self.expire_stale_runtimes(db)
        return db.query(AgentFlowRuntime).order_by(AgentFlowRuntime.created_at.desc()).all()

    def delete_runtime(self, db: Session, runtime_id: UUID) -> None:
        runtime = self.get_runtime(db, runtime_id)
        db.delete(runtime)
        db.commit()

    def expire_stale_runtimes(
        self,
        db: Session,
        timeout_seconds: int = RUNTIME_HEARTBEAT_TIMEOUT_SECONDS,
    ) -> int:
        threshold = utc_now_naive() - timedelta(seconds=timeout_seconds)
        stale = (
            db.query(AgentFlowRuntime)
            .filter(
                AgentFlowRuntime.status == "connected",
                AgentFlowRuntime.last_heartbeat.isnot(None),
                AgentFlowRuntime.last_heartbeat < threshold,
            )
            .all()
        )
        for runtime in stale:
            runtime.status = "disconnected"
        if stale:
            db.commit()
        return len(stale)

    # ------------------------------------------------------------------
    # Runtime protocol
    # ------------------------------------------------------------------
    def connect_runtime(self, db: Session, pairing_token: str) -> Tuple[str, int, UUID]:
        """Validate a pairing token and issue/refresh a short-lived runtime JWT."""
        runtime = (
            db.query(AgentFlowRuntime)
            .filter(AgentFlowRuntime.pairing_token_hash == _hash(pairing_token))
            .first()
        )
        if not runtime:
            raise HTTPException(status_code=401, detail="Invalid pairing token")
        if runtime.status == "revoked":
            raise HTTPException(status_code=403, detail="Runtime pairing has been revoked")

        expires_in = RUNTIME_TOKEN_TTL_SECONDS
        now = utc_now_naive()
        issued_at = datetime.now(timezone.utc)
        payload = {
            "sub": str(runtime.id),
            "scope": RUNTIME_SCOPE,
            "iss": "devnexus-agentflow",
            "iat": int(issued_at.timestamp()),
            "exp": int((issued_at + timedelta(seconds=expires_in)).timestamp()),
            "jti": secrets.token_hex(8),
        }
        token = jwt.encode(payload, _jwt_secret(), algorithm="HS256")

        runtime.status = "connected"
        runtime.jwt_token_hash = _hash(token)
        runtime.last_heartbeat = now
        db.commit()
        db.refresh(runtime)
        return token, expires_in, runtime.id

    def authenticate_runtime_token(self, db: Session, token: str) -> AgentFlowRuntime:
        try:
            payload = jwt.decode(
                token,
                _jwt_secret(),
                algorithms=["HS256"],
                options={"require": ["exp", "sub", "scope"]},
            )
        except jwt.PyJWTError:
            raise HTTPException(status_code=401, detail="Invalid or expired runtime token")

        if payload.get("scope") != RUNTIME_SCOPE:
            raise HTTPException(status_code=403, detail="Runtime token scope is invalid")

        try:
            runtime_id = UUID(str(payload.get("sub")))
        except (TypeError, ValueError):
            raise HTTPException(status_code=401, detail="Invalid runtime token subject")

        runtime = db.query(AgentFlowRuntime).filter(AgentFlowRuntime.id == runtime_id).first()
        if not runtime:
            raise HTTPException(status_code=401, detail="Runtime no longer exists")
        if runtime.status == "revoked":
            raise HTTPException(status_code=403, detail="Runtime pairing has been revoked")
        if runtime.jwt_token_hash != _hash(token):
            # Token was superseded by a newer pairing/refresh.
            raise HTTPException(status_code=401, detail="Runtime token has been replaced")
        return runtime

    def heartbeat_runtime(
        self,
        db: Session,
        runtime: AgentFlowRuntime,
        status_value: str = "connected",
        metadata: Optional[dict] = None,
    ) -> dict:
        now = utc_now_naive()
        runtime.status = status_value if status_value in {"connected", "idle"} else "connected"
        runtime.last_heartbeat = now
        db.commit()
        return {
            "ok": True,
            "timestamp": now,
            "status": runtime.status,
        }

    def create_command(
        self,
        db: Session,
        runtime_id: UUID,
        step_id: UUID,
        command_type: str,
        payload: dict,
    ) -> AgentFlowRuntimeCommand:
        command = AgentFlowRuntimeCommand(
            runtime_id=runtime_id,
            step_id=step_id,
            command_type=command_type,
            payload_json=payload,
            status=RuntimeCommandStatus.PENDING,
        )
        db.add(command)
        db.commit()
        db.refresh(command)
        return command

    def get_pending_commands(
        self,
        db: Session,
        runtime_id: UUID,
        since: Optional[datetime] = None,
        wait_seconds: int = 0,
    ) -> List[dict]:
        """Long-poll for pending commands for a runtime.

        The wait loop runs in a worker thread (sync route), never on the event loop.
        """
        deadline = time.monotonic() + max(0, min(wait_seconds, 55))
        while True:
            query = db.query(AgentFlowRuntimeCommand).filter(
                AgentFlowRuntimeCommand.runtime_id == runtime_id,
                AgentFlowRuntimeCommand.status == RuntimeCommandStatus.PENDING,
            )
            if since:
                query = query.filter(AgentFlowRuntimeCommand.created_at > since)
            commands = query.order_by(AgentFlowRuntimeCommand.created_at).limit(20).all()
            if commands or time.monotonic() >= deadline:
                break
            db.expire_all()
            time.sleep(0.5)

        return [
            {
                "command_id": cmd.id,
                "command_type": cmd.command_type,
                "payload": cmd.payload_json or {},
            }
            for cmd in commands
        ]

    def mark_command_processing(
        self, db: Session, command_id: UUID, runtime_id: UUID
    ) -> AgentFlowRuntimeCommand:
        command = (
            db.query(AgentFlowRuntimeCommand)
            .filter(
                AgentFlowRuntimeCommand.id == command_id,
                AgentFlowRuntimeCommand.runtime_id == runtime_id,
            )
            .first()
        )
        if not command:
            raise HTTPException(status_code=404, detail="Command not found")
        if command.status == RuntimeCommandStatus.PENDING:
            command.status = RuntimeCommandStatus.PROCESSING
            command.started_at = utc_now_naive()
            db.commit()
            db.refresh(command)
        return command

    def get_command(self, db: Session, command_id: UUID) -> Optional[AgentFlowRuntimeCommand]:
        return (
            db.query(AgentFlowRuntimeCommand)
            .filter(AgentFlowRuntimeCommand.id == command_id)
            .first()
        )

    def submit_result(
        self,
        db: Session,
        command_id: UUID,
        status_value: str,
        output: Optional[str],
        artifacts: list,
        error: Optional[str],
        duration_ms: Optional[int],
    ) -> AgentFlowRuntimeCommand:
        command = self.get_command(db, command_id)
        if not command:
            raise HTTPException(status_code=404, detail="Command not found")

        if command.status in (RuntimeCommandStatus.COMPLETED, RuntimeCommandStatus.FAILED):
            # Idempotent: a retried submit must not corrupt the run state machine.
            return command

        now = utc_now_naive()
        if status_value == "success":
            command.status = RuntimeCommandStatus.COMPLETED
            command.result_json = {
                "output": output,
                "artifacts": artifacts,
                "duration_ms": duration_ms,
            }
        elif status_value == "cancelled":
            command.status = RuntimeCommandStatus.CANCELLED
            command.error = error
        else:
            command.status = RuntimeCommandStatus.FAILED
            command.error = error
            command.result_json = {"output": output, "artifacts": artifacts}

        command.completed_at = now
        db.commit()
        db.refresh(command)
        return command

    def cancel_pending_commands(self, db: Session, step_id: UUID) -> None:
        commands = (
            db.query(AgentFlowRuntimeCommand)
            .filter(
                AgentFlowRuntimeCommand.step_id == step_id,
                AgentFlowRuntimeCommand.status.in_(
                    [RuntimeCommandStatus.PENDING, RuntimeCommandStatus.PROCESSING]
                ),
            )
            .all()
        )
        for command in commands:
            command.status = RuntimeCommandStatus.CANCELLED
        if commands:
            db.commit()


runtime_service = RuntimeService()
