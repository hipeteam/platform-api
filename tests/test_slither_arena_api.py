"""Tests for Slither Arena online leaderboards, record submission, and career progression API."""

from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool

from app.config.settings import Settings
from app.database.session import Base, get_db
from app.main import create_app
from app.routes.slither_arena import authority


def get_test_client():
    engine = create_engine(
        "sqlite:///:memory:",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    TestingSessionLocal = sessionmaker(autocommit=False, autoflush=False, bind=engine)
    Base.metadata.create_all(bind=engine)

    def override_get_db():
        db = TestingSessionLocal()
        try:
            yield db
        finally:
            db.close()

    test_settings = Settings(
        app_env="test",
        database_url="sqlite:///:memory:",
        cors_origins="http://localhost:3000",
        ai_hub_dev_admin_enabled=False,
    )

    app = create_app(app_settings=test_settings, db_engine=engine)
    app.dependency_overrides[get_db] = override_get_db

    return TestClient(app)


def with_receipt(payload: dict, player_id: str | None = None) -> dict:
    pid = player_id or f"pid-{payload['player_name']}"
    token = authority.issue_receipt(
        pid,
        payload["player_name"],
        payload.get("score", 0),
        payload.get("kills", 0),
        payload.get("max_length", 16),
        bool(payload.get("was_top1", False)),
    )
    return {**payload, "player_id": pid, "match_receipt": token}


def test_submit_first_match_record_and_achievement_unlock():
    client = get_test_client()

    payload = {
        "player_name": "Chiến Xà Tân Bình",
        "score": 650,
        "kills": 2,
        "max_length": 22,
        "skin_id": "gold",
        "match_duration_seconds": 45,
        "was_top1": False,
    }

    res = client.post("/api/slither/record", json=with_receipt(payload))
    assert res.status_code == 201
    data = res.json()

    assert data["status"] == "success"
    assert data["is_new_personal_record"] is True
    assert data["highest_score"] == 650
    assert data["total_matches"] == 1
    assert data["rank"]["tier"] == "🥈 Silver"
    assert "Phát Súng Đầu Tiên" in data["new_unlocked_achievements"]
    assert "Bão Táp Bứt Tốc" in data["new_unlocked_achievements"]


def test_submit_subsequent_match_updates_career():
    client = get_test_client()

    # Match 1
    client.post(
        "/api/slither/record",
        json=with_receipt({"player_name": "Rồng Lửa Vô Cực", "score": 400, "kills": 0, "max_length": 18, "skin_id": "fire"}),
    )

    # Match 2 with higher score and 3 kills (slayer achievement)
    res2 = client.post(
        "/api/slither/record",
        json=with_receipt({
            "player_name": "Rồng Lửa Vô Cực",
            "score": 2200,
            "kills": 4,
            "max_length": 38,
            "skin_id": "water",
            "was_top1": True,
        }),
    )
    assert res2.status_code == 201
    data2 = res2.json()

    assert data2["is_new_personal_record"] is True
    assert data2["highest_score"] == 2200
    assert data2["total_matches"] == 2
    assert "Chiến Thần Đồ Tể" in data2["new_unlocked_achievements"]
    assert "Cột Mốc 2,000 Điểm" in data2["new_unlocked_achievements"]
    assert "Người Khổng Lồ" in data2["new_unlocked_achievements"]
    assert "Vua Đấu Trường" in data2["new_unlocked_achievements"]
    assert data2["rank"]["tier"] == "💎 Diamond"


def test_team_leaderboard_sorting():
    client = get_test_client()

    # Submit for 3 teammates
    client.post("/api/slither/record", json=with_receipt({"player_name": "Teammate A", "score": 300, "kills": 1}))
    client.post("/api/slither/record", json=with_receipt({"player_name": "Teammate B", "score": 2500, "kills": 5}))
    client.post("/api/slither/record", json=with_receipt({"player_name": "Teammate C", "score": 1200, "kills": 2}))

    res = client.get("/api/slither/leaderboard?limit=10")
    assert res.status_code == 200
    data = res.json()

    assert data["total_players"] == 3
    lb = data["leaderboard"]
    assert len(lb) == 3

    # Ranked 1 should be Teammate B
    assert lb[0]["rank"] == 1
    assert lb[0]["player_name"] == "Teammate B"
    assert lb[0]["highest_score"] == 2500

    # Ranked 2 should be Teammate C
    assert lb[1]["rank"] == 2
    assert lb[1]["player_name"] == "Teammate C"
    assert lb[1]["highest_score"] == 1200

    # Ranked 3 should be Teammate A
    assert lb[2]["rank"] == 3
    assert lb[2]["player_name"] == "Teammate A"
    assert lb[2]["highest_score"] == 300


def test_get_player_career():
    client = get_test_client()

    client.post("/api/slither/record", json=with_receipt({"player_name": "ProGamer", "score": 1500, "kills": 3}))

    res = client.get("/api/slither/career/ProGamer")
    assert res.status_code == 200
    data = res.json()
    assert data["player_name"] == "ProGamer"
    assert data["highest_score"] == 1500
    assert data["highest_kills"] == 3
    assert data["total_matches"] == 1

    # Non-existent player
    res404 = client.get("/api/slither/career/NonExistent")
    assert res404.status_code == 404


def test_validation_errors():
    client = get_test_client()

    # Empty name
    res = client.post("/api/slither/record", json={"player_name": "   ", "score": 100})
    assert res.status_code in (400, 422)

    # Negative score
    res_neg = client.post("/api/slither/record", json={"player_name": "Player", "score": -50, "player_id": "p", "match_receipt": "x" * 16})
    assert res_neg.status_code == 422

    missing = client.post("/api/slither/record", json={"player_name": "Player", "score": 10, "kills": 0})
    assert missing.status_code == 422


def test_record_stores_receipt_score_once():
    client = get_test_client()
    token = authority.issue_receipt("owner", "Player", 80, 1)
    body = {
        "player_name": "Player",
        "player_id": "owner",
        "match_receipt": token,
        "score": 9000,
        "kills": 40,
    }
    saved = client.post("/api/slither/record", json=body)
    assert saved.status_code == 201
    assert saved.json()["highest_score"] == 80
    career = client.get("/api/slither/career/Player")
    assert career.json()["highest_kills"] == 1
    reused = client.post("/api/slither/record", json=body)
    assert reused.status_code == 403


def test_slither_websocket_multiplayer_broadcast():
    client = get_test_client()

    # Player 1 connects to default-arena
    with client.websocket_connect("/api/slither/ws/default-arena?player_id=player1&player_name=Dragon") as ws1:
        welcome1 = ws1.receive_json()
        assert welcome1["type"] == "ROOM_WELCOME"
        assert welcome1["data"]["room_id"] == "default-arena"
        assert welcome1["data"]["player_count"] == 1

        # Check online endpoint
        res_online = client.get("/api/slither/online")
        assert res_online.status_code == 200
        assert res_online.json()["default_arena_count"] == 1

        # Player 2 connects to same default-arena
        with client.websocket_connect("/api/slither/ws/default-arena?player_id=player2&player_name=Tiger") as ws2:
            welcome2 = ws2.receive_json()
            assert welcome2["type"] == "ROOM_WELCOME"
            assert welcome2["data"]["player_count"] == 2

            # Player 1 should receive MEMBER_JOINED event
            member_joined = ws1.receive_json()
            assert member_joined["type"] == "MEMBER_JOINED"
            assert member_joined["data"]["id"] == "player2"
            assert member_joined["data"]["name"] == "Tiger"

            # Player 2 sends position sync
            ws2.send_json({
                "type": "SYNC_POSITION",
                "data": {
                    "x": 500,
                    "y": 600,
                    "angle": 1.57,
                    "score": 200,
                    "kills": 1,
                    "segments": [{"x": 500, "y": 600}],
                },
            })

            # Player 1 should receive the SYNC_POSITION broadcast
            sync_event = ws1.receive_json()
            assert sync_event["type"] == "SYNC_POSITION"
            assert sync_event["data"]["id"] == "player2"
            assert sync_event["data"]["x"] == 500

            # Ping/Pong heartbeat
            ws2.send_json({"type": "PING"})
            pong = ws2.receive_json()
            assert pong["type"] == "PONG"
            assert sync_event["data"]["kills"] == 0


def test_server_rejects_fake_death_and_confirms_wall():
    client = get_test_client()
    with client.websocket_connect("/api/slither/ws/arena-wall?player_id=wall-player&player_name=WallSnake") as ws:
        ws.receive_json()
        authority.sessions["wall-player"].shield_until = 0
        ws.send_json({"type": "SNAKE_DIED", "data": {"reason": "wall", "x": 1500, "y": 1500}})
        ws.send_json({"type": "PING"})
        assert ws.receive_json()["type"] == "PONG"

        ws.send_json({"type": "SNAKE_DIED", "data": {"reason": "wall", "x": 6, "y": 1400}})
        death = ws.receive_json()
        receipt = ws.receive_json()
        assert death["type"] == "SNAKE_DIED"
        assert death["data"]["serverVerified"] is True
        assert death["data"]["reason"] == "wall"
        assert receipt["type"] == "MATCH_RECEIPT"

        saved = client.post("/api/slither/record", json={
            "player_id": "wall-player",
            "player_name": "WallSnake",
            "match_receipt": receipt["data"]["receipt"],
            "score": 50000,
            "kills": 20,
        })
        assert saved.status_code == 201
        assert saved.json()["highest_score"] == receipt["data"]["score"]
        assert saved.json()["highest_score"] < 50000


def test_server_confirms_head_hitting_another_player_body():
    client = get_test_client()
    with client.websocket_connect("/api/slither/ws/arena-hit?player_id=hunter&player_name=Hunter") as hunter:
        hunter.receive_json()
        with client.websocket_connect("/api/slither/ws/arena-hit?player_id=prey&player_name=Prey") as prey:
            prey.receive_json()
            joined = hunter.receive_json()
            assert joined["type"] == "MEMBER_JOINED"
            authority.sessions["hunter"].shield_until = 0
            authority.sessions["prey"].shield_until = 0

            segments = [{"x": 900, "y": 900 + index * 11} for index in range(8)]
            hunter.send_json({
                "type": "SYNC_POSITION",
                "data": {"x": 900, "y": 900, "score": 160, "segments": segments},
            })
            assert prey.receive_json()["type"] == "SYNC_POSITION"

            prey.send_json({
                "type": "SYNC_POSITION",
                "data": {"x": 900, "y": 900 + 44, "score": 160, "segments": [{"x": 900, "y": 944}]},
            })
            death = prey.receive_json()
            receipt = prey.receive_json()
            peer = hunter.receive_json()
            assert death["data"]["serverVerified"] is True
            assert death["data"]["id"] == "prey"
            assert death["data"]["killerId"] == "hunter"
            assert receipt["type"] == "MATCH_RECEIPT"
            assert peer["data"]["id"] == "prey"
            assert authority.sessions["hunter"].kills == 1
