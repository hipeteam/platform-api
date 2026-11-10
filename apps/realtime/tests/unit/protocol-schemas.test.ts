import { describe, it, expect } from "vitest";
import { InboundMessageSchema } from "../../src/protocol/schemas.js";

describe("Protocol Schema Validation Tests", () => {
  it("parses valid PING message", () => {
    const raw = {
      protocol: "v1",
      type: "PING",
      timestamp: 12345678,
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(true);
  });

  it("parses valid ROOM_JOIN message", () => {
    const raw = {
      protocol: "v1",
      type: "ROOM_JOIN",
      ticket: "valid.ticket.token",
      roomId: "room_123",
      lastSeenSequenceNumber: 5,
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(true);
  });

  it("parses valid BATTLE_ACTION message", () => {
    const raw = {
      protocol: "v1",
      type: "BATTLE_ACTION",
      roomId: "room_boss_1",
      turnId: 3,
      actionId: "c8d19762-b7e1-4fc3-a554-1b94d1f5e27a",
      petInstanceId: "pet_100",
      skillId: "skill_fire_claw",
      targetId: "boss_weakpoint",
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(true);
  });

  it("rejects BATTLE_ACTION with non-UUID actionId", () => {
    const raw = {
      protocol: "v1",
      type: "BATTLE_ACTION",
      roomId: "room_boss_1",
      turnId: 3,
      actionId: "not-a-uuid",
      petInstanceId: "pet_100",
      skillId: "skill_fire_claw",
      targetId: "boss_weakpoint",
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(false);
  });

  it("rejects messages with unsupported protocol versions", () => {
    const raw = {
      protocol: "v2_future",
      type: "PING",
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(false);
  });

  it("rejects client attempts to inject damage or reward in action payload", () => {
    const raw = {
      protocol: "v1",
      type: "BATTLE_ACTION",
      roomId: "room_boss_1",
      turnId: 1,
      actionId: "c8d19762-b7e1-4fc3-a554-1b94d1f5e27a",
      petInstanceId: "pet_1",
      skillId: "skill_1",
      targetId: "boss",
      damage: 999999, // Injected malicious field
      reward: 10000,
    };
    const res = InboundMessageSchema.safeParse(raw);
    expect(res.success).toBe(true);
    // Verified: Zod strips or ignores unrecognized keys, meaning damage is NOT part of parsed action
    if (res.success && res.data.type === "BATTLE_ACTION") {
      expect((res.data as any).damage).toBeUndefined();
    }
  });
});
