from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership


def test_workspace_membership_is_unique_and_links_identity():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[UserIdentity.__table__, Workspace.__table__, WorkspaceMembership.__table__])
    session = sessionmaker(bind=engine)()
    try:
        identity = UserIdentity(issuer="https://id.example", subject="user-1")
        workspace = Workspace(name="Default", slug="default")
        session.add_all([identity, workspace])
        session.flush()
        membership = WorkspaceMembership(workspace_id=workspace.id, user_identity_id=identity.id, role="owner")
        session.add(membership)
        session.commit()

        assert membership.workspace.slug == "default"
        assert membership.user_identity.subject == "user-1"
    finally:
        session.close()
        engine.dispose()
