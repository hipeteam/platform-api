def test_love_lab_unlock_flow(client):
    from app.database.session import get_db
    from app.services.system_users import create_admin_user

    db = next(client.app.dependency_overrides[get_db]())
    try:
        create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
    finally:
        db.close()

    # 1. Unlocked check should be false without cookie
    res = client.get("/api/love-lab/session")
    assert res.status_code == 200
    assert res.json()["authenticated"] is False

    # 2. Try wrong password
    res = client.post("/api/love-lab/unlock", json={"password": "wrong"})
    assert res.status_code == 401

    # 3. Unlock through the shared system-admin account.
    res = client.post(
        "/api/love-lab/unlock",
        json={"username": "admin", "password": "OakRiver!72Cobalt_Sun"},
    )
    assert res.status_code == 200
    data = res.json()
    assert data["authenticated"] is True
    assert "token" in data
    token = data["token"]

    # 4. Access experiences list using Bearer token
    res = client.get("/api/love-lab/experiences", headers={"Authorization": f"Bearer {token}"})
    assert res.status_code == 200
    assert isinstance(res.json(), list)

    # 5. Create draft confession experience
    res = client.post(
        "/api/love-lab/experiences",
        json={
            "type": "confession",
            "title": "Will You Be Mine?",
            "recipient_name": "Sweetheart",
        },
        headers={"Authorization": f"Bearer {token}"},
    )
    assert res.status_code == 200
    exp = res.json()
    assert exp["recipient_name"] == "Sweetheart"
    assert "slug" in exp
    slug = exp["slug"]

    # 6. Public can view experience by slug without auth
    res = client.get(f"/api/love-lab/public/{slug}")
    assert res.status_code == 200
    pub = res.json()
    assert pub["recipient_name"] == "Sweetheart"

    # 7. Public accept endpoint
    res = client.post(f"/api/love-lab/public/{slug}/accept")
    assert res.status_code == 200
    assert res.json()["success"] is True


def test_love_lab_rejects_legacy_shared_pin(client):
    response = client.post("/api/love-lab/unlock", json={"password": "1997"})
    assert response.status_code == 401


def test_virtual_pet_flow(client):
    import uuid
    random_user = f"test_user_{uuid.uuid4().hex[:8]}"

    # 1. Species catalog
    res = client.get("/api/pet-world/species")
    assert res.status_code == 200
    species_list = res.json()
    assert len(species_list) >= 3
    species_ids = [s["id"] for s in species_list]
    assert "cat_tuxedo" in species_ids

    # 2. Adopt a pet
    res = client.post(
        "/api/pet-world/adopt",
        json={"species_id": "cat_tuxedo", "name": "Mochi"},
        params={"user_id": random_user},
    )
    assert res.status_code == 200
    pet = res.json()
    assert pet["name"] == "Mochi"
    assert pet["hunger"] == 85.0
    assert pet["stage"] == "baby"

    # 3. Feed action
    res = client.post(
        "/api/pet-world/action",
        json={"action": "feed"},
        params={"user_id": random_user},
    )
    assert res.status_code == 200
    data = res.json()
    assert data["success"] is True
    assert data["pet"]["hunger"] >= 85.0
    assert data["pet"]["xp"] > 0


def test_love_lab_admin_rbac_and_owner_id(client):
    from app.database.session import get_db
    from app.models.user import User
    from app.services.system_user_passwords import hash_password

    db = next(client.app.dependency_overrides[get_db]())
    try:
        if not db.query(User).filter_by(username='admin').first():
            db.add(User(
                username='admin',
                email='admin@devnexus.local',
                display_name='Admin',
                password_hash=hash_password('Admin@123456'),
                role='admin',
                is_active=True,
            ))
            db.commit()
    finally:
        db.close()

    # 1. Unlock using admin credentials
    unlock_res = client.post('/api/love-lab/unlock', json={'username': 'admin', 'password': 'Admin@123456'})
    assert unlock_res.status_code == 200
    token = unlock_res.json()['token']

    # 2. Check session is authenticated
    session_res = client.get('/api/love-lab/session', headers={'Authorization': f'Bearer {token}'})
    assert session_res.status_code == 200
    assert session_res.json()['authenticated'] is True

    # 3. Create experience with admin token
    create_res = client.post(
        '/api/love-lab/experiences',
        json={'type': 'confession', 'title': 'Admin Story', 'recipient_name': 'Beloved'},
        headers={'Authorization': f'Bearer {token}'},
    )
    assert create_res.status_code == 200
    assert create_res.json()['title'] == 'Admin Story'
