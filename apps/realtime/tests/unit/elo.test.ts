import { describe, it, expect } from "vitest";
import { EloCalculator } from "../../src/combat/elo.js";

describe("EloCalculator Unit Tests", () => {
  it("calculates balanced rating changes when players have equal ratings", () => {
    const { changeA, changeB } = EloCalculator.calculateRatingChanges(
      "player_a",
      1000,
      "player_b",
      1000,
      1.0 // Player A wins
    );

    expect(changeA.delta).toBe(16);
    expect(changeA.newRating).toBe(1016);
    expect(changeB.delta).toBe(-16);
    expect(changeB.newRating).toBe(984);
  });

  it("awards smaller delta when a higher rated player defeats a lower rated player", () => {
    const { changeA, changeB } = EloCalculator.calculateRatingChanges(
      "player_high",
      1400,
      "player_low",
      1000,
      1.0 // High rated wins
    );

    expect(changeA.delta).toBeLessThan(16);
    expect(changeA.delta).toBeGreaterThan(0);
    expect(changeB.delta).toBe(-changeA.delta);
  });

  it("awards larger delta for upset victory when lower rated player wins", () => {
    const { changeA, changeB } = EloCalculator.calculateRatingChanges(
      "player_low",
      1000,
      "player_high",
      1400,
      1.0 // Low rated wins
    );

    expect(changeA.delta).toBeGreaterThan(25);
    expect(changeB.delta).toBe(-changeA.delta);
  });

  it("clamps rating at 0 to prevent negative ratings", () => {
    const { changeA } = EloCalculator.calculateRatingChanges(
      "player_zero",
      5,
      "player_peer",
      5,
      0.0 // Player zero loses against equal opponent -> delta is -16, 5 - 16 = -11 -> clamped at 0
    );

    expect(changeA.delta).toBe(-16);
    expect(changeA.newRating).toBe(0);
  });

  it("strictly enforces 0 rating change on match annulment (Confirmed Beta Option B)", () => {
    const { changeA, changeB } = EloCalculator.calculateAnnulment(
      "player_a",
      1250,
      "player_b",
      1180
    );

    expect(changeA.delta).toBe(0);
    expect(changeA.newRating).toBe(1250);
    expect(changeB.delta).toBe(0);
    expect(changeB.newRating).toBe(1180);
  });
});
