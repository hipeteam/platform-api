# Realtime Server Foundation

The former Node.js/Fastify realtime runtime has been retired. Active realtime
game endpoints are hosted by the existing FastAPI application:

- Faction Survival: `/api/realtime/games/faction-survival/ws`
- Anima Arena: `/api/battle-pets/ws/pvp/{room_id}`
- Slither Arena: `/api/slither/ws/{room_id}`
- Scheduled wake: `POST /api/scheduler/event-wake`

The Node-only generic `/ws` protocol for PvP 1v1 and World Boss had no current
repository clients and was intentionally retired rather than kept as a second
runtime. The standalone Render service, Node package, and Node CI job have
been removed. See the repository deployment runbook for the FastAPI setup.
