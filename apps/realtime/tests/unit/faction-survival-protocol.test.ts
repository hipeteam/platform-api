import { describe, expect, it } from "vitest";
import { TicketValidator } from "../../src/websocket/ticket-validator.js";
import {
  FsJoinMessageSchema,
  FsInputIntentSchema,
  FsActionIntentSchema,
  FsStateSnapshotSchema,
  FsMatchEventSchema,
  FS_PROTOCOL_VERSION,
} from "../../src/protocol/faction-survival-schemas.js";

describe("Faction Survival Realtime Protocol & Ticket Validation", () => {
  const secret = "test_ticket_secret_faction_survival_32c";
  const validator = new TicketValidator(secret);

  it("successfully generates and validates a scoped Faction Survival ticket", () => {
    const rawTicket = validator.generateTicket({
      ticketId: "ticket_fs_001",
      playerId: "player_human_1",
      roomId: "room_fs_battle_01",
      gameId: "faction-survival",
      protocolVersion: 1,
      expiresAt: Date.now() + 60000,
    });

    const result = validator.validateTicket(rawTicket, "room_fs_battle_01", "faction-survival");
    expect(result.valid).toBe(true);
    expect(result.payload?.playerId).toBe("player_human_1");
    expect(result.payload?.roomId).toBe("room_fs_battle_01");
    expect(result.payload?.gameId).toBe("faction-survival");
    expect(result.payload?.protocolVersion).toBe(1);
  });

  it("rejects ticket if gameId does not match expected game", () => {
    const rawTicket = validator.generateTicket({
      ticketId: "ticket_fs_002",
      playerId: "player_human_2",
      roomId: "room_fs_battle_01",
      gameId: "anima-arena", // mismatched gameId
      expiresAt: Date.now() + 60000,
    });

    const result = validator.validateTicket(rawTicket, "room_fs_battle_01", "faction-survival");
    expect(result.valid).toBe(false);
    expect(result.errorMessage).toContain("Ticket game mismatch");
  });

  it("validates client FsJoinMessageSchema properly", () => {
    const validJoin = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_JOIN",
      ticket: "valid_ticket_string",
      roomId: "room_fs_battle_01",
      preferredRole: "VOLUNTEER_ZOMBIE",
      selectedClass: "RANGER",
    };

    const parsed = FsJoinMessageSchema.safeParse(validJoin);
    expect(parsed.success).toBe(true);
    if (parsed.success) {
      expect(parsed.data.preferredRole).toBe("VOLUNTEER_ZOMBIE");
      expect(parsed.data.selectedClass).toBe("RANGER");
    }

    const invalidJoin = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_JOIN",
      roomId: "room_1",
      // missing ticket
    };
    expect(FsJoinMessageSchema.safeParse(invalidJoin).success).toBe(false);
  });

  it("validates client input intent schema boundaries", () => {
    const validIntent = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_INPUT_INTENT",
      roomId: "room_fs_battle_01",
      actionId: "550e8400-e29b-41d4-a716-446655440000",
      dx: 1,
      dy: 0,
      facing: "RIGHT",
      isRunning: false,
    };
    expect(FsInputIntentSchema.safeParse(validIntent).success).toBe(true);

    const outOfBoundsIntent = {
      ...validIntent,
      dx: 2.5, // dx must be between -1 and 1
    };
    expect(FsInputIntentSchema.safeParse(outOfBoundsIntent).success).toBe(false);
  });

  it("validates authoritative state snapshot format", () => {
    const validSnapshot = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_STATE_SNAPSHOT",
      roomId: "room_fs_battle_01",
      serverTick: 300,
      sequenceNumber: 15,
      timestamp: new Date().toISOString(),
      matchTimeRemainingSec: 1150,
      isOvertime: false,
      status: "ACTIVE",
      scores: { blue: 0, red: 0, zombieConversions: 1 },
      players: [
        {
          playerId: "p1",
          faction: "BLUE",
          characterClass: "WARRIOR",
          x: 120.5,
          y: 400.0,
          vx: 0,
          vy: 0,
          facing: "right",
          hp: 100,
          maxHp: 100,
          infectionMeter: 35,
          isDowned: false,
          carriedFlag: null,
          isAlive: true,
          inGraveyardHabitat: false,
        },
      ],
      structures: [
        {
          structureId: "gate_blue_outer",
          structureType: "GATE",
          ownerFaction: "BLUE",
          currentHp: 2000,
          maxHp: 2000,
          isBreached: false,
        },
      ],
      flags: {
        blue: {
          faction: "BLUE",
          state: "AT_BASE",
          carrierPlayerId: null,
          x: 50,
          y: 400,
          baseX: 50,
          baseY: 400,
        },
        red: {
          faction: "RED",
          state: "AT_BASE",
          carrierPlayerId: null,
          x: 2950,
          y: 400,
          baseX: 2950,
          baseY: 400,
        },
      },
    };

    const parsed = FsStateSnapshotSchema.safeParse(validSnapshot);
    expect(parsed.success).toBe(true);
  });

  it("validates sequenced match event schema", () => {
    const matchEvent = {
      protocol: FS_PROTOCOL_VERSION,
      type: "FS_MATCH_EVENT",
      roomId: "room_fs_battle_01",
      sequenceNumber: 42,
      timestamp: new Date().toISOString(),
      eventType: "FLAG_STOLEN",
      actorPlayerId: "player_red_assault",
      payload: {
        flagFaction: "BLUE",
        carrierClass: "WARRIOR",
      },
    };

    expect(FsMatchEventSchema.safeParse(matchEvent).success).toBe(true);
  });
});
