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

### One-time database reset to Backlog2Redmine

The baseline `20261109110000` and reset `20261109120000` migrations keep only `versions`, `version_changelog_items`, and Alembic metadata. Before deleting application tables, reset writes all existing application rows (including B2R versions) to a JSON backup and verifies its SHA-256 digest. By default the backup is under `var/database-reset-backups/`; set `DATABASE_RESET_BACKUP_DIR` to durable storage (for example a mounted persistent volume) before deploying because container filesystems may be ephemeral. B2R version rows are restored automatically. The destructive migration is intentionally irreversible; retain the backup independently. On a new database, `alembic upgrade head` creates the clean B2R schema; subsequent runs are no-ops.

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
