from fastapi import Depends, HTTPException, status
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.agentflow import AgentFlowRuntime
from app.services.agentflow.runtime_service import runtime_service


runtime_bearer = HTTPBearer(auto_error=False)


def require_runtime_token(
    credentials: HTTPAuthorizationCredentials | None = Depends(runtime_bearer),
    db: Session = Depends(get_db),
) -> AgentFlowRuntime:
    """Authenticate a local AgentFlow runtime using its short-lived JWT."""
    if credentials is None or not credentials.credentials:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Missing runtime token",
            headers={"WWW-Authenticate": "Bearer"},
        )
    return runtime_service.authenticate_runtime_token(db, credentials.credentials)
