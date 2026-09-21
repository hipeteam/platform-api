from fastapi import FastAPI, Depends, Request
from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.pool import StaticPool
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.database.session import get_db
from app.models.ai_hub import GatewayApiKey
from app.services.ai_hub.gateway_keys import authenticate_gateway_key, create_gateway_key


def test_gateway_auth_rejects_missing_key_and_accepts_scoped_key():
    engine = create_engine("sqlite://", connect_args={"check_same_thread": False}, poolclass=StaticPool)
    Base.metadata.create_all(engine, tables=[GatewayApiKey.__table__])
    db = sessionmaker(bind=engine)()
    record, raw = create_gateway_key(name="client", workspace_id=1, scopes=["gateway:invoke"])
    db.add(record)
    db.commit()
    app = FastAPI()
    app.dependency_overrides[get_db] = lambda: db

    @app.get("/gateway")
    def gateway(request: Request, database=Depends(get_db)):
        authenticate_gateway_key(request, database, "gateway:invoke")
        return {"ok": True}

    client = TestClient(app)
    assert client.get("/gateway").status_code == 401
    assert client.get("/gateway", headers={"Authorization": f"Bearer {raw}"}).json() == {"ok": True}
    db.close()
    engine.dispose()
