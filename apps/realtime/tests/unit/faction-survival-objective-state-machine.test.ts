import { describe, expect, it } from "vitest";
import {
  DEFAULT_MATCH_DURATION_MS,
  DEFAULT_OVERTIME_DURATION_MS,
  FactionSurvivalObjectiveStateMachine,
} from "../../src/rooms/faction-survival/objective-state-machine.js";

describe("Faction Survival — Objective & Castle/Flag State Machine", () => {
  const startMs = 100000;

  function createMachine(): FactionSurvivalObjectiveStateMachine {
    return new FactionSurvivalObjectiveStateMachine(
      "room_fs_test",
      startMs,
      DEFAULT_MATCH_DURATION_MS,
      DEFAULT_OVERTIME_DURATION_MS,
      {
        blueBase: { x: 100, y: 300 },
        redBase: { x: 2900, y: 300 },
        captureRadius: 80,
      }
    );
  }

  describe("Castle Structure Damage & Breach (§10)", () => {
    it("transitions discrete status INTACT -> DAMAGED -> BREACHED", () => {
      const sm = createMachine();
      const gateId = "red_castle_gate";

      // Partial damage
      const d1 = sm.damageStructure(gateId, 500, startMs + 1000, "p_blue");
      expect(d1.structure.status).toBe("DAMAGED");
      expect(d1.structure.currentHp).toBe(1500);
      expect(d1.breached).toBe(false);
      expect(d1.event?.eventType).toBe("STRUCTURE_DAMAGED");

      // Lethal damage
      const d2 = sm.damageStructure(gateId, 1500, startMs + 2000, "p_blue");
      expect(d2.structure.status).toBe("BREACHED");
      expect(d2.structure.currentHp).toBe(0);
      expect(d2.breached).toBe(true);
      expect(d2.event?.eventType).toBe("STRUCTURE_BREACHED");

      // Gate destroyed ALONE does not win the match (§2, §10)
      expect(sm.isFinished).toBe(false);
      expect(sm.outcome).toBeUndefined();
    });

    it("allows repairing damaged structure up to maxHp", () => {
      const sm = createMachine();
      sm.damageStructure("blue_castle_gate", 600, startMs + 1000);

      const r1 = sm.repairStructure("blue_castle_gate", 400);
      expect(r1.healedAmount).toBe(400);
      expect(r1.structure.currentHp).toBe(1800);
      expect(r1.structure.status).toBe("DAMAGED");

      const r2 = sm.repairStructure("blue_castle_gate", 500); // Exceeds maxHp (2000)
      expect(r2.healedAmount).toBe(200);
      expect(r2.structure.currentHp).toBe(2000);
      expect(r2.structure.status).toBe("INTACT");
    });
  });

  describe("Flag Objective Lifecycle (§10)", () => {
    it("blocks flag access until castle gate is breached", () => {
      const sm = createMachine();
      expect(sm.canAccessFlag("RED")).toBe(false);

      const pickupAttempt = sm.pickupFlag(
        { id: "p_blue", faction: "BLUE", x: 2900, y: 300 },
        "RED",
        startMs + 5000
      );
      expect(pickupAttempt.success).toBe(false);
      expect(pickupAttempt.error).toContain("gate is not breached yet");
    });

    it("rejects flag pickup by Zombie faction", () => {
      const sm = createMachine();
      sm.damageStructure("red_castle_gate", 2000, startMs + 1000); // Breach gate

      const zombieAttempt = sm.pickupFlag(
        { id: "p_zomb", faction: "ZOMBIE", x: 2900, y: 300 },
        "RED",
        startMs + 5000
      );
      expect(zombieAttempt.success).toBe(false);
      expect(zombieAttempt.error).toContain("Zombie faction cannot carry flags");
    });

    it("supports steal, carry, drop, and defender return", () => {
      const sm = createMachine();
      sm.damageStructure("red_castle_gate", 2000, startMs + 1000); // Breach gate

      // 1. Blue steals Red flag
      const steal = sm.pickupFlag(
        { id: "p_blue", faction: "BLUE", x: 2900, y: 300 },
        "RED",
        startMs + 2000
      );
      expect(steal.success).toBe(true);
      expect(steal.event?.eventType).toBe("FLAG_STOLEN");
      expect(sm.flags.RED.state).toBe("CARRIED");
      expect(sm.flags.RED.carrierPlayerId).toBe("p_blue");

      // 2. Carrier moves
      sm.updateCarrierPosition("p_blue", 1500, 300);
      expect(sm.flags.RED.x).toBe(1500);

      // 3. Carrier is downed/converted -> flag drops at position
      const drop = sm.dropFlag("RED", { x: 1500, y: 300 }, startMs + 10000, "p_blue");
      expect(drop.success).toBe(true);
      expect(drop.event?.eventType).toBe("FLAG_DROPPED");
      expect(sm.flags.RED.state).toBe("DROPPED");
      expect(sm.flags.RED.carrierPlayerId).toBeNull();

      // 4. Red defender arrives at dropped flag and returns it home!
      const returnAttempt = sm.pickupFlag(
        { id: "p_red_defender", faction: "RED", x: 1500, y: 300 },
        "RED",
        startMs + 15000
      );
      expect(returnAttempt.success).toBe(true);
      expect(returnAttempt.event?.eventType).toBe("FLAG_RETURNED");
      expect(sm.flags.RED.state).toBe("AT_BASE");
      expect(sm.flags.RED.x).toBe(sm.flags.RED.baseX);
    });
  });

  describe("Victory Conditions (§2)", () => {
    it("starts its timeout clock when a delayed lobby actually starts", () => {
      const sm = createMachine();
      const delayedStartMs = startMs + 2 * DEFAULT_MATCH_DURATION_MS;
      sm.startMatch(delayedStartMs);

      const beforeTimeout = sm.checkMatchTimeout(
        delayedStartMs + DEFAULT_MATCH_DURATION_MS - 1
      );
      expect(beforeTimeout.timedOut).toBe(false);
      expect(sm.matchStartTimestamp).toBe(delayedStartMs);

      const timeout = sm.checkMatchTimeout(delayedStartMs + DEFAULT_MATCH_DURATION_MS);
      expect(timeout.timedOut).toBe(true);
      expect(timeout.outcome?.matchDurationMs).toBe(DEFAULT_MATCH_DURATION_MS);
    });

    it("awards Blue victory when Blue carries Red flag to Blue capture zone", () => {
      const sm = createMachine();
      sm.damageStructure("red_castle_gate", 2000, startMs + 1000);

      // Blue steals Red flag
      sm.pickupFlag({ id: "p_blue", faction: "BLUE", x: 2900, y: 300 }, "RED", startMs + 2000);

      // Outside capture zone (x=500, base is at 100)
      const outside = sm.checkCaptureZone({ id: "p_blue", faction: "BLUE", x: 500, y: 300 }, startMs + 5000);
      expect(outside.captured).toBe(false);

      // Arrives at Blue home capture zone (x=120, within radius 80 of base 100)
      const capture = sm.checkCaptureZone({ id: "p_blue", faction: "BLUE", x: 120, y: 300 }, startMs + 20000);
      expect(capture.captured).toBe(true);
      expect(capture.outcome?.winner).toBe("BLUE");
      expect(capture.outcome?.reason).toBe("FLAG_CAPTURED");
      expect(capture.event?.eventType).toBe("FLAG_CAPTURED");
      expect(sm.isFinished).toBe(true);
    });

    it("awards Zombie victory when all humans have converted", () => {
      const sm = createMachine();
      const zVictory = sm.checkZombieConversionVictory(0, 4, startMs + 50000);

      expect(zVictory.zombieWon).toBe(true);
      expect(zVictory.outcome?.winner).toBe("ZOMBIE");
      expect(zVictory.outcome?.reason).toBe("ALL_HUMANS_CONVERTED");
      expect(sm.isFinished).toBe(true);
    });

    it("awards Zombie victory when no human players remain, even without an active Zombie", () => {
      const sm = createMachine();
      const zVictory = sm.checkZombieConversionVictory(
        0,
        0,
        startMs + 50000,
        "ALL_HUMANS_ELIMINATED"
      );

      expect(zVictory.zombieWon).toBe(true);
      expect(zVictory.outcome?.winner).toBe("ZOMBIE");
      expect(zVictory.outcome?.reason).toBe("ALL_HUMANS_ELIMINATED");
    });

    it("uses structure damage before kills, then uses kills when structure damage is tied", () => {
      const damageWinner = createMachine();
      damageWinner.damageStructure("red_castle_gate", 300, startMs + 1000);
      damageWinner.damageStructure("blue_castle_gate", 100, startMs + 1000);
      damageWinner.recordKill("RED");
      const damageResult = damageWinner.checkMatchTimeout(startMs + DEFAULT_MATCH_DURATION_MS);

      expect(damageResult.outcome?.winner).toBe("BLUE");
      expect(damageResult.outcome?.reason).toBe("TIMEOUT_STRUCTURE_DAMAGE");

      const killsWinner = createMachine();
      killsWinner.damageStructure("red_castle_gate", 300, startMs + 1000);
      killsWinner.damageStructure("blue_castle_gate", 300, startMs + 1000);
      killsWinner.recordKill("RED");
      const killsResult = killsWinner.checkMatchTimeout(startMs + DEFAULT_MATCH_DURATION_MS);

      expect(killsResult.outcome?.winner).toBe("RED");
      expect(killsResult.outcome?.reason).toBe("TIMEOUT_KILLS");
    });

    it("ends as DRAW on timeout when no flag is carried, never gives auto-zombie victory (§2)", () => {
      const sm = createMachine();
      const timeoutMs = startMs + DEFAULT_MATCH_DURATION_MS;

      const res = sm.checkMatchTimeout(timeoutMs);
      expect(res.timedOut).toBe(true);
      expect(res.overtimeTriggered).toBe(false);
      expect(res.outcome?.winner).toBe("DRAW");
      expect(res.outcome?.reason).toBe("TIMEOUT_DRAW");
      expect(sm.isFinished).toBe(true);
    });

    it("triggers 75s overtime when time expires while flag is actively carried", () => {
      const sm = createMachine();
      sm.damageStructure("red_castle_gate", 2000, startMs + 1000);
      sm.pickupFlag({ id: "p_blue", faction: "BLUE", x: 2900, y: 300 }, "RED", startMs + 2000);

      const timeoutMs = startMs + DEFAULT_MATCH_DURATION_MS;

      // Match time reached while flag is carried
      const otCheck = sm.checkMatchTimeout(timeoutMs);
      expect(otCheck.overtimeTriggered).toBe(true);
      expect(otCheck.timedOut).toBe(false);
      expect(sm.isOvertime).toBe(true);
      expect(sm.isFinished).toBe(false);

      // During overtime: carrier completes objective!
      const otCapture = sm.checkCaptureZone(
        { id: "p_blue", faction: "BLUE", x: 100, y: 300 },
        timeoutMs + 30000
      );
      expect(otCapture.captured).toBe(true);
      expect(otCapture.outcome?.winner).toBe("BLUE");
      expect(otCapture.outcome?.isOvertime).toBe(true);
      expect(sm.isFinished).toBe(true);
    });
  });
});
