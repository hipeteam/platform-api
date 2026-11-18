# Bonkimals Realtime Load Test (Wave 7)

This folder provides a lightweight `k6` WebSocket load script for exercising
Bonkimals room fanout and WS handling under constrained resources.

## Prerequisites
- `k6` installed locally or in CI runner.
- A running `platform-api` instance.
- One or more **pre-created/joinable room codes** (the script does not create
  authenticated rooms because room creation/join requires app auth/ticket flow).

## Run

```bash
# Example: 4 rooms x 8 virtual clients = 32 VUs for 60s
k6 run \
  -e BASE_URL=http://127.0.0.1:3000 \
  -e ROOM_CODES=ROOMA1,ROOMB2,ROOMC3,ROOMD4 \
  -e BOT_COUNT=8 \
  -e HOLD_SECONDS=60 \
  scripts/loadtest/bonkimals-ws-load.k6.js
```

With ticket/query token (if your environment requires it):

```bash
k6 run \
  -e BASE_URL=https://<api-host> \
  -e ROOM_CODES=<code1>,<code2> \
  -e TICKET_MODE=query \
  -e TOKEN=<ws-ticket-or-token> \
  scripts/loadtest/bonkimals-ws-load.k6.js
```

## Recommended constrained container profile (Gate target)

Run the server with Render-like limits and observe tick/CPU/RAM while load runs:

```bash
docker run --rm --cpus 0.5 --memory 512m -p 3000:3000 \
  -e PORT=3000 -e DATABASE_URL=<db-url> -e JWT_SECRET=<secret> \
  -e BONKIMALS_TICKET_SECRET=<secret> -e ENVIRONMENT=production \
  platform-api:wave7
```

Capture during test:
- `GET /metrics` (`platform_api_bonkimals_rooms_active`, request counters)
- container stats (`docker stats`) for RSS/CPU
- server logs for tick/panic/drain warnings

## Pass thresholds (Wave 7 target)
- Tick p99 < 16.6 ms under target room/bot load
- Process/container RAM < 120 MB for the exercised scenario
- No sustained 5xx growth, no websocket connect storm failures, no panic traces
- Graceful shutdown: `SIGTERM` stops new room creation, broadcasts
  `server_restarting`, drains active rooms, exits within drain timeout

## Notes
- `ws_connecting p(99)<1000ms` is a script-level smoke threshold; validate game
  tick p99 and memory from server metrics/logs/container telemetry.
- For production Supabase validation, run `sqlx migrate run` against a clone or
  staging database first, then against the target pooler (`:6543`) during a
  controlled maintenance window.