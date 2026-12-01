---
name: security-auth
description: "Handle backend CORS, headers, rate limiting, session cookies, environment config, and secret safety."
---

# Security And Auth (Backend)

## Name
security-auth

## Description
Handle backend CORS, headers, rate limiting, session cookies, environment config, and secret safety.

## When To Use
- Changing `app/main.py` middleware, CORS, or security headers.
- Changing `app/routes/auth.py`, `app/services/auth_service.py`, `app/services/ai_hub/security.py`, or rate limiting.
- Changing `.env.example`, `app/config/settings.py`, or integration credentials.
- Reviewing public URL, GitHub release, or Google Drive related settings.

## Concise Rules
- Do not hardcode secrets, service account JSON, API keys, tokens, or production-only URLs.
- Do not log full `DATABASE_URL` or credential-bearing config values.
- Keep CORS origins environment-controlled and as narrow as practical.
- Keep preview/deploy origin regex values in settings or env, not hardcoded in app startup.
- Use `allow_credentials=True` only with trusted explicit origins.
- Preserve security headers unless replacing them with a stronger equivalent.
- Maintain unified authentication through `app/services/auth_service.py` (`POST /api/auth/login`); do not reintroduce retired login endpoints.
- Keep `.env.example` placeholders safe and non-sensitive.
- Integration credentials must have matching settings fields and package dependencies.

## Validation Checklist
- No secrets or credential material are added to source.
- Errors and logs do not expose connection strings or tokens.
- CORS changes still support local frontend development and intended extension origins.
- Security headers apply to normal API responses.
- New config has safe defaults and clear environment variable names.
