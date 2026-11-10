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
CORS_ORIGINS=http://localhost:3000,http://127.0.0.1:3000
```

`CORS_ORIGINS` is a comma-separated allowlist of exact frontend origins (scheme, hostname, and optional port only). Set the production frontend origin explicitly in the backend deployment environment. The same origin rules protect browser WebSocket connections.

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

The migration chain is `20261109110000` (B2R baseline), `20261109120000` (one-time reset), and `20261109130000` (current feature schema), followed by `20261109140000` (global system users). Before removing application tables, the reset writes their rows to a JSON backup and verifies its SHA-256 digest. B2R versions and changelog rows are restored; other application tables start empty. By default the backup is under `var/database-reset-backups/`; set `DATABASE_RESET_BACKUP_DIR` to durable storage before deploying because container filesystems may be ephemeral. Keep the backup independently. The destructive reset migration is intentionally irreversible. On a new database, `python -m alembic upgrade head` creates the B2R tables and all current feature tables; repeating the command is a no-op.

Feature tables use namespaced names such as `ai_hub_*`, `anima_*`, `battle_*`, `user_pet_*`, and `slither_*`. Capital Flow tables retain their domain names and are referenced directly by its services. B2R's `versions` and `version_changelog_items` names are retained because the API and scripts use them. The admin-managed AI platform quota reset page is `/admin/ai-hub/quota-resets`; its records are stored in `ai_hub_platform_quota_resets` and require AI Hub admin access.

Admins authenticate against `system_users` in every non-test environment. Create the first account once with `python -m app.cli.seed_admin` after migrations; the command prompts for the username and password without echoing the password, stores a salted PBKDF2 hash, and refuses to overwrite an existing username. No admin username or password is read from `.env`. Common passwords are rejected. Admin sessions use short-lived bearer tokens and rate-limit repeated failed logins.

## Realtime game service

The Node.js/Fastify realtime runtime is maintained in this repository at `apps/realtime/`, but runs and deploys separately from the FastAPI application. It owns long-lived WebSocket connections and authoritative game-loop processing; FastAPI remains the HTTP/control-plane and Supabase persistence owner.

Run its commands from that directory:

```powershell
Set-Location apps/realtime
npm ci
npm run typecheck
npm test
npm run build
npm start
```

For Render, set the service root directory to `apps/realtime`, build command to `npm ci && npm run build`, and start command to `npm start`. Do not include `node_modules`, generated `dist`, or `.env` secrets in Git.

Production must set `TICKET_SECRET`, `FACTION_SURVIVAL_TICKET_SECRET`, `SCHEDULER_SECRET`, and `ADMIN_API_KEY` to independent values of at least 32 characters in both services that consume them. FastAPI also requires `FACTION_SURVIVAL_WS_URL` to be the public `wss://` URL of the realtime service. Missing production secrets fail startup; development placeholders in `.env.example` are not deployable secrets.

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
| `CORS_ORIGINS` | ❌ | Local development origins | Comma-separated exact frontend origins; also enforced for browser WebSockets |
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
