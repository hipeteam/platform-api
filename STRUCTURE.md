# Dev Tool Platform - Backend Structure

## Production-ready structure

```
backend/
├── main.py                  # Entry point (root level)
├── app/                     # TOÀN BỘ CODE NGHIỆP VỤ
│   ├── __init__.py
│   ├── main.py             # FastAPI app factory
│   ├── config/             # Settings, environment variables
│   ├── database/           # DB session, base model
│   ├── models/             # SQLAlchemy ORM models
│   ├── schemas/            # Pydantic schemas
│   ├── services/           # Business logic
│   └── routes/             # API endpoints
├── scripts/                 # Utility scripts
│   └── create_tables.py
├── tests/                   # Test code
│   └── __init__.py
├── alembic/                 # Database migrations
├── .env                     # Environment variables
├── .env.example            # Template
└── requirements.txt
```

## Chạy backend

### Development
```bash
# Từ thư mục backend
python main.py

# Hoặc dùng uvicorn trực tiếp
uvicorn app.main:app --reload --host 0.0.0.0 --port 8000
```

### Production
```bash
# Dùng gunicorn với uvicorn workers
gunicorn app.main:app -w 4 -k uvicorn.workers.UvicornWorker --bind 0.0.0.0:8000
```

## Tạo database tables
```bash
python scripts/create_tables.py
```

## Environment variables (.env)
```env
APP_NAME=dev-tool-platform-api
APP_ENV=development
DATABASE_URL=sqlite:///C:/Projects/dev-tool-platform/backend/dev-tool-platform.db
# DATABASE_URL=postgresql+psycopg://user:password@localhost:5432/dev_tool_platform
```

## Testing
```bash
# Cài đặt test dependencies
pip install pytest pytest-asyncio httpx

# Chạy tests
pytest tests/
```
