from sqlalchemy import (
    Column, String, DateTime, Boolean, Integer, Text, JSON,
    ForeignKey, Index, Uuid, Enum as SQLEnum
)
from sqlalchemy.orm import relationship
from sqlalchemy.sql import func, true
import enum
import uuid

from app.database.base import Base


def _uuid_pk() -> Column:
    """Primary key that also works on SQLite (used by the test suite)."""
    return Column(
        Uuid(as_uuid=True),
        primary_key=True,
        default=uuid.uuid4,
        server_default=func.gen_random_uuid(),
    )


class RuntimeCommandStatus(str, enum.Enum):
    PENDING = "pending"
    PROCESSING = "processing"
    COMPLETED = "completed"
    FAILED = "failed"
    CANCELLED = "cancelled"


class AgentFlowRuntimeCommand(Base):
    __tablename__ = "agentflow_runtime_commands"
    __table_args__ = (
        Index("ix_agentflow_runtime_command_runtime_id", "runtime_id"),
        Index("ix_agentflow_runtime_command_status", "status"),
        Index("ix_agentflow_runtime_command_step_id", "step_id"),
    )

    id = _uuid_pk()
    runtime_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_runtimes.id", ondelete="CASCADE"), nullable=False)
    step_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_run_steps.id", ondelete="CASCADE"), nullable=False)
    command_type = Column(String(50), nullable=False, default="execute_step")
    payload_json = Column(JSON, nullable=False)
    status = Column(SQLEnum(RuntimeCommandStatus), nullable=False, default=RuntimeCommandStatus.PENDING)
    result_json = Column(JSON, nullable=True)
    error = Column(Text, nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    started_at = Column(DateTime(timezone=True), nullable=True)
    completed_at = Column(DateTime(timezone=True), nullable=True)

    runtime = relationship("AgentFlowRuntime")
    step = relationship("AgentFlowRunStep")


class AgentFlowRuntime(Base):
    __tablename__ = "agentflow_runtimes"
    __table_args__ = (
        Index("ix_agentflow_runtime_status", "status"),
    )

    id = _uuid_pk()
    name = Column(String(255), nullable=False)
    pairing_token_hash = Column(String(64), nullable=False, unique=True, index=True)
    status = Column(String(50), nullable=False, default="disconnected", server_default="disconnected")
    last_heartbeat = Column(DateTime(timezone=True), nullable=True)
    jwt_token_hash = Column(String(64), nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())


class AgentFlowAgent(Base):
    __tablename__ = "agentflow_agents"
    __table_args__ = (
        Index("ix_agentflow_agent_role", "role"),
        Index("ix_agentflow_agent_enabled", "enabled"),
    )

    id = _uuid_pk()
    name = Column(String(255), nullable=False)
    description = Column(Text, nullable=True)
    role = Column(String(100), nullable=False)
    engine = Column(String(50), nullable=False)
    provider_id = Column(Uuid(as_uuid=True), nullable=True)
    model = Column(String(255), nullable=True)
    system_instructions = Column(Text, nullable=True)
    capabilities_json = Column(JSON, nullable=False, default=list)
    permissions_json = Column(JSON, nullable=False, default=dict)
    workspace_permissions_json = Column(JSON, nullable=False, default=dict)
    timeout_seconds = Column(Integer, nullable=False, default=300)
    retry_policy_json = Column(JSON, nullable=False, default=dict)
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    # API-facing aliases for the *_json storage columns.
    @property
    def capabilities(self):
        return self.capabilities_json or []

    @property
    def permissions(self):
        return self.permissions_json or {}

    @property
    def workspace_permissions(self):
        return self.workspace_permissions_json or {}

    @property
    def retry_policy(self):
        return self.retry_policy_json or {}


class AgentFlowProvider(Base):
    __tablename__ = "agentflow_providers"
    __table_args__ = (
        Index("ix_agentflow_provider_type", "type"),
        Index("ix_agentflow_provider_enabled", "enabled"),
    )

    id = _uuid_pk()
    name = Column(String(255), nullable=False, unique=True, index=True)
    type = Column(String(50), nullable=False)
    config_schema_json = Column(JSON, nullable=False, default=dict)
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    @property
    def config_schema(self):
        return self.config_schema_json or {}


class AgentFlowWorkflow(Base):
    __tablename__ = "agentflow_workflows"

    id = _uuid_pk()
    name = Column(String(255), nullable=False)
    mode = Column(String(20), nullable=False)
    definition_json = Column(JSON, nullable=False)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    @property
    def definition(self):
        return self.definition_json or {}


class AgentFlowRun(Base):
    __tablename__ = "agentflow_runs"
    __table_args__ = (
        Index("ix_agentflow_run_workflow_id", "workflow_id"),
        Index("ix_agentflow_run_status", "status"),
        Index("ix_agentflow_run_runtime_id", "runtime_id"),
    )

    id = _uuid_pk()
    workflow_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_workflows.id", ondelete="CASCADE"), nullable=False)
    runtime_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_runtimes.id", ondelete="SET NULL"), nullable=True)
    workspace_id = Column(Uuid(as_uuid=True), nullable=True)
    status = Column(String(50), nullable=False, default="pending", server_default="pending")
    current_step_id = Column(String(255), nullable=True)
    input_artifact_ref = Column(Text, nullable=True)
    output_artifact_ref = Column(Text, nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())
    completed_at = Column(DateTime(timezone=True), nullable=True)

    workflow = relationship("AgentFlowWorkflow")
    runtime = relationship("AgentFlowRuntime")


class AgentFlowRunStep(Base):
    __tablename__ = "agentflow_run_steps"
    __table_args__ = (
        Index("ix_agentflow_run_step_run_id", "run_id"),
        Index("ix_agentflow_run_step_status", "status"),
    )

    id = _uuid_pk()
    run_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_runs.id", ondelete="CASCADE"), nullable=False)
    step_id = Column(String(255), nullable=False)
    agent_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_agents.id", ondelete="SET NULL"), nullable=True)
    status = Column(String(50), nullable=False, default="pending")
    input_artifact_ref = Column(Text, nullable=True)
    output_artifact_ref = Column(Text, nullable=True)
    error_summary = Column(Text, nullable=True)
    started_at = Column(DateTime(timezone=True), nullable=True)
    completed_at = Column(DateTime(timezone=True), nullable=True)
    retry_count = Column(Integer, nullable=False, default=0)

    run = relationship("AgentFlowRun")
    agent = relationship("AgentFlowAgent")


class AgentFlowApproval(Base):
    __tablename__ = "agentflow_approvals"
    __table_args__ = (
        Index("ix_agentflow_approval_run_id", "run_id"),
        Index("ix_agentflow_approval_status", "status"),
    )

    id = _uuid_pk()
    run_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_runs.id", ondelete="CASCADE"), nullable=False)
    step_id = Column(String(255), nullable=False)
    action = Column(String(100), nullable=False)
    risk_level = Column(String(20), nullable=False)
    status = Column(String(20), nullable=False, default="pending")
    requested_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    resolved_at = Column(DateTime(timezone=True), nullable=True)
    resolved_by = Column(Uuid(as_uuid=True), nullable=True)
    resolution_note = Column(Text, nullable=True)

    run = relationship("AgentFlowRun")


class AgentFlowWorkspace(Base):
    __tablename__ = "agentflow_workspaces"
    __table_args__ = (
        Index("ix_agentflow_workspace_runtime_id", "runtime_id"),
        Index("ix_agentflow_workspace_active", "is_active"),
    )

    id = _uuid_pk()
    runtime_id = Column(Uuid(as_uuid=True), ForeignKey("agentflow_runtimes.id", ondelete="CASCADE"), nullable=False)
    name = Column(String(255), nullable=False)
    path = Column(String(500), nullable=False)
    git_remote = Column(String(500), nullable=True)
    default_branch = Column(String(100), nullable=True)
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    runtime = relationship("AgentFlowRuntime")


class AgentFlowMCPServer(Base):
    __tablename__ = "agentflow_mcp_servers"
    __table_args__ = (
        Index("ix_agentflow_mcp_enabled", "enabled"),
    )

    id = _uuid_pk()
    name = Column(String(255), nullable=False)
    transport = Column(String(20), nullable=False)
    config_json = Column(JSON, nullable=False)
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    allowed_tools_json = Column(JSON, nullable=False, default=list)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    @property
    def config(self):
        return self.config_json or {}

    @property
    def allowed_tools(self):
        return self.allowed_tools_json or []


class AgentFlowSkill(Base):
    __tablename__ = "agentflow_skills"
    __table_args__ = (
        Index("ix_agentflow_skill_enabled", "enabled"),
    )

    id = _uuid_pk()
    name = Column(String(255), nullable=False)
    description = Column(Text, nullable=True)
    version = Column(String(50), nullable=True)
    config_json = Column(JSON, nullable=False, default=dict)
    permissions_json = Column(JSON, nullable=False, default=dict)
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    source_path = Column(String(500), nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

    @property
    def config(self):
        return self.config_json or {}

    @property
    def permissions(self):
        return self.permissions_json or {}


class AgentFlowSetting(Base):
    """Key/value store for AgentFlow module settings (persisted control-plane config)."""

    __tablename__ = "agentflow_settings"

    id = _uuid_pk()
    key = Column(String(100), nullable=False, unique=True, index=True)
    value_json = Column(JSON, nullable=False, default=dict)
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())

