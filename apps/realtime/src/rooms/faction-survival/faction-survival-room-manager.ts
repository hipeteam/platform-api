import type { WebSocket } from "ws";
import { config } from "../../config/index.js";
import {
  FS_PROTOCOL_VERSION,
  FsInboundMessageSchema,
  type FsJoinMessage,
} from "../../protocol/faction-survival-schemas.js";
import { logger } from "../../logger.js";
import { ConnectionRateLimiter } from "../../websocket/rate-limiter.js";
import { TicketValidator } from "../../websocket/ticket-validator.js";
import { FactionSurvivalEngine } from "./faction-survival-engine.js";
import { MAX_PLAYERS } from "./lobby-balancer.js";

const GAME_ID = "faction-survival";
const SIMULATION_TICK_MS = 1000 / 30;
const MAX_INPUTS_PER_SECOND = 30;
const SNAPSHOT_EVERY_TICKS = 3;

interface ConnectedClient {
  roomId?: string;
  playerId?: string;
  rateLimiter: ConnectionRateLimiter;
  inputRateLimiter: ConnectionRateLimiter;
  lastRateLimitNotificationAtMs: number;
}

interface FactionSurvivalRoom {
  engine: FactionSurvivalEngine;
  hostPlayerId: string;
  joinedAt: Map<string, number>;
  clients: Map<string, WebSocket>;
  disconnectedAt: Map<string, number>;
  disconnectTimers: Map<string, NodeJS.Timeout>;
  expiredPlayerIds: Set<string>;
  tickTimer?: NodeJS.Timeout;
  tickCount: number;
}

export class FactionSurvivalRoomManager {
  private readonly rooms = new Map<string, FactionSurvivalRoom>();
  private readonly clients = new WeakMap<WebSocket, ConnectedClient>();
  private draining = false;

  constructor(
    private readonly ticketValidator = new TicketValidator(config.factionSurvivalTicketSecret),
    private readonly reconnectGraceMs = 60_000
  ) {}

  public registerConnection(socket: WebSocket): void {
    this.clients.set(socket, {
      rateLimiter: new ConnectionRateLimiter(),
      inputRateLimiter: new ConnectionRateLimiter(MAX_INPUTS_PER_SECOND, 1000),
      lastRateLimitNotificationAtMs: Number.NEGATIVE_INFINITY,
    });
  }

  public handleMessage(socket: WebSocket, rawData: Buffer | string): void {
    const client = this.clients.get(socket);
    if (!client) {
      this.sendRateLimited(socket);
      return;
    }

    let payload: unknown;
    try {
      payload = JSON.parse(rawData.toString());
    } catch {
      if (!client.rateLimiter.checkLimit()) {
        this.sendRateLimited(socket, client);
        return;
      }
      this.sendError(socket, "INVALID_MESSAGE", "Message must be valid JSON.");
      return;
    }

    const parsed = FsInboundMessageSchema.safeParse(payload);
    if (!parsed.success) {
      if (!client.rateLimiter.checkLimit()) {
        this.sendRateLimited(socket, client);
        return;
      }
      this.sendError(socket, "INVALID_MESSAGE", "Message does not match the game protocol.");
      return;
    }

    const limiter = parsed.data.type === "FS_INPUT_INTENT"
      ? client.inputRateLimiter
      : client.rateLimiter;
    if (!limiter.checkLimit()) {
      this.sendRateLimited(socket, client);
      return;
    }

    if (parsed.data.type === "FS_PING") {
      this.send(socket, {
        protocol: FS_PROTOCOL_VERSION,
        type: "FS_PONG",
        timestamp: parsed.data.timestamp,
      });
      return;
    }

    if (parsed.data.type === "FS_JOIN") {
      this.join(socket, client, parsed.data);
      return;
    }

    if (!client.roomId || !client.playerId) {
      this.sendError(socket, "UNAUTHORIZED", "Join a room before sending game commands.");
      return;
    }

    if (parsed.data.roomId !== client.roomId) {
      this.sendError(socket, "ROOM_MISMATCH", "Command is for a different room.");
      return;
    }

    const room = this.rooms.get(client.roomId);
    if (!room || room.clients.get(client.playerId) !== socket) {
      this.sendError(socket, "NOT_ROOM_MEMBER", "This connection is not a room member.");
      return;
    }

    switch (parsed.data.type) {
      case "FS_INPUT_INTENT":
        room.engine.handleInput(client.playerId, parsed.data);
        break;
      case "FS_ACTION_INTENT": {
        const ack = room.engine.handleAction(client.playerId, parsed.data);
        this.send(socket, ack);
        this.broadcastEvents(room, room.engine.drainEvents());
        break;
      }
      case "FS_REQUEST_SNAPSHOT":
        this.send(socket, room.engine.generateSnapshot());
        break;
      case "FS_SET_READY":
        this.setReady(room, client.playerId, parsed.data.ready, socket);
        break;
      case "FS_START_MATCH":
        this.startMatch(room, client.playerId, socket);
        break;
      case "FS_LEAVE_MATCH":
        this.leaveMatch(room, client.playerId, socket);
        break;
    }
  }

  public handleDisconnect(socket: WebSocket): void {
    const client = this.clients.get(socket);
    if (!client?.roomId || !client.playerId) return;

    const room = this.rooms.get(client.roomId);
    if (!room || room.clients.get(client.playerId) !== socket) return;

    room.clients.delete(client.playerId);
    if (room.engine.isMatchActive) {
      if (!room.disconnectedAt.has(client.playerId)) {
        const disconnectedAt = Date.now();
        room.disconnectedAt.set(client.playerId, disconnectedAt);
        this.broadcastEvents(
          room,
          room.engine.recordPlayerConnection(client.playerId, "PLAYER_DISCONNECTED", disconnectedAt)
        );
        const timer = setTimeout(
          () => this.expireDisconnectedPlayer(room, client.playerId!, disconnectedAt),
          this.reconnectGraceMs
        );
        timer.unref();
        room.disconnectTimers.set(client.playerId, timer);
      }
      return;
    }

    if (!room.engine.lobby.isLocked) {
      room.engine.lobby.removePlayer(client.playerId);
      room.joinedAt.delete(client.playerId);
      if (room.hostPlayerId === client.playerId) {
        const nextHost = room.engine.getLobbyPlayers()
          .sort((a, b) => (room.joinedAt.get(a.playerId) ?? 0) - (room.joinedAt.get(b.playerId) ?? 0))[0];
        if (nextHost) room.hostPlayerId = nextHost.playerId;
      }
      this.broadcastLobbyState(room);
    }

    if (room.clients.size === 0 && (!room.engine.lobby.isLocked || !room.engine.isMatchActive)) {
      this.removeRoom(room.engine.roomId);
    }
  }

  public shutdown(): void {
    this.draining = true;
    for (const [roomId, room] of this.rooms) {
      if (room.tickTimer) clearInterval(room.tickTimer);
      this.clearDisconnectTimers(room);
      for (const socket of room.clients.values()) {
        this.sendError(socket, "SERVER_DRAINING", "Server is restarting. Reconnect shortly.");
        socket.close(1012, "Server restarting");
      }
      this.rooms.delete(roomId);
    }
  }

  private join(
    socket: WebSocket,
    client: ConnectedClient,
    message: FsJoinMessage
  ): void {
    if (this.draining) {
      this.sendError(socket, "SERVER_DRAINING", "Server is restarting. Try again shortly.");
      socket.close(1012, "Server restarting");
      return;
    }
    if (client.roomId) {
      this.sendError(socket, "ALREADY_JOINED", "This connection already joined a room.");
      return;
    }

    const result = this.ticketValidator.validateTicket(message.ticket, message.roomId, GAME_ID);
    const ticket = result.payload;
    if (
      !result.valid ||
      !ticket ||
      ticket.protocolVersion !== 1 ||
      typeof ticket.playerId !== "string" ||
      !ticket.playerId ||
      typeof ticket.nonce !== "string" ||
      !ticket.nonce ||
      typeof ticket.expiresAt !== "number"
    ) {
      this.sendError(socket, result.errorCode ?? "TICKET_INVALID", "Connection ticket is invalid or expired.");
      socket.close(1008, "Invalid connection ticket");
      return;
    }

    let room = this.rooms.get(message.roomId);
    if (!room) {
      const engine = new FactionSurvivalEngine(message.roomId);
      room = {
        engine,
        hostPlayerId: ticket.playerId,
        joinedAt: new Map(),
        clients: new Map(),
        disconnectedAt: new Map(),
        disconnectTimers: new Map(),
        expiredPlayerIds: new Set(),
        tickCount: 0,
      };
      this.rooms.set(message.roomId, room);
    }

    if (room.expiredPlayerIds.has(ticket.playerId)) {
      this.sendError(socket, "RECONNECT_GRACE_EXPIRED", "The reconnect grace period has expired.");
      socket.close(1008, "Reconnect grace period expired");
      return;
    }

    const disconnectedAt = room.disconnectedAt.get(ticket.playerId);
    if (
      disconnectedAt !== undefined &&
      Date.now() - disconnectedAt >= this.reconnectGraceMs
    ) {
      this.expireDisconnectedPlayer(room, ticket.playerId, disconnectedAt);
      this.sendError(socket, "RECONNECT_GRACE_EXPIRED", "The reconnect grace period has expired.");
      socket.close(1008, "Reconnect grace period expired");
      return;
    }

    const lobbyPlayer = room.engine.getLobbyPlayers().find((player) => player.playerId === ticket.playerId);
    const isReconnecting = room.engine.getPlayer(ticket.playerId) !== undefined;
    if (room.engine.lobby.isLocked && !isReconnecting) {
      this.sendError(socket, "ROOM_ALREADY_STARTED", "This match has already started.");
      socket.close(1008, "Room is locked");
      return;
    }
    if (!lobbyPlayer) {
      if (room.engine.lobby.playerCount >= MAX_PLAYERS) {
        this.sendError(socket, "ROOM_FULL", "This room has reached its player limit.");
        socket.close(1008, "Room full");
        return;
      }
      room.engine.addPlayer(ticket.playerId, {
        preferredFaction: this.toFactionPreference(message.preferredRole),
        preferredClass: message.selectedClass,
      });
      room.engine.setPlayerReady(ticket.playerId, false);
      room.joinedAt.set(ticket.playerId, Date.now());
    }

    const isRecoveringDisconnectedPlayer = room.disconnectedAt.has(ticket.playerId);
    if (isRecoveringDisconnectedPlayer) {
      const timer = room.disconnectTimers.get(ticket.playerId);
      if (timer) clearTimeout(timer);
      room.disconnectTimers.delete(ticket.playerId);
      room.disconnectedAt.delete(ticket.playerId);
    }

    const previousSocket = room.clients.get(ticket.playerId);
    if (previousSocket && previousSocket !== socket) {
      previousSocket.close(4001, "Reconnected from another session");
    }
    room.clients.set(ticket.playerId, socket);
    client.roomId = message.roomId;
    client.playerId = ticket.playerId;

    this.send(socket, {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ROOM_JOINED",
      roomId: message.roomId,
      playerId: ticket.playerId,
      hostPlayerId: room.hostPlayerId,
      isHost: ticket.playerId === room.hostPlayerId,
    });
    this.broadcastLobbyState(room);
    if (isRecoveringDisconnectedPlayer && room.engine.isMatchActive) {
      this.broadcastEvents(
        room,
        room.engine.recordPlayerConnection(ticket.playerId, "PLAYER_RECONNECTED")
      );
    }
    if (room.engine.isMatchActive) this.send(socket, room.engine.generateSnapshot());
  }

  private expireDisconnectedPlayer(
    room: FactionSurvivalRoom,
    playerId: string,
    disconnectedAt: number
  ): void {
    if (
      room.disconnectedAt.get(playerId) !== disconnectedAt ||
      room.clients.has(playerId) ||
      !room.engine.isMatchActive
    ) {
      return;
    }

    room.disconnectTimers.delete(playerId);
    room.disconnectedAt.delete(playerId);
    room.expiredPlayerIds.add(playerId);
    room.joinedAt.delete(playerId);
    const result = room.engine.removeDisconnectedPlayer(playerId);
    if (!result.removed) return;

    this.broadcastEvents(room, result.events);
    this.broadcastSnapshot(room);
    if (result.isFinished) {
      if (room.tickTimer) clearInterval(room.tickTimer);
      room.tickTimer = undefined;
      this.clearDisconnectTimers(room);
    }
  }

  private toFactionPreference(
    role: "BLUE" | "RED" | "VOLUNTEER_ZOMBIE" | "AUTO"
  ): "BLUE" | "RED" | "ZOMBIE_VOLUNTEER" | "RANDOM" {
    switch (role) {
      case "BLUE": return "BLUE";
      case "RED": return "RED";
      case "VOLUNTEER_ZOMBIE": return "ZOMBIE_VOLUNTEER";
      case "AUTO": return "RANDOM";
    }
  }

  private setReady(room: FactionSurvivalRoom, playerId: string, ready: boolean, socket: WebSocket): void {
    try {
      room.engine.setPlayerReady(playerId, ready);
      this.broadcastLobbyState(room);
    } catch (error) {
      logger.warn({ err: error, roomId: room.engine.roomId, playerId }, "Rejected Faction Survival ready update");
      this.sendError(socket, "ROOM_ALREADY_STARTED", "The lobby is no longer accepting readiness changes.");
    }
  }

  private startMatch(room: FactionSurvivalRoom, playerId: string, socket: WebSocket): void {
    if (playerId !== room.hostPlayerId) {
      this.sendError(socket, "HOST_ONLY", "Only the room host can start the match.");
      return;
    }

    const check = room.engine.lobby.canLock();
    if (!check.ok) {
      this.sendError(socket, "LOBBY_NOT_READY", check.reason ?? "All players must be ready before starting.");
      return;
    }

    try {
      room.engine.startMatch();
      this.broadcastEvents(room, room.engine.drainEvents());
      this.broadcastSnapshot(room);
      room.tickTimer = setInterval(() => this.tick(room), SIMULATION_TICK_MS);
      room.tickTimer.unref();
    } catch (error) {
      logger.error({ err: error, roomId: room.engine.roomId }, "Failed to start Faction Survival match");
      this.sendError(socket, "MATCH_START_FAILED", "The match could not be started.");
    }
  }

  private leaveMatch(room: FactionSurvivalRoom, playerId: string, socket: WebSocket): void {
    room.clients.delete(playerId);
    room.expiredPlayerIds.add(playerId);
    const timer = room.disconnectTimers.get(playerId);
    if (timer) clearTimeout(timer);
    room.disconnectTimers.delete(playerId);
    room.disconnectedAt.delete(playerId);
    room.joinedAt.delete(playerId);

    if (room.engine.isMatchActive) {
      const result = room.engine.removePlayerImmediately(playerId);
      this.broadcastEvents(room, result.events);
      this.broadcastSnapshot(room);
      if (result.isFinished) {
        if (room.tickTimer) clearInterval(room.tickTimer);
        room.tickTimer = undefined;
        this.clearDisconnectTimers(room);
      }
    } else if (!room.engine.lobby.isLocked) {
      room.engine.lobby.removePlayer(playerId);
      if (room.hostPlayerId === playerId) {
        const nextHost = room.engine.getLobbyPlayers()
          .sort((a, b) => (room.joinedAt.get(a.playerId) ?? 0) - (room.joinedAt.get(b.playerId) ?? 0))[0];
        if (nextHost) room.hostPlayerId = nextHost.playerId;
      }
      this.broadcastLobbyState(room);
    }

    this.send(socket, {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_LEAVE_ACK",
      roomId: room.engine.roomId,
    });
    socket.close(1000, "Player left the match");

    if (room.clients.size === 0 && !room.engine.isMatchActive) {
      this.removeRoom(room.engine.roomId);
    }
  }

  private tick(room: FactionSurvivalRoom): void {
    const result = room.engine.update(SIMULATION_TICK_MS);
    room.tickCount += 1;
    this.broadcastEvents(room, result.events);
    if (room.tickCount % SNAPSHOT_EVERY_TICKS === 0 || result.isFinished) {
      this.broadcastSnapshot(room);
    }
    if (result.isFinished && room.tickTimer) {
      clearInterval(room.tickTimer);
      room.tickTimer = undefined;
    }
    if (result.isFinished) this.clearDisconnectTimers(room);
  }

  private broadcastLobbyState(room: FactionSurvivalRoom): void {
    const lobby = room.engine.lobby;
    const state = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_LOBBY_STATE",
      roomId: room.engine.roomId,
      hostPlayerId: room.hostPlayerId,
      players: lobby.getPlayers().map(({ playerId, isReady }) => ({ playerId, isReady })),
      canStart: lobby.canLock().ok,
    };
    this.broadcast(room, state);
  }

  private broadcastEvents(room: FactionSurvivalRoom, events: unknown[]): void {
    for (const event of events) this.broadcast(room, event);
  }

  private broadcastSnapshot(room: FactionSurvivalRoom): void {
    this.broadcast(room, room.engine.generateSnapshot());
  }

  private broadcast(room: FactionSurvivalRoom, message: unknown): void {
    for (const socket of room.clients.values()) this.send(socket, message);
  }

  private send(socket: WebSocket, message: unknown): void {
    if (socket.readyState === 1) socket.send(JSON.stringify(message));
  }

  private sendError(socket: WebSocket, code: string, message: string): void {
    this.send(socket, {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_ERROR",
      code,
      message,
    });
  }

  private sendRateLimited(socket: WebSocket, client?: ConnectedClient): void {
    const now = Date.now();
    if (client && now - client.lastRateLimitNotificationAtMs < 1000) return;
    if (client) client.lastRateLimitNotificationAtMs = now;
    this.sendError(socket, "RATE_LIMITED", "Too many messages. Slow down and retry.");
  }

  private removeRoom(roomId: string): void {
    const room = this.rooms.get(roomId);
    if (room?.tickTimer) clearInterval(room.tickTimer);
    if (room) this.clearDisconnectTimers(room);
    this.rooms.delete(roomId);
  }

  private clearDisconnectTimers(room: FactionSurvivalRoom): void {
    for (const timer of room.disconnectTimers.values()) clearTimeout(timer);
    room.disconnectTimers.clear();
    room.disconnectedAt.clear();
  }
}

export const defaultFactionSurvivalRoomManager = new FactionSurvivalRoomManager();
