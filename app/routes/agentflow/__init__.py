from app.routes.agentflow.runtime import router as runtime_router
from app.routes.agentflow.agents import router as agents_router
from app.routes.agentflow.workflows import router as workflows_router
from app.routes.agentflow.runs import router as runs_router
from app.routes.agentflow.runs_realtime import router as runs_realtime_router
from app.routes.agentflow.approvals import router as approvals_router
from app.routes.agentflow.workspaces import router as workspaces_router
from app.routes.agentflow.mcp import router as mcp_router
from app.routes.agentflow.skills import router as skills_router
from app.routes.agentflow.settings import router as settings_router
from app.routes.agentflow.providers import router as providers_router

from fastapi import APIRouter

router = APIRouter(prefix="/admin/agentflow", tags=["agentflow"])

router.include_router(runtime_router)
router.include_router(agents_router)
router.include_router(workflows_router)
router.include_router(runs_router)
router.include_router(runs_realtime_router)
router.include_router(approvals_router)
router.include_router(workspaces_router)
router.include_router(mcp_router)
router.include_router(skills_router)
router.include_router(settings_router)
router.include_router(providers_router)