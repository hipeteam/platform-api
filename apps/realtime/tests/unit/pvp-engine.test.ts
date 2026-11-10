import { describe, it, expect } from "vitest";
import { PvPEngine } from "../../src/combat/pvp-engine.js";
import type { CombatPetState } from "../../src/combat/types.js";

function createMockPet(ownerId: string, spd = 100, atk = 250, def = 50, hp = 1000): CombatPetState {
  return {
    petId: `pet_${ownerId}`,
    ownerId,
    name: `Pet of ${ownerId}`,
    element: "FIRE",
    level: 50,
    maxHp: hp,
    currentHp: hp,
    atk,
    def,
    spd,
    maxEnergy: 100,
    currentEnergy: 100,
    currentShield: 0,
    skills: [
      {
        id: "skill_strike",
        name: "Strike",
        type: "ATTACK",
        multiplier: 1.0,
        energyCost: 10,
        cooldownTurns: 0,
      },
      {
        id: "skill_heavy",
        name: "Heavy Blast",
        type: "ATTACK",
        multiplier: 2.0,
        energyCost: 30,
        cooldownTurns: 1,
      },
    ],
    skillCooldowns: {},
    statusEffects: {},
  };
}

describe("PvPEngine Unit Tests", () => {
  it("resolves turn in speed order (faster pet attacks first)", () => {
    const engine = new PvPEngine({
      roomId: "room_pvp_1",
      player1Id: "p1",
      player2Id: "p2",
      player1Pet: createMockPet("p1", 120), // Faster
      player2Pet: createMockPet("p2", 80),  // Slower
    });

    engine.submitAction("p1", {
      actionId: "act_1",
      petInstanceId: "pet_p1",
      skillId: "skill_strike",
      targetId: "pet_p2",
    });

    engine.submitAction("p2", {
      actionId: "act_2",
      petInstanceId: "pet_p2",
      skillId: "skill_strike",
      targetId: "pet_p1",
    });

    const resolution = engine.resolveTurn();
    expect(resolution.events).toHaveLength(2);
    expect(resolution.events[0].actorId).toBe("p1"); // p1 was faster
    expect(resolution.events[1].actorId).toBe("p2");
    expect(resolution.isFinished).toBe(false);
  });

  it("interrupts opponent turn when faster pet scores a knockout", () => {
    const engine = new PvPEngine({
      roomId: "room_pvp_ko",
      player1Id: "p1",
      player2Id: "p2",
      player1Pet: createMockPet("p1", 150, 1000, 10, 500), // Huge ATK, faster
      player2Pet: createMockPet("p2", 50, 500, 10, 50),     // Low HP, slower
    });

    engine.submitAction("p1", {
      actionId: "act_p1",
      petInstanceId: "pet_p1",
      skillId: "skill_heavy",
      targetId: "pet_p2",
    });

    engine.submitAction("p2", {
      actionId: "act_p2",
      petInstanceId: "pet_p2",
      skillId: "skill_strike",
      targetId: "pet_p1",
    });

    const resolution = engine.resolveTurn();
    // Only p1 acts because p2 was knocked out!
    expect(resolution.events).toHaveLength(1);
    expect(resolution.events[0].actorId).toBe("p1");
    expect(resolution.isFinished).toBe(true);
    expect(resolution.result?.winnerId).toBe("p1");
    expect(resolution.result?.loserId).toBe("p2");
    expect(resolution.result?.status).toBe("FINISHED");
  });

  it("auto-injects basic attack when player times out", () => {
    const engine = new PvPEngine({
      roomId: "room_pvp_timeout",
      player1Id: "p1",
      player2Id: "p2",
      player1Pet: createMockPet("p1", 100),
      player2Pet: createMockPet("p2", 100),
    });

    // Player 1 submits, Player 2 does NOT submit
    engine.submitAction("p1", {
      actionId: "act_p1",
      petInstanceId: "pet_p1",
      skillId: "skill_strike",
      targetId: "pet_p2",
    });

    // Force resolve turn as if timer expired
    const resolution = engine.resolveTurn();
    expect(resolution.events).toHaveLength(2);
    // Player 2's default action was injected
    const p2Event = resolution.events.find((e) => e.actorId === "p2");
    expect(p2Event).toBeDefined();
    expect(p2Event?.skillId).toBe("skill_strike");
  });

  it("annuls match with strictly 0 rating adjustment upon disconnect (Confirmed Beta Option B)", () => {
    const engine = new PvPEngine({
      roomId: "room_pvp_annul",
      player1Id: "p1",
      player2Id: "p2",
      player1Pet: createMockPet("p1", 100),
      player2Pet: createMockPet("p2", 100),
      player1Rating: 1350,
      player2Rating: 1220,
    });

    const annulment = engine.annulMatch("DISCONNECT_TIMEOUT");
    expect(annulment.status).toBe("ANNULLED");
    expect(annulment.annulmentReason).toBe("DISCONNECT_TIMEOUT");
    expect(annulment.ratingChanges[0].delta).toBe(0);
    expect(annulment.ratingChanges[0].newRating).toBe(1350);
    expect(annulment.ratingChanges[1].delta).toBe(0);
    expect(annulment.ratingChanges[1].newRating).toBe(1220);
    expect(annulment.rewards[0].gold).toBe(0);
    expect(annulment.rewards[1].gold).toBe(0);
  });

  it("settles rewards and ratings idempotently", () => {
    const engine = new PvPEngine({
      roomId: "room_pvp_idempotent",
      player1Id: "p1",
      player2Id: "p2",
      player1Pet: createMockPet("p1", 100),
      player2Pet: createMockPet("p2", 100),
    });

    const res1 = engine.settleMatch("p1", "p2");
    const res2 = engine.settleMatch("p1", "p2");

    expect(res1.matchId).toBe(res2.matchId);
    expect(res1.settledAt).toBe(res2.settledAt);
  });
});
