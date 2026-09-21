import pytest
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership
from app.services.ai_hub.security import AuthenticatedIdentity
from app.services.ai_hub.workspaces import require_workspace_membership, require_workspace_role


def test_workspace_access_is_scoped_to_external_identity_and_role():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[UserIdentity.__table__, Workspace.__table__, WorkspaceMembership.__table__])
    session = sessionmaker(bind=engine)()
    try:
        identity = AuthenticatedIdentity("issuer", "user-1")
        user = UserIdentity(issuer="issuer", subject="user-1")
        other = UserIdentity(issuer="issuer", subject="user-2")
        workspace = Workspace(name="Owned", slug="owned")
        session.add_all([user, other, workspace])
        session.flush()
        session.add(WorkspaceMembership(workspace_id=workspace.id, user_identity_id=user.id, role="owner"))
        session.commit()

        assert require_workspace_role(session, identity, workspace.id, {"owner"}).role == "owner"
        with pytest.raises(PermissionError):
            require_workspace_membership(session, AuthenticatedIdentity("issuer", "user-2"), workspace.id)
    finally:
        session.close()
        engine.dispose()
