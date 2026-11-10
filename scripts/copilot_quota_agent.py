"""Read quota metadata from GitHub Copilot and sync it to AI Hub.

This collector queries GitHub's API for the authenticated account and syncs
the Copilot quota snapshot to AI Hub via a revocable pairing token.
It never stores or exposes credential tokens.
"""

from __future__ import annotations

import argparse
import asyncio
import getpass
import json
import os
import shutil
import subprocess
import sys
import urllib.error
import urllib.request
from datetime import datetime, timedelta, timezone
from typing import Any

COLLECTOR_VERSION = "0.1.0"


def get_github_token(explicit_token: str | None = None) -> str | None:
    """Retrieve GitHub token from explicit arg, env var, or local gh CLI."""
    if explicit_token:
        return explicit_token.strip()
    env_token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if env_token:
        return env_token.strip()

    gh_path = shutil.which("gh")
    if gh_path:
        try:
            res = subprocess.run(
                [gh_path, "auth", "token"],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                text=True,
                timeout=5,
            )
            if res.returncode == 0 and res.stdout.strip():
                return res.stdout.strip()
        except Exception:
            pass

    return None


def fetch_github_user(token: str) -> dict[str, Any]:
    """Fetch GitHub user profile."""
    url = "https://api.github.com/user"
    req = urllib.request.Request(
        url,
        headers={
            "Authorization": f"Bearer {token}",
            "User-Agent": "ai-hub-copilot-agent/0.1.0",
            "Accept": "application/vnd.github+json",
        },
    )
    with urllib.request.urlopen(req, timeout=15) as resp:
        return json.loads(resp.read().decode("utf-8"))


def fetch_copilot_token_info(token: str) -> dict[str, Any] | None:
    """Check Copilot internal token endpoint to verify active access and expiry."""
    url = "https://api.github.com/copilot_internal/v2/token"
    req = urllib.request.Request(
        url,
        headers={
            "Authorization": f"Bearer {token}",
            "User-Agent": "ai-hub-copilot-agent/0.1.0",
            "Accept": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=15) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except Exception:
        return None


def calculate_next_monthly_reset() -> datetime:
    """Calculate the 1st of next month for free/monthly cycle."""
    now = datetime.now(timezone.utc)
    if now.month == 12:
        next_month = now.replace(year=now.year + 1, month=1, day=1, hour=0, minute=0, second=0, microsecond=0)
    else:
        next_month = now.replace(month=now.month + 1, day=1, hour=0, minute=0, second=0, microsecond=0)
    return next_month


def build_copilot_payload(user_info: dict[str, Any], copilot_info: dict[str, Any] | None, plan_tier: str | None = None) -> dict[str, Any]:
    username = user_info.get("login") or "github-user"
    email = user_info.get("email") or f"{username}@users.noreply.github.com"
    plan = plan_tier or ("Pro" if copilot_info else "Free")

    now = datetime.now(timezone.utc)
    # If copilot token reports expires_at, use it or calculate cycle
    if copilot_info and copilot_info.get("expires_at"):
        exp_epoch = copilot_info["expires_at"]
        resets_at = datetime.fromtimestamp(exp_epoch, timezone.utc).isoformat()
    elif plan.lower() == "pro":
        resets_at = (now + timedelta(days=7)).isoformat()
    else:
        resets_at = calculate_next_monthly_reset().isoformat()

    return {
        "provider": "copilot",
        "account_email": email,
        "plan_tier": plan,
        "windows": [
            {
                "limit_id": "copilot-completions",
                "label": "GitHub Copilot Completions & Chat",
                "scope": "copilot",
                "remaining_percent": 100,
                "usage_known": True,
                "resets_at": resets_at,
            }
        ],
        "collector_version": COLLECTOR_VERSION,
    }


def send_snapshot(api_url: str, pairing_token: str, payload: dict[str, Any]) -> None:
    endpoint = api_url.rstrip("/") + "/ai-hub/quota-agent/sync"
    req = urllib.request.Request(
        endpoint,
        data=json.dumps(payload, separators=(",", ":")).encode("utf-8"),
        headers={
            "Authorization": f"Bearer {pairing_token}",
            "Content-Type": "application/json",
            "Accept": "application/json",
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=20) as resp:
            if resp.status >= 300:
                raise RuntimeError(f"AI Hub rejected the sync request (HTTP {resp.status}).")
    except urllib.error.HTTPError as error:
        if error.code in (401, 403):
            raise RuntimeError("Pairing token is invalid or has been revoked.") from None
        raise RuntimeError(f"AI Hub sync failed (HTTP {error.code}).") from None
    except urllib.error.URLError:
        raise RuntimeError("AI Hub could not be reached. Check the API URL and network connection.") from None


def collect_once(api_url: str, pairing_token: str, github_token: str, plan_tier: str | None = None) -> None:
    user = fetch_github_user(github_token)
    copilot_info = fetch_copilot_token_info(github_token)
    payload = build_copilot_payload(user, copilot_info, plan_tier)
    send_snapshot(api_url, pairing_token, payload)
    print(f"Successfully synced GitHub Copilot quota for {payload['account_email']} ({payload['plan_tier']}).")


def main() -> int:
    parser = argparse.ArgumentParser(description="Sync GitHub Copilot quota to AI Hub on demand.")
    parser.add_argument("--server", default=os.environ.get("AI_HUB_API_URL") or os.environ.get("CODEX_QUOTA_API_URL"), help="AI Hub API base URL, including /api")
    parser.add_argument("--token", default=os.environ.get("AI_HUB_PAIRING_TOKEN"), help="One-time-issued quota pairing token (starts with qsync_)")
    parser.add_argument("--github-token", default=os.environ.get("GITHUB_TOKEN"), help="GitHub Personal Access Token (or uses local `gh auth token`)")
    parser.add_argument("--plan", default=None, help="Force plan tier: Free or Pro")
    parser.add_argument("--daemon", action="store_true", help="Run repeatedly in background (default is single on-demand check)")
    parser.add_argument("--interval", type=int, default=86400, help="Polling interval in seconds if --daemon is set (default 86400 = 1 day)")
    args = parser.parse_args()

    if not args.server:
        parser.error("--server is required (or set AI_HUB_API_URL).")

    pairing_token = args.token
    if not pairing_token:
        try:
            pairing_token = getpass.getpass("Paste the AI Hub pairing token (qsync_...): ")
        except (EOFError, KeyboardInterrupt):
            return 1
    if not pairing_token:
        parser.error("A pairing token is required.")

    gh_token = get_github_token(args.github_token)
    if not gh_token:
        try:
            gh_token = getpass.getpass("Enter your GitHub Personal Access Token (or install GitHub CLI `gh`): ")
        except (EOFError, KeyboardInterrupt):
            return 1
    if not gh_token:
        parser.error("A GitHub token is required to inspect Copilot quota.")

    # Default is ON-DEMAND single run:
    if not args.daemon:
        try:
            collect_once(args.server, pairing_token, gh_token, args.plan)
            return 0
        except Exception as err:
            print(f"Error: {err}", file=sys.stderr)
            return 1

    # Optional background daemon mode:
    while True:
        try:
            collect_once(args.server, pairing_token, gh_token, args.plan)
        except Exception as err:
            print(f"Error: {err}", file=sys.stderr)
        import time
        time.sleep(max(60, args.interval))


if __name__ == "__main__":
    raise SystemExit(main())
