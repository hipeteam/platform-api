"""Tests for Slither Arena online leaderboards, record submission, and career progression API."""

from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool

from app.database.session import Base, get_db
from app.main import create_app
from app.config.settings import Settings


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

    res = client.post("/api/slither/record", json=payload)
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
        json={"player_name": "Rồng Lửa Vô Cực", "score": 400, "kills": 0, "max_length": 18, "skin_id": "fire"},
    )

    # Match 2 with higher score and 3 kills (slayer achievement)
    res2 = client.post(
        "/api/slither/record",
        json={
            "player_name": "Rồng Lửa Vô Cực",
            "score": 2200,
            "kills": 4,
            "max_length": 38,
            "skin_id": "water",
            "was_top1": True,
        },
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
    client.post("/api/slither/record", json={"player_name": "Teammate A", "score": 300, "kills": 1})
    client.post("/api/slither/record", json={"player_name": "Teammate B", "score": 2500, "kills": 5})
    client.post("/api/slither/record", json={"player_name": "Teammate C", "score": 1200, "kills": 2})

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

    client.post("/api/slither/record", json={"player_name": "ProGamer", "score": 1500, "kills": 3})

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
    res_neg = client.post("/api/slither/record", json={"player_name": "Player", "score": -50})
    assert res_neg.status_code == 422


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
