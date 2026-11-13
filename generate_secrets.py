#!/usr/bin/env python3
"""Generate production secrets for .env"""

import secrets

print("# Production secrets - copy to .env")
print()
print(f"FACTION_SURVIVAL_TICKET_SECRET={secrets.token_urlsafe(48)}")
print(f"SCHEDULER_SECRET={secrets.token_urlsafe(48)}")
print(f"ADMIN_API_KEY={secrets.token_urlsafe(48)}")
print(f"LOVE_LAB_SECRET_SALT={secrets.token_urlsafe(32)}")
print()
print("# Also set these in your deployment:")
print("# - DATABASE_URL (PostgreSQL)")
print("# - CORS_ORIGINS (HTTPS frontend domain)")
print("# - SMTP_USER / SMTP_PASSWORD (Gmail App Password)")
print("# - TRUSTED_PROXY_CIDRS (your LB CIDRs)")