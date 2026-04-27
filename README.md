# Backend

FastAPI backend cho Dev Tool Platform.

## Run
```bash
python -m venv venv
venv\Scripts\activate
pip install -r requirements.txt
python main.py
```

## Env
Copy `.env.example` thành `.env` nếu cần đổi cấu hình.

## Main endpoints
- `GET /api/health`
- `GET /api/versions`
- `GET /api/versions/latest`
- `POST /api/versions/compare`
