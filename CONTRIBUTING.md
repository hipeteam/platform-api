# Contributing to Dev Tool Platform

## Development Setup

### Backend
1. Tạo virtual environment
2. Cài dependencies từ `requirements.txt`
3. Copy `.env.example` thành `.env`
4. Chạy `python main.py`

### Frontend
1. Cài dependencies: `npm install`
2. Copy `.env.example` thành `.env`
3. Chạy `npm run dev`

## Code Style

### Backend
- Follow PEP 8
- Use type hints
- Pydantic schemas cho request/response
- Services chứa business logic
- Routes chỉ handle HTTP

### Frontend
- Functional components + hooks
- TypeScript strict mode
- TanStack Query cho data fetching
- Components reusable

## Commits
- Use conventional commits if possible
- Example: `feat: add version comparison endpoint`
- Example: `fix: handle null latest version in frontend`

## Pull Requests
- Mô tả rõ thay đổi
- Test local trước khi submit
- Update README nếu cần
