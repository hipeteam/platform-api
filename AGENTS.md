# Backend - Agent Overview

## Quick Start
```bash
pip install -r requirements.txt
python run.py          # http://localhost:8000
# API docs: http://localhost:8000/docs
```

## Tech Stack
- FastAPI + Uvicorn
- SQLAlchemy 2.0
- Pydantic v2
- PostgreSQL (Supabase) / SQLite
- Alembic (migrations)

## Structure
```
app/
├── config/           # Settings (pydantic-settings)
│   └── settings.py
├── database/         # DB connection
│   ├── base.py
│   └── session.py
├── models/           # SQLAlchemy models
│   └── version.py
├── schemas/          # Pydantic schemas
│   └── version.py
├── services/         # Business logic
│   ├── version_service.py
│   └── google_drive_service.py
├── routes/           # API endpoints
│   └── versions.py
└── main.py           # FastAPI app factory
```

## API Endpoints
| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/versions` | List all versions |
| GET | `/api/versions/latest` | Get latest version |
| GET | `/api/versions/{id}` | Get specific version |
| POST | `/api/versions` | Create version |
| PUT | `/api/versions/{id}` | Update version |
| DELETE | `/api/versions/{id}` | Delete version |
| POST | `/api/versions/compare` | Compare versions |
| GET | `/api/health` | Health check |

## Key Files
- `app/main.py` - App factory, CORS, DB init
- `app/config/settings.py` - Environment settings
- `app/services/version_service.py` - Business logic
- `app/routes/versions.py` - API routes

## Environment (.env)
```env
APP_NAME=dev-tool-platform-api
APP_ENV=development
DATABASE_URL=postgresql+psycopg2://user:pass@host:port/db
# or: sqlite:///./dev-tool-platform.db
CORS_ORIGINS=http://localhost:3000,http://localhost:5173
GOOGLE_DRIVE_CREDENTIALS_JSON={}  # Optional
```

## Database
```bash
# Check connection
python -c "from app.main import app; print('OK')"

# Run migrations (if using Alembic)
alembic upgrade head
```

## Data Flow
```
Route → Service → Model
  ↓       ↓        ↓
FastAPI  Logic  SQLAlchemy
```

## Common Tasks
- Add endpoint: Create function in `routes/versions.py`
- Add business logic: Create method in `services/version_service.py`
- Add model field: Update `models/version.py` + run migration
- Add schema field: Update `schemas/version.py`

## Dependencies (requirements.txt)
- fastapi, uvicorn - Web framework
- sqlalchemy - ORM
- psycopg2-binary - PostgreSQL driver
- pydantic, pydantic-settings - Validation + config
- alembic - Migrations
- packaging - Version comparison

## Notes
- Python 3.9+
- SQLAlchemy 2.0 syntax
- Pydantic v2 (`model_dump()`, `from_attributes`)
- Auto-generated OpenAPI docs at `/docs`
- CORS configured in `app/main.py`
