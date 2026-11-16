from pydantic import BaseModel, ConfigDict, Field
from datetime import datetime
from uuid import UUID
from typing import Optional, List, Dict, Any


class AgentFlowRuntimeBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)


class AgentFlowRuntimeCreate(AgentFlowRuntimeBase):
    pass


class AgentFlowRuntimeResponse(AgentFlowRuntimeBase):
    id: UUID
    status: str
    last_heartbeat: Optional[datetime]
    created_at: datetime
    updated_at: datetime
    # Only populated in the response of a freshly paired runtime.
    pairing_token: Optional[str] = None

    model_config = ConfigDict(from_attributes=True)


class AgentFlowRuntimeConnectRequest(BaseModel):
    pairing_token: str = Field(..., min_length=1)


class AgentFlowRuntimeConnectResponse(BaseModel):
    jwt_token: str
    expires_in: int
    runtime_id: UUID


class AgentFlowRuntimeHeartbeatRequest(BaseModel):
    runtime_id: Optional[UUID] = None
    status: str = "connected"
    metadata: Dict[str, Any] = Field(default_factory=dict)


class AgentFlowRuntimeHeartbeatResponse(BaseModel):
    ok: bool = True
    timestamp: datetime
    status: str = "connected"


class AgentFlowRuntimeCommand(BaseModel):
    command_id: UUID
    command_type: str  # "execute_step", "cancel_run"
    payload: Dict[str, Any]


class AgentFlowRuntimeCommandsRequest(BaseModel):
    runtime_id: Optional[UUID] = None
    since: Optional[datetime] = None
    wait_seconds: int = Field(default=20, ge=0, le=55)


class AgentFlowRuntimeCommandsResponse(BaseModel):
    commands: List[AgentFlowRuntimeCommand]
    next_since: Optional[datetime] = None


class AgentFlowRuntimeResultRequest(BaseModel):
    command_id: UUID
    status: str  # "success", "failure", "cancelled"
    output: Optional[str] = None
    artifacts: List[Dict[str, Any]] = Field(default_factory=list)
    error: Optional[str] = None
    duration_ms: Optional[int] = None


class AgentFlowRuntimeResultsRequest(BaseModel):
    results: List[AgentFlowRuntimeResultRequest] = Field(..., min_length=1)


class AgentFlowRuntimeResultResponse(BaseModel):
    ok: bool = True
    processed: int = 0


class AgentFlowAgentBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    description: Optional[str] = None
    role: str = Field(..., min_length=1, max_length=100)
    engine: str = Field(..., min_length=1, max_length=50)
    provider_id: Optional[UUID] = None
    model: Optional[str] = Field(None, max_length=255)
    system_instructions: Optional[str] = None
    capabilities: List[str] = Field(default_factory=list)
    permissions: Dict[str, Any] = Field(default_factory=dict)
    workspace_permissions: Dict[str, Any] = Field(default_factory=dict)
    timeout_seconds: int = Field(default=300, ge=30, le=3600)
    retry_policy: Dict[str, Any] = Field(default_factory=dict)
    enabled: bool = True


class AgentFlowAgentCreate(AgentFlowAgentBase):
    pass


class AgentFlowAgentUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    description: Optional[str] = None
    role: Optional[str] = Field(None, min_length=1, max_length=100)
    engine: Optional[str] = Field(None, min_length=1, max_length=50)
    provider_id: Optional[UUID] = None
    model: Optional[str] = Field(None, max_length=255)
    system_instructions: Optional[str] = None
    capabilities: Optional[List[str]] = None
    permissions: Optional[Dict[str, Any]] = None
    workspace_permissions: Optional[Dict[str, Any]] = None
    timeout_seconds: Optional[int] = Field(None, ge=30, le=3600)
    retry_policy: Optional[Dict[str, Any]] = None
    enabled: Optional[bool] = None


class AgentFlowAgentResponse(AgentFlowAgentBase):
    id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowProviderBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    type: str = Field(..., min_length=1, max_length=50)
    config_schema: Dict[str, Any] = Field(default_factory=dict)
    enabled: bool = True


class AgentFlowProviderCreate(AgentFlowProviderBase):
    pass


class AgentFlowProviderUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    type: Optional[str] = Field(None, min_length=1, max_length=50)
    config_schema: Optional[Dict[str, Any]] = None
    enabled: Optional[bool] = None


class AgentFlowProviderResponse(AgentFlowProviderBase):
    id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowWorkflowBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    mode: str = Field(..., pattern="^(manual|automated)$")
    definition: Dict[str, Any] = Field(..., min_length=1)


class AgentFlowWorkflowCreate(AgentFlowWorkflowBase):
    pass


class AgentFlowWorkflowUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    mode: Optional[str] = Field(None, pattern="^(manual|automated)$")
    definition: Optional[Dict[str, Any]] = None


class AgentFlowWorkflowResponse(AgentFlowWorkflowBase):
    id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowRunBase(BaseModel):
    workflow_id: UUID
    runtime_id: Optional[UUID] = None
    workspace_id: Optional[UUID] = None


class AgentFlowRunCreate(AgentFlowRunBase):
    pass


class AgentFlowRunLaunch(BaseModel):
    runtime_id: Optional[UUID] = None
    workspace_id: Optional[UUID] = None


class AgentFlowRunResponse(AgentFlowRunBase):
    id: UUID
    status: str
    current_step_id: Optional[str]
    input_artifact_ref: Optional[str]
    output_artifact_ref: Optional[str]
    created_at: datetime
    updated_at: datetime
    completed_at: Optional[datetime]

    model_config = ConfigDict(from_attributes=True)


class AgentFlowRunStepBase(BaseModel):
    step_id: str
    agent_id: Optional[UUID] = None


class AgentFlowRunStepResponse(BaseModel):
    id: UUID
    run_id: UUID
    step_id: str
    agent_id: Optional[UUID]
    status: str
    input_artifact_ref: Optional[str]
    output_artifact_ref: Optional[str]
    error_summary: Optional[str]
    started_at: Optional[datetime]
    completed_at: Optional[datetime]
    retry_count: int

    model_config = ConfigDict(from_attributes=True)


class AgentFlowApprovalBase(BaseModel):
    run_id: UUID
    step_id: str
    action: str
    risk_level: str = Field(..., pattern="^(low|medium|high|critical)$")


class AgentFlowApprovalCreate(AgentFlowApprovalBase):
    pass


class AgentFlowApprovalResponse(AgentFlowApprovalBase):
    id: UUID
    status: str
    requested_at: datetime
    resolved_at: Optional[datetime]
    resolved_by: Optional[UUID]
    resolution_note: Optional[str]

    model_config = ConfigDict(from_attributes=True)


class AgentFlowApprovalResolve(BaseModel):
    status: str = Field(..., pattern="^(approved|rejected)$")
    resolution_note: Optional[str] = None


class AgentFlowWorkspaceBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    path: str = Field(..., min_length=1, max_length=500)
    git_remote: Optional[str] = Field(None, max_length=500)
    default_branch: Optional[str] = Field(None, max_length=100)
    is_active: bool = True


class AgentFlowWorkspaceCreate(AgentFlowWorkspaceBase):
    pass


class AgentFlowWorkspaceUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    path: Optional[str] = Field(None, min_length=1, max_length=500)
    git_remote: Optional[str] = Field(None, max_length=500)
    default_branch: Optional[str] = Field(None, max_length=100)
    is_active: Optional[bool] = None


class AgentFlowWorkspaceResponse(AgentFlowWorkspaceBase):
    id: UUID
    runtime_id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowMCPServerBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    transport: str = Field(..., pattern="^(stdio|sse|http)$")
    config: Dict[str, Any]
    enabled: bool = True
    allowed_tools: List[str] = Field(default_factory=list)


class AgentFlowMCPServerCreate(AgentFlowMCPServerBase):
    pass


class AgentFlowMCPServerUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    transport: Optional[str] = Field(None, pattern="^(stdio|sse|http)$")
    config: Optional[Dict[str, Any]] = None
    enabled: Optional[bool] = None
    allowed_tools: Optional[List[str]] = None


class AgentFlowMCPServerResponse(AgentFlowMCPServerBase):
    id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowSkillBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=255)
    description: Optional[str] = None
    version: Optional[str] = Field(None, max_length=50)
    config: Dict[str, Any] = Field(default_factory=dict)
    permissions: Dict[str, Any] = Field(default_factory=dict)
    enabled: bool = True
    source_path: Optional[str] = Field(None, max_length=500)


class AgentFlowSkillCreate(AgentFlowSkillBase):
    pass


class AgentFlowSkillUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=255)
    description: Optional[str] = None
    version: Optional[str] = Field(None, max_length=50)
    config: Optional[Dict[str, Any]] = None
    permissions: Optional[Dict[str, Any]] = None
    enabled: Optional[bool] = None
    source_path: Optional[str] = Field(None, max_length=500)


class AgentFlowSkillResponse(AgentFlowSkillBase):
    id: UUID
    created_at: datetime
    updated_at: datetime

    model_config = ConfigDict(from_attributes=True)


class AgentFlowSettings(BaseModel):
    runtime_pairing_enabled: bool = True
    execution_timeout_default: int = Field(default=300, ge=30, le=3600)
    output_limit_mb_default: int = Field(default=10, ge=1, le=100)
    max_steps_per_workflow: int = Field(default=50, ge=1, le=500)
    max_retries_default: int = Field(default=3, ge=0, le=10)
    artifact_retention_days: int = Field(default=30, ge=1, le=365)


class AgentFlowSettingsUpdate(BaseModel):
    runtime_pairing_enabled: Optional[bool] = None
    execution_timeout_default: Optional[int] = Field(None, ge=30, le=3600)
    output_limit_mb_default: Optional[int] = Field(None, ge=1, le=100)
    max_steps_per_workflow: Optional[int] = Field(None, ge=1, le=500)
    max_retries_default: Optional[int] = Field(None, ge=0, le=10)
    artifact_retention_days: Optional[int] = Field(None, ge=1, le=365)


class AgentFlowSettingsResponse(AgentFlowSettings):
    model_config = ConfigDict(from_attributes=True)


class AgentFlowRunDetailResponse(AgentFlowRunResponse):
    steps: List[AgentFlowRunStepResponse] = Field(default_factory=list)
    approvals: List[AgentFlowApprovalResponse] = Field(default_factory=list)
    workflow: Optional[AgentFlowWorkflowResponse] = None
