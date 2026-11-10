import type { WebSocket } from "ws";
import { logger } from "../logger.js";
import { config } from "../config/index.js";
import { ErrorCode } from "../protocol/errors.js";
import {
  InboundMessageSchema,
  createErrorMessage,
  createPongMessage,
  createServerMessage,
  type InboundMessage,
  type ServerEnvelope,
  PROTOCOL_VERSION,
} from "../protocol/schemas.js";
import { defaultTicketValidator, TicketValidator } from "./ticket-validator.js";
import { ConnectionRateLimiter } from "./rate-limiter.js";
import { RoomManager, defaultRoomManager } from "../rooms/room-manager.js";
import { GameRoom } from "../rooms/room.js";
import { Matchmaker, defaultMatchmaker, createDefaultCombatPet } from "../matchmaking/matchmaker.js";
import { RatingStore, defaultRatingStore } from "../combat/rating-store.js";
import type { PvPMatchResult } from "../combat/pvp-types.js";

export interface AuthenticatedClient {
  connectionId: string;
  socket: WebSocket;
  playerId?: string;
  roomId?: string;
  isAuthenticated: boolean;
  connectedAt: Date;
  lastHeartbeat: Date;
  rateLimiter: ConnectionRateLimiter;
}

export class ConnectionManager {
  private clients = new Map<string, AuthenticatedClient>();
  private ticketValidator: TicketValidator;
  private roomManager: RoomManager;
  private matchmaker: Matchmaker;
  private ratingStore: RatingStore;
  private isDraining = false;
  private heartbeatIntervalTimer?: NodeJS.Timeout;

  constructor(
    ticketValidator = defaultTicketValidator,
    roomManager = defaultRoomManager,
    matchmaker = defaultMatchmaker,
    ratingStore = defaultRatingStore
  ) {
    this.ticketValidator = ticketValidator;
    this.roomManager = roomManager;
    this.matchmaker = matchmaker;
    this.ratingStore = ratingStore;
    this.startHeartbeatSweep();
  }

  public setDraining(draining: boolean): void {
    this.isDraining = draining;
    logger.info({ draining }, "ConnectionManager draining state changed");
  }

  public getIsDraining(): boolean {
    return this.isDraining;
  }

  public getActiveConnectionCount(): number {
    return this.clients.size;
  }

  public registerConnection(connectionId: string, socket: WebSocket): AuthenticatedClient {
    const client: AuthenticatedClient = {
      connectionId,
      socket,
      isAuthenticated: false,
      connectedAt: new Date(),
      lastHeartbeat: new Date(),
      rateLimiter: new ConnectionRateLimiter(),
    };

    this.clients.set(connectionId, client);
    logger.debug({ connectionId }, "New WebSocket connection registered");

    // Send connection greeting
    this.sendMessage(
      socket,
      createServerMessage("CONNECTION_ACCEPTED", {
        connectionId,
        serverVersion: config.version,
        protocol: PROTOCOL_VERSION,
        heartbeatIntervalMs: config.heartbeatIntervalMs,
      })
    );

    return client;
  }

  public unregisterConnection(connectionId: string): void {
    this.matchmaker.removeByConnectionId(connectionId);
    const client = this.clients.get(connectionId);
    if (client) {
      if (client.roomId && client.playerId) {
        const room = this.roomManager.getRoom(client.roomId);
        if (room) {
          room.handleParticipantDisconnect(client.playerId);
          this.broadcastToRoom(
            client.roomId,
            createServerMessage(
              "PLAYER_DISCONNECTED",
              {
                playerId: client.playerId,
                gracePeriodSeconds: room.disconnectGraceSeconds,
              },
              room.getSequenceNumber()
            ),
            client.connectionId
          );
        }
      }
      this.clients.delete(connectionId);
      logger.debug(
        { connectionId, playerId: client.playerId, roomId: client.roomId },
        "WebSocket connection unregistered"
      );
    }
  }

  public handleInboundData(connectionId: string, rawData: Buffer | string): void {
    const client = this.clients.get(connectionId);
    if (!client) return;

    // 1. Payload size check
    const byteLength = Buffer.isBuffer(rawData) ? rawData.length : Buffer.byteLength(rawData);
    if (byteLength > config.maxPayloadBytes) {
      logger.warn({ connectionId, byteLength }, "Payload too large");
      this.sendMessage(
        client.socket,
        createErrorMessage(ErrorCode.PAYLOAD_TOO_LARGE, `Payload exceeds limit of ${config.maxPayloadBytes} bytes`)
      );
      client.socket.close(1009, "Message too large");
      return;
    }

    // 2. Rate limiting check
    if (!client.rateLimiter.checkLimit()) {
      logger.warn({ connectionId }, "Rate limit exceeded");
      this.sendMessage(
        client.socket,
        createErrorMessage(ErrorCode.RATE_LIMIT_EXCEEDED, "Message rate limit exceeded. Slow down.")
      );
      return;
    }

    // 3. JSON Parsing check
    let parsedJson: unknown;
    try {
      parsedJson = JSON.parse(rawData.toString());
    } catch {
      this.sendMessage(
        client.socket,
        createErrorMessage(ErrorCode.INVALID_MESSAGE_FORMAT, "Payload must be valid JSON")
      );
      return;
    }

    // 4. Schema validation with Zod
    const validationResult = InboundMessageSchema.safeParse(parsedJson);
    if (!validationResult.success) {
      this.sendMessage(
        client.socket,
        createErrorMessage(
          ErrorCode.INVALID_MESSAGE_FORMAT,
          "Invalid message structure",
          { errors: validationResult.error.flatten().fieldErrors }
        )
      );
      return;
    }

    const message: InboundMessage = validationResult.data;
    client.lastHeartbeat = new Date();

    // 5. Handle core protocol messages
    switch (message.type) {
      case "PING":
        this.sendMessage(client.socket, createPongMessage(message.timestamp));
        break;

      case "ROOM_JOIN":
        this.handleRoomJoin(client, message.ticket, message.roomId, message.lastSeenSequenceNumber);
        break;

      case "ROOM_LEAVE":
        this.handleRoomLeave(client, message.roomId);
        break;

      case "REQUEST_SNAPSHOT":
        if (!client.isAuthenticated || !client.roomId) {
          this.sendMessage(
            client.socket,
            createErrorMessage(ErrorCode.UNAUTHORIZED, "You must authenticate via ROOM_JOIN first")
          );
          return;
        }
        const snapRoom = this.roomManager.getRoom(client.roomId);
        if (snapRoom) {
          this.sendMessage(
            client.socket,
            createServerMessage("ROOM_STATE", snapRoom.createSnapshot(), snapRoom.getSequenceNumber())
          );
        }
        break;

      case "ROOM_READY":
        if (!client.isAuthenticated || !client.roomId || !client.playerId) {
          this.sendMessage(
            client.socket,
            createErrorMessage(ErrorCode.UNAUTHORIZED, "You must authenticate via ROOM_JOIN first")
          );
          return;
        }
        const readyRoom = this.roomManager.getRoom(client.roomId);
        if (readyRoom) {
          const wasWaiting = readyRoom.getStatus() === "WAITING";
          readyRoom.setParticipantReady(client.playerId, message.ready);
          this.broadcastToRoom(
            client.roomId,
            createServerMessage(
              "ROOM_MEMBER_READY",
              {
                roomId: client.roomId,
                playerId: client.playerId,
                ready: message.ready,
                status: readyRoom.getStatus(),
              },
              readyRoom.getSequenceNumber()
            )
          );

          if (
            wasWaiting &&
            readyRoom.getStatus() === "ACTIVE" &&
            readyRoom.roomType === "PVP_DUEL" &&
            readyRoom.pvpEngine
          ) {
            this.broadcastToRoom(
              client.roomId,
              createServerMessage(
                "PVP_MATCH_STARTED",
                {
                  roomId: readyRoom.roomId,
                  currentTurn: readyRoom.pvpEngine.matchState.currentTurn,
                  turnDeadline: readyRoom.pvpEngine.matchState.turnDeadline,
                  player1: {
                    id: readyRoom.pvpEngine.matchState.player1Id,
                    pet: readyRoom.pvpEngine.matchState.player1Pet,
                  },
                  player2: {
                    id: readyRoom.pvpEngine.matchState.player2Id,
                    pet: readyRoom.pvpEngine.matchState.player2Pet,
                  },
                },
                readyRoom.getSequenceNumber()
              )
            );
          }
        }
        break;

      case "BATTLE_ACTION":
        if (!client.isAuthenticated || !client.roomId || !client.playerId) {
          this.sendMessage(
            client.socket,
            createErrorMessage(ErrorCode.UNAUTHORIZED, "You must authenticate via ROOM_JOIN first")
          );
          return;
        }
        const actionRoom = this.roomManager.getRoom(client.roomId);
        if (!actionRoom) {
          this.sendMessage(
            client.socket,
            createErrorMessage(ErrorCode.ROOM_NOT_FOUND, "Room not found")
          );
          return;
        }

        // 1. Handle PvP duel rooms with active engine
        if (actionRoom.roomType === "PVP_DUEL" && actionRoom.pvpEngine) {
          const pvpResult = actionRoom.submitPvPAction(client.playerId, {
            actionId: message.actionId,
            petInstanceId: message.petInstanceId,
            skillId: message.skillId,
            targetId: message.targetId,
          });

          if (!pvpResult.success) {
            this.sendMessage(
              client.socket,
              createErrorMessage(ErrorCode.INVALID_ACTION, pvpResult.error || "Action rejected")
            );
            return;
          }

          if (pvpResult.bothSubmitted && pvpResult.turnResolution) {
            this.broadcastToRoom(
              client.roomId,
              createServerMessage(
                "PVP_TURN_RESOLVED",
                pvpResult.turnResolution,
                actionRoom.getSequenceNumber()
              )
            );

            if (pvpResult.turnResolution.isFinished) {
              this.broadcastToRoom(
                client.roomId,
                createServerMessage(
                  "PVP_MATCH_FINISHED",
                  pvpResult.turnResolution.result,
                  actionRoom.getSequenceNumber()
                )
              );
            }
          } else {
            this.sendMessage(
              client.socket,
              createServerMessage("ACTION_ACCEPTED", {
                actionId: message.actionId,
                waitingForOpponent: true,
              })
            );
          }
          return;
        }

        // 2. Handle World Boss rooms
        // Ensure player has a registered combat pet if in World Boss room
        if (actionRoom.bossEngine && !actionRoom.bossEngine.getPetByOwner(client.playerId)) {
          actionRoom.bossEngine.registerPet({
            petId: message.petInstanceId,
            ownerId: client.playerId,
            name: "Battle Pet",
            element: "FIRE",
            level: 50,
            maxHp: 2000,
            currentHp: 2000,
            atk: 300,
            def: 80,
            spd: 100,
            maxEnergy: 100,
            currentEnergy: 100,
            currentShield: 0,
            skills: [
              { id: "skill_fire_strike", name: "Fire Strike", type: "ATTACK", multiplier: 1.5, energyCost: 10, cooldownTurns: 0 },
              { id: "skill_armor_sunder", name: "Armor Sunder", type: "BREAK", multiplier: 1.0, breakPower: 1500, energyCost: 20, cooldownTurns: 1 },
              { id: "skill_sacred_heal", name: "Sacred Heal", type: "HEAL", multiplier: 1.2, healPower: 1.2, energyCost: 25, cooldownTurns: 2 },
              { id: "skill_aegis_shield", name: "Aegis Shield", type: "SHIELD", multiplier: 1.5, shieldPower: 1.5, energyCost: 20, cooldownTurns: 2 },
              { id: message.skillId, name: message.skillId, type: "ATTACK", multiplier: 1.5, energyCost: 10, cooldownTurns: 0 },
            ],
            skillCooldowns: {},
            statusEffects: {},
          });
        }

        // Action execution with deduplication and monotonic sequence increment
        const actionResult = actionRoom.executeAction(
          message.actionId,
          message.turnId,
          client.playerId,
          () => {
            if (actionRoom.bossEngine) {
              const res = actionRoom.bossEngine.executePlayerAction(
                client.playerId!,
                message.petInstanceId,
                message.skillId,
                message.targetId
              );
              return { success: res.success, data: res, error: res.error };
            }
            return {
              success: true,
              data: {
                petInstanceId: message.petInstanceId,
                skillId: message.skillId,
                targetId: message.targetId,
              },
            };
          }
        );

        this.broadcastToRoom(
          client.roomId,
          createServerMessage("BATTLE_EVENT", actionResult, actionResult.sequenceNumber)
        );

        // Check if boss was defeated
        if (actionRoom.bossEngine?.bossState.phase === "DEFEATED") {
          this.broadcastToRoom(
            client.roomId,
            createServerMessage(
              "BOSS_DEFEATED",
              {
                bossId: actionRoom.bossEngine.bossState.bossId,
                rewards: actionRoom.bossEngine.settleRewards(),
              },
              actionRoom.getSequenceNumber()
            )
          );
          if (actionRoom.getStatus() === "ACTIVE") {
            actionRoom.transitionTo("FINISHING");
            actionRoom.transitionTo("COMPLETED");
          }
        }
        break;

      case "QUEUE_JOIN": {
        const pet = message.pet || createDefaultCombatPet(message.playerId);
        const profile = this.ratingStore.bindAndGet(message.playerId, message.guestId);
        const match = this.matchmaker.enqueue({
          playerId: message.playerId,
          rating: profile.rating,
          pet,
          connectionId: client.connectionId,
          queuedAt: Date.now(),
        });

        this.sendMessage(
          client.socket,
          createServerMessage("PVP_PROFILE", profile)
        );

        if (!match) {
          this.sendMessage(
            client.socket,
            createServerMessage("QUEUE_JOINED", {
              playerId: message.playerId,
              guestId: profile.guestId,
              rating: profile.rating,
              wins: profile.wins,
              losses: profile.losses,
              streak: profile.streak,
              queueSize: this.matchmaker.getQueueSize(),
            })
          );
        } else {
          const matchRoom = this.roomManager.getRoom(match.roomId);
          if (matchRoom) this.attachPvpSettlement(matchRoom);

          const client1 = this.clients.get(match.player1.connectionId);
          const client2 = this.clients.get(match.player2.connectionId);

          if (client1) {
            this.sendMessage(
              client1.socket,
              createServerMessage("MATCH_FOUND", {
                roomId: match.roomId,
                ticket: match.ticket1,
                opponent: {
                  playerId: match.player2.playerId,
                  rating: match.player2.rating,
                  pet: match.player2.pet,
                },
              })
            );
          }

          if (client2) {
            this.sendMessage(
              client2.socket,
              createServerMessage("MATCH_FOUND", {
                roomId: match.roomId,
                ticket: match.ticket2,
                opponent: {
                  playerId: match.player1.playerId,
                  rating: match.player1.rating,
                  pet: match.player1.pet,
                },
              })
            );
          }
        }
        break;
      }

      case "QUEUE_LEAVE":
        this.matchmaker.dequeue(message.playerId);
        this.sendMessage(
          client.socket,
          createServerMessage("QUEUE_LEFT", { playerId: message.playerId })
        );
        break;

      default:
        this.sendMessage(
          client.socket,
          createErrorMessage(ErrorCode.INVALID_ACTION, "Unsupported message type")
        );
    }
  }

  private attachPvpSettlement(room: GameRoom): void {
    if (room.roomType !== "PVP_DUEL") return;

    if (!room.onPvPTurnTimeout) {
      room.onPvPTurnTimeout = (resolution) => {
        const settled = resolution.isFinished && resolution.result
          ? this.ratingStore.applyResult(resolution.result)
          : resolution.result;
        this.broadcastToRoom(
          room.roomId,
          createServerMessage(
            "PVP_TURN_RESOLVED",
            { ...resolution, result: settled },
            room.getSequenceNumber()
          )
        );
        if (resolution.isFinished && settled) {
          this.broadcastToRoom(
            room.roomId,
            createServerMessage("PVP_MATCH_FINISHED", settled, room.getSequenceNumber())
          );
          this.publishProfiles(settled);
        }
      };
    }

    if (!room.onMatchAnnulled) {
      room.onMatchAnnulled = (data) => {
        const settled = data.result ? this.ratingStore.applyResult(data.result as PvPMatchResult) : data.result;
        this.broadcastToRoom(
          room.roomId,
          createServerMessage(
            "MATCH_ANNULLED",
            { ...data, result: settled },
            room.getSequenceNumber()
          )
        );
      };
    }
  }

  private publishProfiles(result: PvPMatchResult): void {
    for (const change of result.ratingChanges) {
      if (!change.guestId) continue;
      for (const connected of this.clients.values()) {
        if (connected.playerId !== change.playerId) continue;
        this.sendMessage(connected.socket, createServerMessage("PVP_PROFILE", {
          guestId: change.guestId,
          rating: change.newRating,
          wins: change.wins || 0,
          losses: change.losses || 0,
          streak: change.streak || 0,
        }));
      }
    }
  }

  private handleRoomJoin(
    client: AuthenticatedClient,
    ticket: string,
    roomId: string,
    lastSeenSequenceNumber?: number
  ): void {
    if (this.isDraining) {
      this.sendMessage(
        client.socket,
        createErrorMessage(ErrorCode.SERVER_DRAINING, "Server is draining; not accepting new rooms")
      );
      return;
    }

    const validation = this.ticketValidator.validateTicket(ticket, roomId);
    if (!validation.valid || !validation.payload) {
      this.sendMessage(
        client.socket,
        createErrorMessage(validation.errorCode || ErrorCode.TICKET_INVALID, validation.errorMessage || "Ticket invalid")
      );
      return;
    }

    client.isAuthenticated = true;
    client.playerId = validation.payload.playerId;
    client.roomId = validation.payload.roomId;

    // Get or initialize room
    let room = this.roomManager.getRoom(client.roomId);
    if (!room) {
      if (client.roomId.startsWith("room_boss") || client.roomId.includes("boss")) {
        room = this.roomManager.createWorldBossRoom({ roomId: client.roomId });
      } else {
        room = this.roomManager.createPvPRoom({ roomId: client.roomId });
      }
    }

    this.attachPvpSettlement(room);

    const wasDisconnected =
      room.getParticipant(client.playerId)?.connectionStatus === "DISCONNECTED";

    try {
      room.addParticipant(client.playerId, client.connectionId);
    } catch (err: any) {
      this.sendMessage(
        client.socket,
        createErrorMessage(ErrorCode.ROOM_FULL, err.message || "Failed to join room")
      );
      return;
    }

    if (wasDisconnected) {
      this.broadcastToRoom(
        client.roomId,
        createServerMessage(
          "PLAYER_RECONNECTED",
          { playerId: client.playerId },
          room.getSequenceNumber()
        ),
        client.connectionId
      );
    }

    logger.info(
      {
        connectionId: client.connectionId,
        playerId: client.playerId,
        roomId: client.roomId,
        lastSeenSeq: lastSeenSequenceNumber,
      },
      "Player successfully authenticated and joined room"
    );

    // 1. Send ROOM_JOINED acknowledgment
    this.sendMessage(
      client.socket,
      createServerMessage(
        "ROOM_JOINED",
        {
          roomId: client.roomId,
          playerId: client.playerId,
          joinedAt: new Date().toISOString(),
          roomStatus: room.getStatus(),
          sequenceNumber: room.getSequenceNumber(),
        },
        room.getSequenceNumber()
      )
    );

    // 2. Evaluate catch-up (Delta replay vs Snapshot)
    const catchUp = room.getCatchUpPayload(lastSeenSequenceNumber || 0);
    if (catchUp.mode === "DELTA" && catchUp.events && catchUp.events.length > 0) {
      for (const evt of catchUp.events) {
        this.sendMessage(
          client.socket,
          createServerMessage(evt.type, evt.data, evt.sequenceNumber)
        );
      }
    } else if (catchUp.mode === "SNAPSHOT" && catchUp.snapshot) {
      this.sendMessage(
        client.socket,
        createServerMessage("ROOM_STATE", catchUp.snapshot, catchUp.snapshot.sequenceNumber)
      );
    }
  }

  private handleRoomLeave(client: AuthenticatedClient, roomId: string): void {
    if (client.roomId === roomId) {
      client.roomId = undefined;
      logger.info({ connectionId: client.connectionId, playerId: client.playerId, roomId }, "Player left room");
      this.sendMessage(
        client.socket,
        createServerMessage("ROOM_MEMBER_LEFT", { roomId, playerId: client.playerId })
      );
    }
  }

  public sendMessage<T>(socket: WebSocket, message: ServerEnvelope<T>): void {
    if (socket.readyState === socket.OPEN) {
      socket.send(JSON.stringify(message));
    }
  }

  public broadcastToRoom<T>(roomId: string, message: ServerEnvelope<T>, excludeConnectionId?: string): void {
    for (const client of this.clients.values()) {
      if (client.roomId === roomId && client.connectionId !== excludeConnectionId) {
        this.sendMessage(client.socket, message);
      }
    }
  }

  private startHeartbeatSweep(): void {
    this.heartbeatIntervalTimer = setInterval(() => {
      const now = Date.now();
      for (const [connectionId, client] of this.clients.entries()) {
        const timeSinceHeartbeat = now - client.lastHeartbeat.getTime();
        if (timeSinceHeartbeat > config.heartbeatTimeoutMs) {
          logger.warn(
            { connectionId, playerId: client.playerId, timeSinceHeartbeat },
            "Client heartbeat timed out; closing connection"
          );
          client.socket.close(1001, "Heartbeat timeout");
          this.clients.delete(connectionId);
        }
      }
    }, config.heartbeatIntervalMs);
    this.heartbeatIntervalTimer.unref();
  }

  public shutdown(): void {
    if (this.heartbeatIntervalTimer) {
      clearInterval(this.heartbeatIntervalTimer);
    }
    for (const client of this.clients.values()) {
      try {
        this.sendMessage(
          client.socket,
          createErrorMessage(ErrorCode.SERVER_DRAINING, "Server shutting down")
        );
        client.socket.close(1001, "Server shutdown");
      } catch {
        // ignore errors on close
      }
    }
    this.clients.clear();
  }
}
