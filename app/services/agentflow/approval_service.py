from typing import List, Optional
from uuid import UUID
from datetime import datetime
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowApproval, AgentFlowRun, AgentFlowRunStep
from app.schemas.agentflow import AgentFlowApprovalCreate, AgentFlowApprovalResponse, AgentFlowApprovalResolve


class ApprovalService:
    def create_approval(self, db: Session, payload: AgentFlowApprovalCreate) -> AgentFlowApproval:
        run = db.query(AgentFlowRun).filter(AgentFlowRun.id == payload.run_id).first()
        if not run:
            raise HTTPException(status_code=404, detail="Run not found")

        step = db.query(AgentFlowRunStep).filter(
            AgentFlowRunStep.run_id == payload.run_id,
            AgentFlowRunStep.step_id == payload.step_id
        ).first()
        if not step:
            raise HTTPException(status_code=404, detail="Step not found")

        approval = AgentFlowApproval(
            run_id=payload.run_id,
            step_id=payload.step_id,
            action=payload.action,
            risk_level=payload.risk_level,
            status="pending",
        )
        db.add(approval)
        db.commit()
        db.refresh(approval)
        return approval

    def get_approval(self, db: Session, approval_id: UUID) -> AgentFlowApproval:
        approval = db.query(AgentFlowApproval).filter(AgentFlowApproval.id == approval_id).first()
        if not approval:
            raise HTTPException(status_code=404, detail="Approval not found")
        return approval

    def list_approvals(self, db: Session, run_id: Optional[UUID] = None) -> List[AgentFlowApproval]:
        query = db.query(AgentFlowApproval)
        if run_id:
            query = query.filter(AgentFlowApproval.run_id == run_id)
        return query.order_by(AgentFlowApproval.requested_at.desc()).all()

    def list_pending_approvals(self, db: Session) -> List[AgentFlowApproval]:
        return db.query(AgentFlowApproval).filter(
            AgentFlowApproval.status == "pending"
        ).order_by(AgentFlowApproval.requested_at.asc()).all()

    def resolve_approval(
        self, db: Session, approval_id: UUID, payload: AgentFlowApprovalResolve, resolved_by=None
    ) -> AgentFlowApproval:
        approval = self.get_approval(db, approval_id)

        if approval.status != "pending":
            raise HTTPException(status_code=400, detail=f"Approval already {approval.status}")

        approval.status = payload.status
        approval.resolved_at = datetime.utcnow()
        approval.resolved_by = self._identity_uuid(resolved_by)
        approval.resolution_note = payload.resolution_note

        db.commit()
        db.refresh(approval)

        from app.services.agentflow.execution_service import (
            WorkflowExecutionError,
            get_workflow_execution_service,
        )

        service = get_workflow_execution_service(db)
        try:
            service.resume_after_approval(
                approval.run_id, approval.step_id, payload.status == "approved"
            )
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))

        return approval

    @staticmethod
    def _identity_uuid(identity) -> Optional[UUID]:
        subject = getattr(identity, "subject", identity)
        if isinstance(subject, UUID):
            return subject
        try:
            return UUID(str(subject))
        except (TypeError, ValueError, AttributeError):
            return None



approval_service = ApprovalService()