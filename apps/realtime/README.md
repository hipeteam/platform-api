# GoPet Online — Realtime Server Foundation

The authoritative WebSocket realtime game server for GoPet Online, built with Fastify, TypeScript, and Zod.

## Features & Standards Implemented

- **Framework**: Fastify with `@fastify/websocket` on Node.js runtime.
- **Protocol Versioning**: Envelope protocol version `v1` enforced across all inbound messages.
- **Zero-Trust Validation**: Every inbound WebSocket payload is parsed and strictly validated with Zod. Malformed or oversized payloads are rejected.
- **Security & Secret Redaction**: Structured logging powered by Pino with automatic redaction of `ticket`, `authorization`, `secret`, and `token` fields.
- **Short-Lived Connection Tickets**: HMAC-signed, room/game-scoped tickets with process-local single-use nonce checks. Cross-process/restart replay protection is not yet durable.
- **Lifecycle & Health Probes**:
  - `GET /health`: Liveness probe for Render Free wake-up checks.
  - `GET /ready`: Readiness probe (reports 503 during graceful drain).
  - `GET /version`: Reports running version and protocol.
  - `GET /metrics`: Protected metrics endpoint (requires `x-admin-key`).
- **Resilience**:
  - Heartbeat monitoring: PING/PONG tracking with automatic timeout disconnect (60s).
  - Rate limiting: Rejection of message floods (exceeding 120 msgs/min).
  - Payload caps: Rejection of messages exceeding 64KB (`MAX_PAYLOAD_BYTES`).
  - Graceful Shutdown: `SIGTERM` / `SIGINT` triggers drain mode, notifies clients, and closes server cleanly.

## Getting Started

### 1. Install Dependencies
```bash
npm install
```

### 2. Configure Environment
Copy `.env.example` to `.env`:
```bash
cp .env.example .env
```

### 3. Run Development Server
```bash
npm run dev
```

### 4. Build Production Bundle
```bash
npm run build
```

### 5. Run Test Suite
```bash
npm test
```

## Protocol Overview

### WebSocket Endpoint: `/ws`

#### Inbound Messages (Client -> Server)
```json
// Heartbeat
{ "protocol": "v1", "type": "PING", "timestamp": 1700000000 }

// Room Join (Requires Ticket)
{ "protocol": "v1", "type": "ROOM_JOIN", "ticket": "<signed_ticket>", "roomId": "room_123" }

// Action Submission
{ "protocol": "v1", "type": "BATTLE_ACTION", "roomId": "room_123", "turnId": 1, "actionId": "<uuid>", "petInstanceId": "pet_1", "skillId": "skill_1", "targetId": "target_1" }
```

#### Outbound Messages (Server -> Client)
```json
// Success
{ "protocol": "v1", "type": "ROOM_JOINED", "timestamp": "...", "data": { "roomId": "...", "playerId": "..." } }

// Error
{ "protocol": "v1", "type": "ERROR", "timestamp": "...", "data": { "code": "TICKET_INVALID", "message": "..." } }
```

### Faction Survival WebSocket

Faction Survival uses the isolated `GET /api/realtime/games/faction-survival/ws` endpoint. The client joins with a short-lived, room-scoped ticket, receives `FS_ROOM_JOINED` and `FS_LOBBY_STATE`, marks itself ready with `FS_SET_READY`, and only the first connected room member (the host) may send `FS_START_MATCH` after at least two players are present and all joined players are ready. Rooms support up to ten players. This game-specific lifecycle does not change the existing `/ws` protocol.

The client currently exposes these server-resolved class skills: Warrior `HEAVY_STRIKE` and `WHIRLWIND`; Ranger `MULTI_SHOT`; Tank `SHIELD_WALL` and `FORTIFY`. Multi Shot respects its configured hit count and aim/range; Whirlwind hits valid opponents in melee range; Shield Wall reduces incoming damage for nearby allies for its configured duration; Fortify boosts the Tank's repairs for its configured duration. Other catalogued skills are acknowledged as unsupported until their required AI, collision, area, or trap systems exist, and do not consume cooldowns.

The in-memory room, ticket nonce, scheduler configuration and scheduler run history are process-local. Do not treat them as durable across service restarts; durable ticket consumption and match recovery remain separate production readiness gates.
