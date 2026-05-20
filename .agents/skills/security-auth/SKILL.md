# Security & Auth Skill

## Purpose
Ensuring secure API design, proper CORS configuration, and protection against common vulnerabilities.

## Rules
- Strictly manage `CORS_ORIGINS` via environment variables.
- Add security headers (X-Content-Type-Options, X-Frame-Options, CSP).
- Implement rate limiting for public endpoints.
- Never log secrets, keys, or sensitive environment variables.
- Validate all user input using Pydantic and FastAPI's built-in validation.
- Use `allow_credentials=True` only for trusted origins.
- Mask sensitive data in error messages (e.g., DB connection strings).
- Ensure `max_age` is set for CORS preflight caching.

## Validation Checklist
- [ ] Sensitive info (secrets/keys) not committed?
- [ ] CORS origins restricted to known trusted domains?
- [ ] Security headers applied to all responses?
- [ ] Rate limiting implemented where necessary?
- [ ] Input validation covers all edge cases?
- [ ] Error messages do not leak system internals?
