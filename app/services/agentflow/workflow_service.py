from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException, status

from app.models.agentflow import AgentFlowWorkflow
from app.schemas.agentflow import (
    AgentFlowWorkflowCreate, AgentFlowWorkflowUpdate, AgentFlowWorkflowResponse,
)


class WorkflowService:
    def create_workflow(self, db: Session, payload: AgentFlowWorkflowCreate) -> AgentFlowWorkflow:
        workflow = AgentFlowWorkflow(
            name=payload.name,
            mode=payload.mode,
            definition_json=payload.definition,
        )
        db.add(workflow)
        db.commit()
        db.refresh(workflow)
        return workflow

    def get_workflow(self, db: Session, workflow_id: UUID) -> AgentFlowWorkflow:
        workflow = db.query(AgentFlowWorkflow).filter(AgentFlowWorkflow.id == workflow_id).first()
        if not workflow:
            raise HTTPException(status_code=404, detail="Workflow not found")
        return workflow

    def list_workflows(self, db: Session) -> List[AgentFlowWorkflow]:
        return db.query(AgentFlowWorkflow).all()

    def update_workflow(
        self, db: Session, workflow_id: UUID, payload: AgentFlowWorkflowUpdate
    ) -> AgentFlowWorkflow:
        workflow = self.get_workflow(db, workflow_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            if field == "definition":
                workflow.definition_json = value
            else:
                setattr(workflow, field, value)
        db.commit()
        db.refresh(workflow)
        return workflow

    def delete_workflow(self, db: Session, workflow_id: UUID) -> None:
        workflow = self.get_workflow(db, workflow_id)
        db.delete(workflow)
        db.commit()


workflow_service = WorkflowService()