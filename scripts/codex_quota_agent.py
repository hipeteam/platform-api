"""Read quota metadata from the signed-in Codex CLI and sync it to AI Hub.

This collector only uses the local Codex app-server protocol. It never reads or
exports Codex credential files, prompts, repositories, or conversation history.
"""

from __future__ import annotations

import argparse
import asyncio
import getpass
import json
import os
import shutil
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone
from typing import Any

COLLECTOR_VERSION = "0.1.0"


async def _read_response(process: asyncio.subprocess.Process, request_id: int, timeout: float) -> dict[str, Any]:
    assert process.stdout is not None
    while True:
        line = await asyncio.wait_for(process.stdout.readline(), timeout=timeout)
        if not line:
            raise RuntimeError("Codex app-server closed its output before replying.")
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("id") == request_id:
            if "error" in message:
                raise RuntimeError("Codex app-server did not return quota data.")
            result = message.get("result")
            if not isinstance(result, dict):
                raise RuntimeError("Codex app-server returned an invalid response.")
            return result


async def _request(process: asyncio.subprocess.Process, request_id: int, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
    assert process.stdin is not None
    request: dict[str, Any] = {"id": request_id, "method": method}
    if params is not None:
        request["params"] = params
    process.stdin.write((json.dumps(request, separators=(",", ":")) + "\n").encode("utf-8"))
    await process.stdin.drain()
    return await _read_response(process, request_id, timeout=30)


def _start_command() -> tuple[str, ...]:
    executable = shutil.which("codex")
    if not executable:
        raise RuntimeError("Codex CLI was not found. Install it and sign in on this computer first.")
    if os.name == "nt" and executable.lower().endswith((".cmd", ".bat")):
        # Only the fixed app-server subcommand is passed through cmd.exe.
        return (os.environ.get("COMSPEC", "cmd.exe"), "/d", "/s", "/c", f'"{executable}" app-server')
    return (executable, "app-server")


async def read_codex_quota() -> tuple[dict[str, Any], dict[str, Any]]:
    process = await asyncio.create_subprocess_exec(
        *_start_command(),
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
    )
    try:
        await _request(process, 1, "initialize", {"clientInfo": {"name": "ai-hub-quota-agent", "version": COLLECTOR_VERSION}})
        assert process.stdin is not None
        process.stdin.write(b'{"method":"initialized"}\n')
        await process.stdin.drain()
        account = await _request(process, 2, "account/read", {"refreshToken": False})
        limits = await _request(process, 3, "account/rateLimits/read")
        return account, limits
    finally:
        if process.stdin:
            process.stdin.close()
        try:
            await asyncio.wait_for(process.wait(), timeout=3)
        except asyncio.TimeoutError:
            process.kill()
            await process.wait()


def build_payload(account_result: dict[str, Any], limits_result: dict[str, Any]) -> dict[str, Any]:
    windows: list[dict[str, Any]] = []
    buckets = limits_result.get("rateLimitsByLimitId")
    if isinstance(buckets, dict) and buckets:
        snapshots = [(key, item) for key, item in buckets.items() if isinstance(item, dict)]
    else:
        snapshot = limits_result.get("rateLimits")
        snapshots = [("codex", snapshot)] if isinstance(snapshot, dict) else []

    for limit_id, snapshot in snapshots:
        for slot in ("primary", "secondary"):
            window = snapshot.get(slot)
            if not isinstance(window, dict):
                continue
            used = window.get("usedPercent")
            if not isinstance(used, (int, float)):
                continue
            duration = window.get("windowDurationMins")
            reset_epoch = window.get("resetsAt")
            label = f"{limit_id} · {duration} min" if duration else f"{limit_id} · {slot}"
            windows.append({
                "limit_id": str(limit_id),
                "scope": str(limit_id),
                "label": label,
                "used_percent": round(min(100, max(0, float(used))), 3),
                "usage_known": True,
                "window_duration_minutes": duration if isinstance(duration, int) and duration > 0 else None,
                "resets_at": datetime.fromtimestamp(reset_epoch, timezone.utc).isoformat() if isinstance(reset_epoch, (int, float)) else None,
            })

    if not windows:
        raise RuntimeError("Codex did not report any quota windows; no values were sent to AI Hub.")

    account = account_result.get("account") if isinstance(account_result.get("account"), dict) else {}
    email = account.get("email")
    plan = account.get("planType")
    return {
        "provider": "codex",
        "account_email": email if isinstance(email, str) else None,
        "plan_tier": plan if isinstance(plan, str) else None,
        "windows": windows,
        "collector_version": COLLECTOR_VERSION,
    }


def send_snapshot(api_url: str, token: str, payload: dict[str, Any]) -> None:
    endpoint = api_url.rstrip("/") + "/ai-hub/quota-agent/sync"
    request = urllib.request.Request(
        endpoint,
        data=json.dumps(payload, separators=(",", ":")).encode("utf-8"),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json", "Accept": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            if response.status >= 300:
                raise RuntimeError(f"AI Hub rejected the sync request (HTTP {response.status}).")
    except urllib.error.HTTPError as error:
        if error.code in (401, 403):
            raise RuntimeError("Pairing token is invalid or has been revoked.") from None
        raise RuntimeError(f"AI Hub sync failed (HTTP {error.code}).") from None
    except urllib.error.URLError:
        raise RuntimeError("AI Hub could not be reached. Check the API URL and network connection.") from None


async def collect_once(api_url: str, token: str) -> None:
    account, limits = await read_codex_quota()
    payload = build_payload(account, limits)
    await asyncio.to_thread(send_snapshot, api_url, token, payload)
    print(f"Synced {len(payload['windows'])} Codex quota window(s).")


async def main() -> int:
    parser = argparse.ArgumentParser(description="Sync Codex quota from the signed-in local Codex CLI to AI Hub on demand.")
    parser.add_argument("--server", default=os.environ.get("CODEX_QUOTA_API_URL") or os.environ.get("AI_HUB_API_URL"), help="AI Hub API base URL, including /api")
    parser.add_argument("--token", default=os.environ.get("CODEX_QUOTA_AGENT_TOKEN") or os.environ.get("AI_HUB_PAIRING_TOKEN"), help="One-time-issued quota pairing token")
    parser.add_argument("--daemon", action="store_true", help="Run repeatedly in background (default is single on-demand check)")
    parser.add_argument("--interval", type=int, default=86400, help="Polling interval in seconds if --daemon is set (default 86400 = 1 day)")
    args = parser.parse_args()
    if not args.server:
        parser.error("--server is required (or set CODEX_QUOTA_API_URL).")
    if not args.token:
        try:
            args.token = getpass.getpass("Paste the one-time AI Hub pairing token: ")
        except (EOFError, KeyboardInterrupt):
            return 1
    if not args.token:
        parser.error("A pairing token is required.")
    if args.interval < 60:
        parser.error("--interval must be at least 60 seconds.")

    # Default is ON-DEMAND single run:
    if not args.daemon:
        try:
            await collect_once(args.server, args.token)
            return 0
        except Exception as error:
            print(str(error), file=sys.stderr)
            return 1

    # Optional background daemon mode:
    while True:
        try:
            await collect_once(args.server, args.token)
        except Exception as error:  # User-safe local CLI error; no response body or credentials are printed.
            print(str(error), file=sys.stderr)
        await asyncio.sleep(args.interval)


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))
