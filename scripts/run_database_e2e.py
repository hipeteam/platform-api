"""Run seeded database-mode frontend E2E with cleanup on every exit path."""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
BACKEND = ROOT / "dev-backend" if (ROOT / "dev-backend").exists() else ROOT / "backend"
FRONTEND = ROOT / "dev-frontend" if (ROOT / "dev-frontend").exists() else ROOT / "platform-frontend"


def wait_for(url: str, timeout: float = 30) -> None:
    import urllib.request
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=2):
                return
        except Exception:
            time.sleep(0.25)
    raise TimeoutError(f"Timed out waiting for {url}")


def main() -> int:
    work = BACKEND / ".database-e2e"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir()
    database = work / "capital-flow-e2e.db"
    artifacts = work / "artifacts"
    env = os.environ.copy()
    env.update({"DATABASE_URL": f"sqlite:///{database.as_posix()}", "CAPITAL_FLOW_READ_SOURCE": "database", "APP_ENV": "test"})
    processes: list[subprocess.Popen] = []
    backend_port = os.environ.get("CAPITAL_FLOW_E2E_BACKEND_PORT", "18000")
    frontend_port = os.environ.get("CAPITAL_FLOW_E2E_FRONTEND_PORT", "13000")
    seed_mode = os.environ.get("CAPITAL_FLOW_E2E_SEED_MODE", "seeded")
    try:
        subprocess.run([sys.executable, "-m", "alembic", "upgrade", "head"], cwd=BACKEND, env=env, check=True)
        subprocess.run([sys.executable, "scripts/seed_capital_flow_database.py", "--artifact-dir", str(artifacts), "--mode", seed_mode], cwd=BACKEND, env=env, check=True)
        env["CORS_ORIGINS"] = f"http://127.0.0.1:{frontend_port}"
        creationflags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
        processes.append(subprocess.Popen([sys.executable, "-m", "uvicorn", "main:app", "--host", "127.0.0.1", "--port", backend_port], cwd=BACKEND, env=env, creationflags=creationflags))
        wait_for(f"http://127.0.0.1:{backend_port}/api/ready")
        frontend_env = env | {"VITE_CAPITAL_FLOW_SOURCE": "api", "VITE_API_URL": f"http://127.0.0.1:{backend_port}/api", "PLAYWRIGHT_BASE_URL": f"http://127.0.0.1:{frontend_port}", "CORS_ORIGINS": f"http://127.0.0.1:{frontend_port}", "CAPITAL_FLOW_E2E_SEED_MODE": seed_mode}
        npm = "npm.cmd" if os.name == "nt" else "npm"
        npx = "npx.cmd" if os.name == "nt" else "npx"
        processes.append(subprocess.Popen([npm, "run", "dev", "--", "--host", "127.0.0.1", "--port", frontend_port], cwd=FRONTEND, env=frontend_env, creationflags=creationflags))
        wait_for(f"http://127.0.0.1:{frontend_port}")
        return subprocess.run([npx, "playwright", "test", "tests/playwright/database-mode.spec.ts", "--project=chromium", "--project=mobile-320"], cwd=FRONTEND, env=frontend_env, check=False).returncode
    finally:
        for process in reversed(processes):
            if os.name == "nt":
                subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
            else:
                process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
