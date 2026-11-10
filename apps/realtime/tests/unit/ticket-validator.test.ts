import { describe, it, expect } from "vitest";
import { TicketValidator } from "../../src/websocket/ticket-validator.js";
import { ErrorCode } from "../../src/protocol/errors.js";

describe("TicketValidator Unit Tests", () => {
  const secret = "test_ticket_secret_key_1234567890123456";
  const validator = new TicketValidator(secret);

  it("validates a correctly signed ticket within expiry", () => {
    const token = validator.generateTicket({
      ticketId: "ticket_1",
      playerId: "player_100",
      roomId: "room_boss_1",
      expiresAt: Date.now() + 60000,
    });

    const result = validator.validateTicket(token, "room_boss_1");
    expect(result.valid).toBe(true);
    expect(result.payload?.playerId).toBe("player_100");
    expect(result.payload?.roomId).toBe("room_boss_1");
  });

  it("rejects ticket with tampered signature", () => {
    const token = validator.generateTicket({
      ticketId: "ticket_2",
      playerId: "player_200",
      roomId: "room_pvp_1",
      expiresAt: Date.now() + 60000,
    });

    const tampered = token.slice(0, -5) + "abcde";
    const result = validator.validateTicket(tampered, "room_pvp_1");
    expect(result.valid).toBe(false);
    expect(result.errorCode).toBe(ErrorCode.TICKET_INVALID);
  });

  it("rejects expired ticket", () => {
    const token = validator.generateTicket({
      ticketId: "ticket_3",
      playerId: "player_300",
      roomId: "room_boss_1",
      expiresAt: Date.now() - 1000, // already expired
    });

    const result = validator.validateTicket(token, "room_boss_1");
    expect(result.valid).toBe(false);
    expect(result.errorCode).toBe(ErrorCode.TICKET_EXPIRED);
  });

  it("rejects ticket when roomId does not match expected room scope", () => {
    const token = validator.generateTicket({
      ticketId: "ticket_4",
      playerId: "player_400",
      roomId: "room_boss_A",
      expiresAt: Date.now() + 60000,
    });

    const result = validator.validateTicket(token, "room_boss_B");
    expect(result.valid).toBe(false);
    expect(result.errorCode).toBe(ErrorCode.TICKET_INVALID);
  });

  it("prevents nonce replay (ticket can only be consumed once)", () => {
    const token = validator.generateTicket({
      ticketId: "ticket_5",
      playerId: "player_500",
      roomId: "room_boss_1",
      expiresAt: Date.now() + 60000,
    });

    const firstAttempt = validator.validateTicket(token, "room_boss_1");
    expect(firstAttempt.valid).toBe(true);

    const secondAttempt = validator.validateTicket(token, "room_boss_1");
    expect(secondAttempt.valid).toBe(false);
    expect(secondAttempt.errorCode).toBe(ErrorCode.TICKET_ALREADY_USED);
  });
});
