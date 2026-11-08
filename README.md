# Dev Tool Platform - Backend

FastAPI backend cho Dev Tool Platform - Quản lý version extension.

## 🎯 Tính năng

- RESTful API cho version management
- CRUD operations (Create, Read, Update, Delete)
- So sánh semantic version
- Tích hợp Google Drive để lưu file
- Auto-generated API docs với Swagger/ReDoc
- CORS support cho frontend

## 🚀 Cài đặt

### 1. Tạo virtual environment
```bash
python -m venv venv
venv\Scripts\activate  # Windows
# hoặc: source venv/bin/activate  # Linux/Mac
```

### 2. Cài dependencies
```bash
pip install -r requirements.txt
```

### 3. Cấu hình environment
```bash
cp .env.example .env
```

Sửa `.env`:
```env
DATABASE_URL=postgresql+psycopg2://user:password@localhost:5432/dev_tool_platform
CORS_ORIGINS=http://localhost:3000
```

### 4. Chạy server
```bash
# Development
python main.py

# Hoặc với uvicorn trực tiếp
uvicorn main:app --reload --host 0.0.0.0 --port 8000
```

## 📡 API Endpoints

### Health Check
```bash
GET /api/health
```

### Versions
```bash
GET    /api/versions              # Lấy danh sách
GET    /api/versions/latest       # Lấy version mới nhất
GET    /api/versions/:id          # Lấy chi tiết
GET    /api/versions/:id/download # Thông tin download
POST   /api/versions              # Tạo version mới
PUT    /api/versions/:id          # Cập nhật
DELETE /api/versions/:id          # Xóa
POST   /api/versions/compare      # So sánh version
```

## 📊 Database Schema

### Table: versions
```sql
CREATE TABLE versions (
    id SERIAL PRIMARY KEY,
    name VARCHAR(100) NOT NULL,
    version_number VARCHAR(50) NOT NULL UNIQUE,
    description TEXT,
    is_active BOOLEAN DEFAULT true,
    is_latest BOOLEAN DEFAULT false,
    release_date TIMESTAMPTZ,
    changelog JSONB DEFAULT '[]',
    google_drive_file_id VARCHAR(100),
    download_url_override VARCHAR(500),
    file_size VARCHAR(20),
    checksum VARCHAR(100),
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ
);
```

## 🔧 Scripts

### Tạo database tables
```bash
python scripts/create_tables.py
```

### Seed data mẫu
```bash
python scripts/seed_versions.py
```

## 🧪 Testing
```bash
# Cài test dependencies
pip install pytest pytest-asyncio httpx

# Chạy tests
pytest tests/
```

## Capital Flow Radar

Run migrations with `python -m alembic upgrade head`, then use `python scripts/ingest_capital_flow.py --help` for source ingestion and `python scripts/schedule_capital_flow.py --once --dry-run` for scheduler validation. Capital Flow API reads are database-backed by default and never fall back to fixtures. Deployment, source semantics, AI research activation, and known blockers are documented under `docs/capital-flow-radar/`.

### Database reset and current schema

The migration chain is `20261109110000` (B2R baseline), `20261109120000` (one-time reset), and `20261109130000` (current feature schema). Before removing application tables, the reset writes their rows to a JSON backup and verifies its SHA-256 digest. B2R versions and changelog rows are restored; other application tables start empty. By default the backup is under `var/database-reset-backups/`; set `DATABASE_RESET_BACKUP_DIR` to durable storage before deploying because container filesystems may be ephemeral. Keep the backup independently. The destructive reset migration is intentionally irreversible. On a new database, `python -m alembic upgrade head` creates the B2R tables and all current feature tables; repeating the command is a no-op.

Feature tables use namespaced names such as `ai_hub_*`, `anima_*`, `battle_*`, `user_pet_*`, and `slither_*`. Capital Flow tables retain their domain names and are referenced directly by its services. B2R's `versions` and `version_changelog_items` names are retained because the API and scripts use them. The admin-managed AI platform quota reset page is `/admin/ai-hub/quota-resets`; its records are stored in `ai_hub_platform_quota_resets` and require AI Hub admin access.

Local AI Hub admin login is optional and must be explicitly configured with `AI_HUB_DEV_ADMIN_ENABLED=true`, `AI_HUB_DEV_ADMIN_USERNAME`, and `AI_HUB_DEV_ADMIN_PASSWORD`. Passwords shorter than 14 characters or common password phrases are rejected unless `AI_HUB_DEV_ADMIN_ALLOW_WEAK_PASSWORD=true` is explicitly enabled for local use. Production startup rejects both dev login and the weak-password override. There is no password management page; change the local credential in `.env` and restart the backend. Production admin access must use the configured external identity provider.

## 📁 Cấu trúc
```
backend/
├── main.py                 # Entry point
├── app/
│   ├── __init__.py
│   ├── main.py            # FastAPI app factory
│   ├── config/
│   │   ├── __init__.py
│   │   └── settings.py    # Environment settings
│   ├── database/
│   │   ├── __init__.py
│   │   ├── base.py        # SQLAlchemy base
│   │   └── session.py     # DB session
│   ├── models/
│   │   ├── __init__.py
│   │   └── version.py     # Version model
│   ├── schemas/
│   │   ├── __init__.py
│   │   └── version.py     # Pydantic schemas
│   ├── services/
│   │   ├── __init__.py
│   │   ├── version_service.py
│   │   └── google_drive_service.py
│   └── routes/
│       ├── __init__.py
│       └── versions.py    # API routes
├── scripts/
│   ├── create_tables.py
│   └── seed_versions.py
├── tests/
├── requirements.txt
├── .env.example
└── README.md
```

## 🌐 Deployment

### Render.com
1. Connect GitHub repo
2. Set environment variables:
   - `DATABASE_URL`
   - `CORS_ORIGINS`
3. Build Command: `pip install -r requirements.txt`
4. Start Command: `python -m uvicorn main:app --host 0.0.0.0 --port $PORT`

### Environment Variables
| Variable | Required | Default | Description |
|----------|----------|---------|-------------|
| `DATABASE_URL` | ✅ | - | PostgreSQL connection string |
| `CORS_ORIGINS` | ❌ | `http://localhost:3000` | Comma-separated allowed origins |
| `APP_NAME` | ❌ | `dev-tool-platform-api` | API name |
| `APP_ENV` | ❌ | `development` | Environment |

## 🔒 Security

- Không commit `.env` file
- Dùng connection pooling cho production
- Enable SSL cho database connection
- Rate limiting recommended cho production

## 📝 License

MIT License

## 🤝 Contributing

Xem [CONTRIBUTING.md](../CONTRIBUTING.md)
