from pydantic import BaseModel
from fastapi import APIRouter, HTTPException, status


router = APIRouter(prefix="/automation-playground", tags=["automation-playground"])


class PlaygroundUser(BaseModel):
    id: str
    name: str
    email: str
    status: str


class LoginRequest(BaseModel):
    email: str
    password: str


class LoginResponse(BaseModel):
    success: bool
    user: PlaygroundUser | None = None
    message: str


class InvitationRequest(BaseModel):
    email: str
    role: str


USERS = [
    PlaygroundUser(id="u001", name="Alice Tanaka", email="alice@example.com", status="Active"),
    PlaygroundUser(id="u002", name="Bob Sato", email="bob@example.com", status="Invited"),
    PlaygroundUser(id="u003", name="Charlie Suzuki", email="charlie@example.com", status="Suspended"),
]


@router.get("/users", response_model=list[PlaygroundUser])
def list_playground_users():
    return USERS


@router.get("/users/{user_id}", response_model=PlaygroundUser)
def get_playground_user(user_id: str):
    for user in USERS:
        if user.id == user_id:
            return user
    raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Playground user not found")


@router.post("/login", response_model=LoginResponse)
def login_to_playground(payload: LoginRequest):
    if payload.email == "user@example.com" and payload.password == "Password123":
        return LoginResponse(success=True, user=USERS[0], message="Login successful")
    raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid email or password")


@router.post("/invitations", status_code=status.HTTP_201_CREATED)
def create_playground_invitation(payload: InvitationRequest):
    return {
        "success": True,
        "email": payload.email,
        "role": payload.role,
        "message": "Invitation sent successfully",
    }
