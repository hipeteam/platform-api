# AI Hub Identity Provider — Configuration Required

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Status:** BLOCKED — requires OIDC/JWT identity provider configuration from the customer.
**Audit reference:** C2 in OPTIMIZATION_ROADMAP.md

## Current Behavior

The AI Hub uses `UnconfiguredIdentityVerifier` (`app/services/ai_hub/security.py:28-35`), which is fail-closed: any authentication request returns HTTP 503 with detail "AI Hub authentication is not configured".

The `get_identity_verifier` dependency (`app/services/ai_hub/security.py:262-267`) resolves to:
1. `request.app.state.ai_hub_identity_verifier` (set in `create_app`, `app/main.py:132`)
2. `request.app.state.auth_session_verifier` (AdminSessionVerifier, always set)
3. `UnconfiguredIdentityVerifier()` (fallback)

In non-test environments, `app.state.ai_hub_identity_verifier` is set to `app.state.auth_session_verifier` (line 131-132), so the `UnconfiguredIdentityVerifier` fallback is not reached in normal operation — admin session auth is active. However, OIDC/JWT-based identity verification for end users is not implemented.

## Required Configuration (from customer)

To enable OIDC/JWT identity verification, the following settings must be provided:

| Setting | Description | Source |
|---|---|---|
| `AI_HUB_AUTH_ISSUER` | OIDC issuer URL (e.g., `https://auth.example.com`) | Customer IdP |
| `AI_HUB_AUTH_AUDIENCE` | OIDC audience / client ID | Customer IdP |
| `AI_HUB_AUTH_JWKS_URL` | JWKS endpoint URL (e.g., `https://auth.example.com/.well-known/jwks.json`) | Customer IdP |
| `AI_HUB_AUTH_REQUIRED` | Whether authentication is required (`true`/`false`) | Customer policy |

These map to `Settings` fields in `app/config/settings.py:61-64`.

## Implementation Requirements (when config is provided)

1. Implement an `OidcIdentityVerifier` class implementing the `IdentityVerifier` protocol (`app/services/ai_hub/security.py:24-25`)
2. Verify JWT signatures against the JWKS endpoint
3. Validate issuer, audience, and expiration claims
4. Map OIDC claims to `AuthenticatedIdentity` (issuer, subject, email, display_name, roles, scopes)
5. Cache JWKS keys with appropriate refresh interval
6. Preserve fail-closed behavior: any verification failure returns 401 or 503, never silent pass-through

## Security Rules (non-negotiable)

- **Do not invent** an OIDC issuer, client ID, signing key, or identity provider
- **Preserve fail-closed behavior** until approved configuration is provided
- **Do not introduce** a permissive authentication fallback
- **Document required configuration** (this file)
- **Mark provider integration as BLOCKED** until customer supplies IdP details

## Test Evidence

`test_ai_hub_security_boundary.py` verifies:
- Identity dependency is injectable and reads bearer token (`test_ai_hub_security_boundary.py:14-24`)
- Unconfigured verifier fails closed with 503 (`test_ai_hub_security_boundary.py:27-35`)

These tests must continue to pass after any OIDC implementation.
