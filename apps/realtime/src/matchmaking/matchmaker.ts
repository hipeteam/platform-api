import crypto from "crypto";
import { logger } from "../logger.js";
import type { CombatPetState } from "../combat/types.js";
import { RoomManager, defaultRoomManager } from "../rooms/room-manager.js";
import { TicketValidator, defaultTicketValidator } from "../websocket/ticket-validator.js";

export interface QueuedPlayer {
  playerId: string;
  rating: number;
  pet: CombatPetState;
  connectionId: string;
  queuedAt: number; // timestamp ms
}

export interface MatchedPair {
  roomId: string;
  player1: QueuedPlayer;
  player2: QueuedPlayer;
  ticket1: string;
  ticket2: string;
}

export function createDefaultCombatPet(playerId: string, name = "Battle Pet"): CombatPetState {
  return {
    petId: `pet_${playerId.slice(0, 8)}`,
    ownerId: playerId,
    name,
    element: "FIRE",
    level: 50,
    maxHp: 2000,
    currentHp: 2000,
    atk: 250,
    def: 75,
    spd: 100,
    maxEnergy: 100,
    currentEnergy: 100,
    currentShield: 0,
    skills: [
      { id: "basic_strike", name: "Basic Strike", type: "ATTACK", multiplier: 1.0, energyCost: 0, cooldownTurns: 0 },
      { id: "fire_burst", name: "Fire Burst", type: "ATTACK", multiplier: 1.6, energyCost: 20, cooldownTurns: 1 },
      { id: "guard_shield", name: "Guard Shield", type: "SHIELD", multiplier: 1.2, shieldPower: 1.2, energyCost: 15, cooldownTurns: 2 },
    ],
    skillCooldowns: {},
    statusEffects: {},
  };
}

export class Matchmaker {
  private queue = new Map<string, QueuedPlayer>();
  private roomManager: RoomManager;
  private ticketValidator: TicketValidator;

  constructor(roomManager = defaultRoomManager, ticketValidator = defaultTicketValidator) {
    this.roomManager = roomManager;
    this.ticketValidator = ticketValidator;
  }

  public getQueueSize(): number {
    return this.queue.size;
  }

  public getQueuedPlayer(playerId: string): QueuedPlayer | undefined {
    return this.queue.get(playerId);
  }

  public enqueue(player: QueuedPlayer): MatchedPair | null {
    this.queue.set(player.playerId, player);
    logger.info({ playerId: player.playerId, rating: player.rating, queueSize: this.queue.size }, "Player joined PvP queue");
    return this.tryMatch(player.playerId);
  }

  public dequeue(playerId: string): boolean {
    const deleted = this.queue.delete(playerId);
    if (deleted) {
      logger.info({ playerId, queueSize: this.queue.size }, "Player left PvP queue");
    }
    return deleted;
  }

  public removeByConnectionId(connectionId: string): string | undefined {
    for (const [playerId, queued] of this.queue.entries()) {
      if (queued.connectionId === connectionId) {
        this.queue.delete(playerId);
        logger.info({ playerId, connectionId, queueSize: this.queue.size }, "Player removed from PvP queue on disconnect");
        return playerId;
      }
    }
    return undefined;
  }

  public tryMatch(_targetPlayerId?: string): MatchedPair | null {
    if (this.queue.size < 2) return null;

    // Sort players by queue time ascending (longest waiting player first)
    const players = Array.from(this.queue.values()).sort((a, b) => a.queuedAt - b.queuedAt);
    const now = Date.now();

    for (let i = 0; i < players.length; i++) {
      const p1 = players[i];
      const waitSeconds1 = Math.floor((now - p1.queuedAt) / 1000);
      const window1 = 150 + Math.floor(waitSeconds1 / 5) * 50;

      let bestOpponent: QueuedPlayer | null = null;
      let minRatingDiff = Infinity;

      for (let j = i + 1; j < players.length; j++) {
        const p2 = players[j];
        const waitSeconds2 = Math.floor((now - p2.queuedAt) / 1000);
        const window2 = 150 + Math.floor(waitSeconds2 / 5) * 50;
        const effectiveWindow = Math.max(window1, window2);

        const diff = Math.abs(p1.rating - p2.rating);
        if (diff <= effectiveWindow && diff < minRatingDiff) {
          minRatingDiff = diff;
          bestOpponent = p2;
        }
      }

      if (bestOpponent) {
        // Match found: Remove both players from queue
        this.queue.delete(p1.playerId);
        this.queue.delete(bestOpponent.playerId);

        const roomId = `pvp_${crypto.randomUUID()}`;
        const room = this.roomManager.createPvPRoom({ roomId });

        room.setupPvPDuel(
          { playerId: p1.playerId, rating: p1.rating, pet: p1.pet },
          { playerId: bestOpponent.playerId, rating: bestOpponent.rating, pet: bestOpponent.pet }
        );

        const ticket1 = this.ticketValidator.generateTicket({
          ticketId: crypto.randomUUID(),
          playerId: p1.playerId,
          roomId,
          expiresAt: Date.now() + 60 * 1000,
        });
        const ticket2 = this.ticketValidator.generateTicket({
          ticketId: crypto.randomUUID(),
          playerId: bestOpponent.playerId,
          roomId,
          expiresAt: Date.now() + 60 * 1000,
        });

        logger.info(
          {
            roomId,
            player1: p1.playerId,
            player2: bestOpponent.playerId,
            ratingDiff: Math.abs(p1.rating - bestOpponent.rating),
          },
          "PvP match found and room provisioned"
        );

        return {
          roomId,
          player1: p1,
          player2: bestOpponent,
          ticket1,
          ticket2,
        };
      }
    }

    return null;
  }

  public clear(): void {
    this.queue.clear();
  }
}

export const defaultMatchmaker = new Matchmaker();
