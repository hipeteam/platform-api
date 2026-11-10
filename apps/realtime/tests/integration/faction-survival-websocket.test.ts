import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { randomUUID } from "node:crypto";
import { WebSocket } from "ws";
import { buildServer, type ServerInstance } from "../../src/server.js";
import { FactionSurvivalRoomManager } from "../../src/rooms/faction-survival/faction-survival-room-manager.js";
import { TicketValidator } from "../../src/websocket/ticket-validator.js";
import { config } from "../../src/config/index.js";

class MessageQueue {
  private messages: Record<string, unknown>[] = [];
  private waiters: Array<{
    predicate: (message: Record<string, unknown>) => boolean;
    resolve: (message: Record<string, unknown>) => void;
    timer: NodeJS.Timeout;
  }> = [];

  constructor(socket: WebSocket) {
    socket.on("message", (data) => {
      const message = JSON.parse(data.toString()) as Record<string, unknown>;
      const waiterIndex = this.waiters.findIndex(({ predicate }) => predicate(message));
      if (waiterIndex === -1) {
        this.messages.push(message);
      } else {
        const [waiter] = this.waiters.splice(waiterIndex, 1);
        clearTimeout(waiter.timer);
        waiter.resolve(message);
      }
    });
  }

  public waitFor(predicate: (message: Record<string, unknown>) => boolean): Promise<Record<string, unknown>> {
    const messageIndex = this.messages.findIndex(predicate);
    if (messageIndex !== -1) return Promise.resolve(this.messages.splice(messageIndex, 1)[0]);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Timed out waiting for WebSocket message")), 3000);
      this.waiters.push({ predicate, resolve, timer });
    });
  }
}

describe("Faction Survival WebSocket room integration", () => {
  let server: ServerInstance;
  let wsUrl: string;
  const ticketSecret = "test_faction_survival_secret_32_characters";

  beforeAll(async () => {
    config.port = 0;
    const roomManager = new FactionSurvivalRoomManager(new TicketValidator(ticketSecret), 400);
    server = buildServer(undefined, undefined, roomManager);
    await server.start();
    const address = server.app.server.address();
    if (!address || typeof address === "string") throw new Error("Realtime server did not bind a TCP port");
    wsUrl = `ws://127.0.0.1:${address.port}/api/realtime/games/faction-survival/ws`;
  });

  afterAll(async () => {
    await server.stop();
  });

  async function connectPlayer(playerId: string, roomId: string) {
    const socket = new WebSocket(wsUrl);
    await new Promise<void>((resolve, reject) => {
      socket.once("open", resolve);
      socket.once("error", reject);
    });
    const messages = new MessageQueue(socket);
    const ticket = new TicketValidator(ticketSecret).generateTicket({
      ticketId: `ticket-${playerId}`,
      playerId,
      roomId,
      gameId: "faction-survival",
      protocolVersion: 1,
      expiresAt: Date.now() + 60_000,
    });
    socket.send(JSON.stringify({
      protocol: "v1",
      type: "FS_JOIN",
      roomId,
      ticket,
      preferredRole: "AUTO",
      selectedClass: "WARRIOR",
    }));
    const joined = await messages.waitFor((message) => message.type === "FS_ROOM_JOINED");
    return { socket, messages, joined };
  }

  async function startTwoPlayerMatch(
    first: Awaited<ReturnType<typeof connectPlayer>>,
    second: Awaited<ReturnType<typeof connectPlayer>>,
    roomId: string
  ) {
    const firstReady = first.messages.waitFor(
      (message) => message.type === "FS_LOBBY_STATE" && message.canStart === false
    );
    const secondReady = second.messages.waitFor(
      (message) => message.type === "FS_LOBBY_STATE" && message.canStart === true
    );
    first.socket.send(JSON.stringify({ protocol: "v1", type: "FS_SET_READY", roomId, ready: true }));
    await firstReady;
    second.socket.send(JSON.stringify({ protocol: "v1", type: "FS_SET_READY", roomId, ready: true }));
    await secondReady;

    const matchStart = first.messages.waitFor(
      (message) => message.type === "FS_MATCH_EVENT" && message.eventType === "MATCH_START"
    );
    const snapshot = first.messages.waitFor(
      (message) => message.type === "FS_STATE_SNAPSHOT" && message.status === "ACTIVE"
    );
    first.socket.send(JSON.stringify({ protocol: "v1", type: "FS_START_MATCH", roomId }));
    await Promise.all([matchStart, snapshot]);
  }

  it("authenticates tickets, enforces host/ready start, and streams authoritative match state", async () => {
    const roomId = "fs-room-ws-integration";
    const first = await connectPlayer("fs-host", roomId);
    expect(first.joined.hostPlayerId).toBe("fs-host");
    expect(first.joined.isHost).toBe(true);

    const second = await connectPlayer("fs-guest", roomId);
    expect(second.joined.isHost).toBe(false);

    const nonHostStart = second.messages.waitFor(
      (message) => message.type === "FS_ERROR" && message.code === "HOST_ONLY"
    );
    second.socket.send(JSON.stringify({ protocol: "v1", type: "FS_START_MATCH", roomId }));
    await nonHostStart;

    const notReady = first.messages.waitFor(
      (message) => message.type === "FS_ERROR" && message.code === "LOBBY_NOT_READY"
    );
    first.socket.send(JSON.stringify({ protocol: "v1", type: "FS_START_MATCH", roomId }));
    await notReady;

    const firstReadyState = first.messages.waitFor(
      (message) => message.type === "FS_LOBBY_STATE" && message.canStart === false
    );
    first.socket.send(JSON.stringify({ protocol: "v1", type: "FS_SET_READY", roomId, ready: true }));
    await firstReadyState;

    const readyState = first.messages.waitFor(
      (message) => message.type === "FS_LOBBY_STATE" && message.canStart === true
    );
    second.socket.send(JSON.stringify({ protocol: "v1", type: "FS_SET_READY", roomId, ready: true }));
    await readyState;

    const matchStart = first.messages.waitFor(
      (message) => message.type === "FS_MATCH_EVENT" && message.eventType === "MATCH_START"
    );
    const snapshot = first.messages.waitFor(
      (message) => message.type === "FS_STATE_SNAPSHOT" && message.status === "ACTIVE"
    );
    first.socket.send(JSON.stringify({ protocol: "v1", type: "FS_START_MATCH", roomId }));
    await Promise.all([matchStart, snapshot]);

    first.socket.close();
    second.socket.close();
  });

  it("restores a disconnected player within the grace period", async () => {
    const roomId = "fs-room-reconnect-test";
    const host = await connectPlayer("fs-reconnect-host", roomId);
    const guest = await connectPlayer("fs-reconnect-guest", roomId);
    await startTwoPlayerMatch(host, guest, roomId);

    const disconnected = host.messages.waitFor(
      (message) => message.type === "FS_MATCH_EVENT" && message.eventType === "PLAYER_DISCONNECTED"
    );
    guest.socket.close();
    await disconnected;

    const reconnected = host.messages.waitFor(
      (message) => message.type === "FS_MATCH_EVENT" && message.eventType === "PLAYER_RECONNECTED"
    );
    const resumed = await connectPlayer("fs-reconnect-guest", roomId);
    await reconnected;
    expect(resumed.joined.isHost).toBe(false);
    const snapshot = await resumed.messages.waitFor(
      (message) => message.type === "FS_STATE_SNAPSHOT" && message.status === "ACTIVE"
    );
    expect((snapshot.players as Array<{ playerId: string }>).some(
      (player) => player.playerId === "fs-reconnect-guest"
    )).toBe(true);

    host.socket.close();
    resumed.socket.close();
  });

  it("removes a player after the grace period and broadcasts the updated snapshot", async () => {
    const roomId = "fs-room-disconnect-expiry-test";
    const host = await connectPlayer("fs-expiry-host", roomId);
    const guest = await connectPlayer("fs-expiry-guest", roomId);
    await startTwoPlayerMatch(host, guest, roomId);

    const removed = host.messages.waitFor(
      (message) => message.type === "FS_MATCH_EVENT" &&
        message.eventType === "PLAYER_REMOVED" &&
        message.actorPlayerId === "fs-expiry-guest"
    );
    guest.socket.close();
    const removedEvent = await removed;
    expect(removedEvent.payload).toMatchObject({
      faction: expect.any(String),
      reason: "DISCONNECT_GRACE_EXPIRED",
    });

    const snapshot = await host.messages.waitFor(
      (message) => message.type === "FS_STATE_SNAPSHOT" &&
        !(message.players as Array<{ playerId: string }>).some(
          (player) => player.playerId === "fs-expiry-guest"
        )
    );
    expect(snapshot.status).toBe("ACTIVE");

    const expiredSocket = new WebSocket(wsUrl);
    await new Promise<void>((resolve, reject) => {
      expiredSocket.once("open", resolve);
      expiredSocket.once("error", reject);
    });
    const expiredMessages = new MessageQueue(expiredSocket);
    const expiredTicket = new TicketValidator(ticketSecret).generateTicket({
      ticketId: "ticket-fs-expired-reconnect",
      playerId: "fs-expiry-guest",
      roomId,
      gameId: "faction-survival",
      protocolVersion: 1,
      expiresAt: Date.now() + 60_000,
    });
    expiredSocket.send(JSON.stringify({
      protocol: "v1",
      type: "FS_JOIN",
      roomId,
      ticket: expiredTicket,
      preferredRole: "AUTO",
      selectedClass: "WARRIOR",
    }));
    await expiredMessages.waitFor(
      (message) => message.type === "FS_ERROR" && message.code === "RECONNECT_GRACE_EXPIRED"
    );
    expiredSocket.close();
    host.socket.close();
  });

  it("rejects a reused single-use connection ticket", async () => {
    const roomId = "fs-room-replay-test";
    const ticket = new TicketValidator(ticketSecret).generateTicket({
      ticketId: "ticket-replay",
      playerId: "fs-replay-player",
      roomId,
      gameId: "faction-survival",
      protocolVersion: 1,
      expiresAt: Date.now() + 60_000,
    });
    const joinMessage = JSON.stringify({
      protocol: "v1",
      type: "FS_JOIN",
      roomId,
      ticket,
      preferredRole: "AUTO",
      selectedClass: "WARRIOR",
    });

    const first = new WebSocket(wsUrl);
    await new Promise<void>((resolve, reject) => {
      first.once("open", resolve);
      first.once("error", reject);
    });
    const firstMessages = new MessageQueue(first);
    first.send(joinMessage);
    await firstMessages.waitFor((message) => message.type === "FS_ROOM_JOINED");
    first.close();

    const second = new WebSocket(wsUrl);
    await new Promise<void>((resolve, reject) => {
      second.once("open", resolve);
      second.once("error", reject);
    });
    const secondMessages = new MessageQueue(second);
    second.send(joinMessage);
    const rejected = await secondMessages.waitFor(
      (message) => message.type === "FS_ERROR" && message.code === "TICKET_ALREADY_USED"
    );
    expect(rejected.message).toBe("Connection ticket is invalid or expired.");
    second.close();
  });

  it("allows one movement intent per simulation tick without consuming the control-message budget", async () => {
    const { socket, messages } = await connectPlayer("fs-input-rate-player", "fs-input-rate-room");

    const pong = messages.waitFor((message) => message.type === "FS_PONG");
    socket.send(JSON.stringify({ protocol: "v1", type: "FS_PING", timestamp: Date.now() }));
    await pong;

    for (let i = 0; i < 30; i += 1) {
      socket.send(JSON.stringify({
        protocol: "v1",
        type: "FS_INPUT_INTENT",
        roomId: "fs-input-rate-room",
        actionId: randomUUID(),
        dx: 1,
        dy: 0,
        facing: "RIGHT",
        isRunning: false,
      }));
    }

    const snapshot = messages.waitFor((message) => message.type === "FS_STATE_SNAPSHOT");
    socket.send(JSON.stringify({
      protocol: "v1",
      type: "FS_REQUEST_SNAPSHOT",
      roomId: "fs-input-rate-room",
    }));
    await snapshot;

    const limited = messages.waitFor(
      (message) => message.type === "FS_ERROR" && message.code === "RATE_LIMITED"
    );
    socket.send(JSON.stringify({
      protocol: "v1",
      type: "FS_INPUT_INTENT",
      roomId: "fs-input-rate-room",
      actionId: randomUUID(),
      dx: 1,
      dy: 0,
      facing: "RIGHT",
      isRunning: false,
    }));
    await limited;
    socket.close();
  });
});
