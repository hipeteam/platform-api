from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowRuntime, AgentFlowWorkspace
from app.schemas.agentflow import (
    AgentFlowWorkspaceCreate, AgentFlowWorkspaceUpdate, AgentFlowWorkspaceResponse,
)


class WorkspaceService:
    def create_workspace(self, db: Session, payload: AgentFlowWorkspaceCreate, runtime_id: Optional[UUID] = None) -> AgentFlowWorkspace:
        if runtime_id is None:
            runtime = (
                db.query(AgentFlowRuntime)
                .order_by(AgentFlowRuntime.created_at.desc())
                .first()
            )
            if runtime is None:
                raise HTTPException(
                    status_code=400,
                    detail="Pair a runtime before creating a workspace",
                )
            runtime_id = runtime.id
        else:
            runtime = db.query(AgentFlowRuntime).filter(AgentFlowRuntime.id == runtime_id).first()
            if runtime is None:
                raise HTTPException(status_code=404, detail="Runtime not found")

        workspace = AgentFlowWorkspace(
            runtime_id=runtime_id,
            name=payload.name,
            path=payload.path,
            git_remote=payload.git_remote,
            default_branch=payload.default_branch,
            is_active=payload.is_active,
        )
        db.add(workspace)
        db.commit()
        db.refresh(workspace)
        return workspace

    def get_workspace(self, db: Session, workspace_id: UUID) -> AgentFlowWorkspace:
        workspace = db.query(AgentFlowWorkspace).filter(AgentFlowWorkspace.id == workspace_id).first()
        if not workspace:
            raise HTTPException(status_code=404, detail="Workspace not found")
        return workspace

    def list_workspaces(self, db: Session) -> List[AgentFlowWorkspace]:
        return db.query(AgentFlowWorkspace).all()

    def update_workspace(
        self, db: Session, workspace_id: UUID, payload: AgentFlowWorkspaceUpdate
    ) -> AgentFlowWorkspace:
        workspace = self.get_workspace(db, workspace_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            setattr(workspace, field, value)
        db.commit()
        db.refresh(workspace)
        return workspace

    def delete_workspace(self, db: Session, workspace_id: UUID) -> None:
        workspace = self.get_workspace(db, workspace_id)
        db.delete(workspace)
        db.commit()


workspace_service = WorkspaceService()