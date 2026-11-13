# Production Deployment Checklist

## Pre-deployment

### 1. Database
- [ ] PostgreSQL 14+ provisioned
- [ ] `DATABASE_URL` formatted: `postgresql+psycopg://user:pass@host:5432/dbname`
- [ ] Run migrations: `python -m alembic upgrade head`
- [ ] Verify admin user created (check `users` table)

### 2. Secrets (generate with `python generate_secrets.py`)
- [ ] `FACTION_SURVIVAL_TICKET_SECRET` (64+ chars, no "placeholder")
- [ ] `SCHEDULER_SECRET` (64+ chars) - also add to GitHub Actions secrets
- [ ] `ADMIN_API_KEY` (64+ chars)
- [ ] `LOVE_LAB_SECRET_SALT`

### 3. Environment Variables (all in `.env`)
- [ ] `APP_ENV=production`
- [ ] `DATABASE_URL=postgresql+psycopg://...`
- [ ] `CORS_ORIGINS=https://your-domain.com,https://www.your-domain.com`
- [ ] All 3 secrets above
- [ ] `TRUSTED_PROXY_CIDRS` (your load balancer CIDRs, e.g., `10.0.0.0/8`)
- [ ] `SMTP_USER` / `SMTP_PASSWORD` (Gmail App Password, 16 chars)
- [ ] `FRONTEND_URL=https://your-domain.com`

### 4. Frontend
- [ ] Build: `npm run build`
- [ ] Deploy static files to CDN/S3
- [ ] Set `VITE_API_URL=https://your-api-domain.com/api`

### 5. Render/Server Config
- [ ] Start command: `python -m alembic upgrade head && exec python -m uvicorn main:app --host 0.0.0.0 --port $PORT`
- [ ] Health check path: `/api/health`
- [ ] Environment variables set in dashboard

### 6. GitHub Actions
- [ ] Add `SCHEDULER_SECRET` to repo secrets
- [ ] Workflow calls `POST https://your-api.com/api/scheduler/event-wake` with `Authorization: Bearer $SCHEDULER_SECRET`

## Post-deployment Verification

```bash
# 1. Health check
curl https://your-api.com/api/health
# {"status":"ok","service":"devnexus-api"}

# 2. Readiness check
curl https://your-api.com/api/ready
# {"status":"ready","checks":{"database":"ok","migrations":"ok","counter_store":"ok"}}

# 3. Admin login
curl -X POST https://your-api.com/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"username":"admin","password":"123456@Qwerty"}'
# Returns 200 with token

# 4. AI Hub admin
curl -H "Authorization: Bearer <token>" https://your-api.com/api/ai-hub/users
# Returns 200 with user list

# 5. Scheduler webhook test
curl -X POST https://your-api.com/api/scheduler/event-wake \
  -H "Authorization: Bearer $SCHEDULER_SECRET"
# Returns 200 with scheduler result
```

## Common Issues

| Error | Fix |
|-------|-----|
| `RuntimeError: Production requires a server database` | Use PostgreSQL, not SQLite |
| `RuntimeError: CORS_ORIGINS must include HTTPS` | Set `CORS_ORIGINS=https://...` |
| `RuntimeError: FACTION_SURVIVAL_TICKET_SECRET` | Generate 64+ char secret, no "placeholder" |
| `503: Realtime scheduler not configured` | Set `SCHEDULER_SECRET` |
| `401 on /api/scheduler/event-wake` | GitHub Actions secret must match server `.env` |
| `alembic: Can't locate revision` | Run `python -m alembic upgrade head` on fresh DB |
| `ModuleNotFoundError: packaging` | Already in requirements.txt |