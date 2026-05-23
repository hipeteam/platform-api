from pydantic import BaseModel
from fastapi import APIRouter, HTTPException, status


router = APIRouter(prefix="/automation-playground", tags=["automation-playground"])


class PlaygroundUser(BaseModel):
    id: str
    name: str
    email: str
    status: str
    role: str


class Organization(BaseModel):
    id: str
    name: str
    plan: str
    owner: str


class Project(BaseModel):
    id: str
    name: str
    organization_id: str
    owner_id: str
    status: str


class ProjectMember(BaseModel):
    id: str
    project_id: str
    email: str
    role: str
    status: str


class Approval(BaseModel):
    id: str
    title: str
    project_id: str
    requester: str
    status: str


class DemoFile(BaseModel):
    id: str
    name: str
    project_id: str
    status: str
    owner: str


class AuditLog(BaseModel):
    id: str
    time: str
    action: str
    target: str


class LoginRequest(BaseModel):
    email: str
    password: str


class LoginResponse(BaseModel):
    success: bool
    user: PlaygroundUser | None = None
    message: str


class UserCreateRequest(BaseModel):
    name: str
    email: str
    role: str = "Viewer"


class OrganizationCreateRequest(BaseModel):
    name: str
    plan: str


class ProjectCreateRequest(BaseModel):
    name: str
    organization_id: str
    owner_id: str


class InvitationRequest(BaseModel):
    email: str
    role: str


class ApprovalRequest(BaseModel):
    title: str


class FileUploadRequest(BaseModel):
    name: str
    project_id: str


def slug(value: str) -> str:
    return "".join(char.lower() if char.isalnum() else "-" for char in value).strip("-") or "item"


USERS = [
    PlaygroundUser(id="u001", name="Alice Tanaka", email="admin@example.com", status="Active", role="Admin"),
    PlaygroundUser(id="u002", name="Bob Sato", email="bob@example.com", status="Invited", role="Editor"),
    PlaygroundUser(id="u003", name="Charlie Suzuki", email="charlie@example.com", status="Suspended", role="Viewer"),
]

ORGANIZATIONS = [
    Organization(id="org-001", name="SPlus QA Lab", plan="Enterprise", owner="Alice Tanaka"),
    Organization(id="org-002", name="Couix Demo Org", plan="Team", owner="Bob Sato"),
]

PROJECTS = [
    Project(id="prj-001", name="Playwright Migration", organization_id="org-001", owner_id="u001", status="Active"),
    Project(id="prj-002", name="Selector Mapping Pilot", organization_id="org-002", owner_id="u002", status="Planning"),
]

MEMBERS = [
    ProjectMember(id="mem-001", project_id="prj-001", email="admin@example.com", role="Owner", status="Active"),
    ProjectMember(id="mem-002", project_id="prj-002", email="bob@example.com", role="Editor", status="Active"),
]

APPROVALS = [
    Approval(id="apv-001", title="Request access to QA Dashboard", project_id="prj-001", requester="Alice Tanaka", status="Pending"),
    Approval(id="apv-002", title='Publish file "release-note.pdf"', project_id="prj-002", requester="Bob Sato", status="Pending"),
]

FILES = [
    DemoFile(id="file-001", name="release-note.pdf", project_id="prj-001", status="Draft", owner="Alice Tanaka"),
    DemoFile(id="file-002", name="public-guide.pdf", project_id="prj-002", status="Published", owner="Bob Sato"),
]

AUDIT_LOGS = [
    AuditLog(id="log-001", time="2026-05-01 09:00", action="User invited", target="bob@example.com"),
    AuditLog(id="log-002", time="2026-05-02 10:30", action="Project created", target="Playwright Migration"),
    AuditLog(id="log-003", time="2026-05-03 14:15", action="File published", target="public-guide.pdf"),
]


def add_audit(action: str, target: str) -> None:
    AUDIT_LOGS.append(
        AuditLog(
            id=f"log-{len(AUDIT_LOGS) + 1:03}",
            time=f"2026-05-23 12:{len(AUDIT_LOGS) + 10:02}",
            action=action,
            target=target,
        )
    )


def find_item(items, item_id: str, detail: str):
    for item in items:
        if item.id == item_id:
            return item
    raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail=detail)


@router.post("/login", response_model=LoginResponse)
def login_to_playground(payload: LoginRequest):
    if payload.email == "admin@example.com" and payload.password == "Password123":
        return LoginResponse(success=True, user=USERS[0], message="Login successful")
    raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid email or password")


@router.get("/users", response_model=list[PlaygroundUser])
def list_playground_users():
    return USERS


@router.get("/users/{user_id}", response_model=PlaygroundUser)
def get_playground_user(user_id: str):
    return find_item(USERS, user_id, "Playground user not found")


@router.post("/users", response_model=PlaygroundUser, status_code=status.HTTP_201_CREATED)
def create_playground_user(payload: UserCreateRequest):
    user = PlaygroundUser(id=f"u-{slug(payload.email)}", name=payload.name, email=payload.email, status="Invited", role=payload.role)
    USERS.append(user)
    add_audit("User invited", payload.email)
    return user


@router.get("/organizations", response_model=list[Organization])
def list_organizations():
    return ORGANIZATIONS


@router.post("/organizations", response_model=Organization, status_code=status.HTTP_201_CREATED)
def create_organization(payload: OrganizationCreateRequest):
    organization = Organization(id=f"org-{slug(payload.name)}", name=payload.name, plan=payload.plan, owner="Alice Tanaka")
    ORGANIZATIONS.append(organization)
    add_audit("Organization created", payload.name)
    return organization


@router.get("/organizations/{organization_id}", response_model=Organization)
def get_organization(organization_id: str):
    return find_item(ORGANIZATIONS, organization_id, "Organization not found")


@router.get("/projects", response_model=list[Project])
def list_projects():
    return PROJECTS


@router.post("/projects", response_model=Project, status_code=status.HTTP_201_CREATED)
def create_project(payload: ProjectCreateRequest):
    project = Project(
        id=f"prj-{slug(payload.name)}",
        name=payload.name,
        organization_id=payload.organization_id,
        owner_id=payload.owner_id,
        status="Active",
    )
    PROJECTS.append(project)
    add_audit("Project created", payload.name)
    return project


@router.get("/projects/{project_id}", response_model=Project)
def get_project(project_id: str):
    return find_item(PROJECTS, project_id, "Project not found")


@router.get("/projects/{project_id}/members", response_model=list[ProjectMember])
def list_project_members(project_id: str):
    find_item(PROJECTS, project_id, "Project not found")
    return [member for member in MEMBERS if member.project_id == project_id]


@router.post("/projects/{project_id}/invitations", response_model=ProjectMember, status_code=status.HTTP_201_CREATED)
def create_project_invitation(project_id: str, payload: InvitationRequest):
    find_item(PROJECTS, project_id, "Project not found")
    member = ProjectMember(id=f"mem-{slug(payload.email)}", project_id=project_id, email=payload.email, role=payload.role, status="Invited")
    MEMBERS.append(member)
    add_audit("User invited", payload.email)
    return member


@router.post("/projects/{project_id}/approval-request", response_model=Approval, status_code=status.HTTP_201_CREATED)
def create_approval_request(project_id: str, payload: ApprovalRequest):
    find_item(PROJECTS, project_id, "Project not found")
    approval = Approval(id=f"apv-{slug(payload.title)}", title=payload.title, project_id=project_id, requester="Alice Tanaka", status="Pending")
    APPROVALS.append(approval)
    add_audit("Approval requested", payload.title)
    return approval


@router.get("/approvals", response_model=list[Approval])
def list_approvals():
    return APPROVALS


@router.get("/approvals/{approval_id}", response_model=Approval)
def get_approval(approval_id: str):
    return find_item(APPROVALS, approval_id, "Approval not found")


@router.post("/approvals/{approval_id}/approve", response_model=Approval)
def approve_request(approval_id: str):
    approval = find_item(APPROVALS, approval_id, "Approval not found")
    approval.status = "Approved"
    add_audit("Approval approved", approval.title)
    return approval


@router.post("/approvals/{approval_id}/reject", response_model=Approval)
def reject_request(approval_id: str):
    approval = find_item(APPROVALS, approval_id, "Approval not found")
    approval.status = "Rejected"
    return approval


@router.get("/files", response_model=list[DemoFile])
def list_files():
    return FILES


@router.post("/files/upload", response_model=DemoFile, status_code=status.HTTP_201_CREATED)
def upload_file(payload: FileUploadRequest):
    file_item = DemoFile(id=f"file-{slug(payload.name)}", name=payload.name, project_id=payload.project_id, status="Draft", owner="Alice Tanaka")
    FILES.append(file_item)
    add_audit("File uploaded", payload.name)
    return file_item


@router.post("/files/{file_id}/publish", response_model=DemoFile)
def publish_file(file_id: str):
    file_item = find_item(FILES, file_id, "File not found")
    file_item.status = "Published"
    add_audit("File published", file_item.name)
    return file_item


@router.post("/files/{file_id}/emergency-stop", response_model=DemoFile)
def emergency_stop_file(file_id: str):
    file_item = find_item(FILES, file_id, "File not found")
    file_item.status = "Stopped"
    return file_item


@router.get("/audit-logs", response_model=list[AuditLog])
def list_audit_logs():
    return AUDIT_LOGS
