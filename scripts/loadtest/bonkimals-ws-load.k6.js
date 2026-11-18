import http from "k6/http";
import ws from "k6/ws";
import { check, sleep } from "k6";

// Bonkimals realtime load test (k6).
// Models N rooms x 8 bot-like WS clients connecting to an existing room code or
// to a pre-created lobby pool supplied via ROOM_CODES (comma-separated).
//
// Required env:
//   BASE_URL   e.g. https://platform-api.example.com or http://127.0.0.1:3000
//   ROOM_CODES comma-separated room codes (or single code) to join/reconnect
// Optional env:
//   TICKET_MODE=none|query   (default: none; uses query token if TOKEN provided)
//   TOKEN                    bearer/session-derived ticket token if required
//   BOT_COUNT                virtual users per room target (default: 8)
//   HOLD_SECONDS             websocket hold duration (default: 60)
//
// Example:
//   k6 run -e BASE_URL=http://127.0.0.1:3000 -e ROOM_CODES=ABC123 scripts/loadtest/bonkimals-ws-load.k6.js

const baseUrl = __ENV.BASE_URL || "http://127.0.0.1:3000";
const roomCodes = (__ENV.ROOM_CODES || "").split(",").map((s) => s.trim()).filter(Boolean);
const botCount = Number(__ENV.BOT_COUNT || 8);
const holdSeconds = Number(__ENV.HOLD_SECONDS || 60);
const ticketMode = __ENV.TICKET_MODE || "none";
const token = __ENV.TOKEN || "";

export const options = {
  scenarios: {
    bonkimals_rooms: {
      executor: "constant-vus",
      vus: Math.max(1, roomCodes.length * botCount),
      duration: `${holdSeconds}s`,
    },
  },
  thresholds: {
    ws_connecting: ["p(99)<1000"],
    checks: ["rate>0.95"],
  },
};

function wsUrlForRoom(code) {
  const http = new URL(baseUrl);
  const proto = http.protocol === "https:" ? "wss:" : "ws:";
  const u = new URL(`${proto}//${http.host}/api/bonkimals/ws/v2`);
  u.searchParams.set("room_code", code);
  if (ticketMode === "query" && token) u.searchParams.set("token", token);
  return u.toString();
}

export default function () {
  const code = roomCodes.length ? roomCodes[__VU % roomCodes.length] : null;
  if (!code) {
    // Health-only fallback when no pre-created rooms are provided.
    const res = http.get(`${baseUrl}/api/health`);
    check(res, { "health 200": (r) => r.status === 200 });
    sleep(1);
    return;
  }

  const url = wsUrlForRoom(code);
  const res = ws.connect(url, {}, function (socket) {
    socket.on("open", function () {
      // lightweight keepalive/input heartbeat to exercise server read path
      socket.setInterval(function () {
        socket.send(JSON.stringify({
          message_type: "input",
          payload: { sequence: 0, tick: 0, flags: 0, move_x: 0, move_z: 0, look_yaw: 0, look_pitch: 0, timestamp_ms: Date.now() }
        }));
      }, 1000);
    });
    socket.setTimeout(function () {
      socket.close();
    }, holdSeconds * 1000);
  });

  check(res, { "ws status 101": (r) => r && r.status === 101 });
  sleep(1);
}