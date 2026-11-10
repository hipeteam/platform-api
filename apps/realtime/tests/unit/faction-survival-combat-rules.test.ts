import { describe, expect, it } from "vitest";
import {
  addInfection,
  applyCure,
  BIOMASS_COOLDOWN_MS,
  canPerformAction,
  canTargetOrAttack,
  checkTransformationExpiry,
  CLASS_COMBAT_MODIFIERS,
  consumeBiomass,
  createInfectionState,
  getCombatModifiers,
  getMovementSpeedMultiplier,
  MAX_INFECTION_METER,
  TRANSFORMATION_WINDOW_MS,
  ZOMBIE_GRAVEYARD_SPEED_BONUS,
} from "../../src/rooms/faction-survival/combat-rules.js";
import type { EntityDescriptor } from "../../src/rooms/faction-survival/combat-types.js";

describe("Faction Survival — Combat Rules & Infection Engine", () => {
  describe("Class Combat Modifiers (§6)", () => {
    it("returns correct data-driven multipliers for Warrior, Ranger, and Tank", () => {
      const warrior = getCombatModifiers("WARRIOR");
      expect(warrior.siegeDamageMultiplier).toBe(1.4);
      expect(warrior.meleeDamageMultiplier).toBe(1.25);

      const ranger = getCombatModifiers("RANGER");
      expect(ranger.rangedDamageMultiplier).toBe(1.3);
      expect(ranger.trapEffectMultiplier).toBe(1.35);

      const tank = getCombatModifiers("TANK");
      expect(tank.maxHpMultiplier).toBe(1.4);
      expect(tank.repairMultiplier).toBe(1.35);
      expect(tank.infectionResistance).toBe(1.25);
    });
  });

  describe("Faction Capabilities (§3)", () => {
    it("permits flag carry, repair, heal, cure for Humans, forbids for Zombies", () => {
      expect(canPerformAction("BLUE", "CARRY_ENEMY_FLAG")).toBe(true);
      expect(canPerformAction("RED", "CARRY_ENEMY_FLAG")).toBe(true);
      expect(canPerformAction("ZOMBIE", "CARRY_ENEMY_FLAG")).toBe(false);

      expect(canPerformAction("BLUE", "REPAIR_CASTLE")).toBe(true);
      expect(canPerformAction("ZOMBIE", "REPAIR_CASTLE")).toBe(false);

      expect(canPerformAction("BLUE", "USE_HEALING_POTION")).toBe(true);
      expect(canPerformAction("ZOMBIE", "USE_HEALING_POTION")).toBe(false);

      expect(canPerformAction("BLUE", "USE_ANTIDOTE")).toBe(true);
      expect(canPerformAction("ZOMBIE", "USE_ANTIDOTE")).toBe(false);

      expect(canPerformAction("BLUE", "CURE_TEAMMATE")).toBe(true);
      expect(canPerformAction("ZOMBIE", "CURE_TEAMMATE")).toBe(false);
    });

    it("permits Biomass for Zombie only", () => {
      expect(canPerformAction("ZOMBIE", "USE_BIOMASS")).toBe(true);
      expect(canPerformAction("BLUE", "USE_BIOMASS")).toBe(false);
      expect(canPerformAction("RED", "USE_BIOMASS")).toBe(false);
    });
  });

  describe("Faction & Entity Relationship Matrix (§4)", () => {
    const bluePlayer: EntityDescriptor = { id: "p_blue", kind: "HUMAN_PLAYER", faction: "BLUE" };
    const bluePlayer2: EntityDescriptor = { id: "p_blue_2", kind: "HUMAN_PLAYER", faction: "BLUE" };
    const redPlayer: EntityDescriptor = { id: "p_red", kind: "HUMAN_PLAYER", faction: "RED" };
    const zombiePlayer: EntityDescriptor = { id: "p_zomb", kind: "ZOMBIE_PLAYER", faction: "ZOMBIE" };
    const zombieAi: EntityDescriptor = { id: "ai_zomb", kind: "ZOMBIE_AI", faction: "ZOMBIE" };
    const undeadLair: EntityDescriptor = { id: "lair_1", kind: "UNDEAD_LAIR", faction: "ZOMBIE" };
    const livingNeutral: EntityDescriptor = { id: "wolf_1", kind: "NEUTRAL_LIVING_MONSTER" };
    const eliteNeutral: EntityDescriptor = { id: "golem_1", kind: "NEUTRAL_ELITE_MONSTER" };
    const bossNeutral: EntityDescriptor = { id: "dragon_1", kind: "NEUTRAL_BOSS" };
    const redCastleGate: EntityDescriptor = { id: "red_gate", kind: "CASTLE_STRUCTURE", faction: "RED" };
    const blueCastleGate: EntityDescriptor = { id: "blue_gate", kind: "CASTLE_STRUCTURE", faction: "BLUE" };
    const blueTrap: EntityDescriptor = { id: "trap_1", kind: "HUMAN_TRAP", faction: "BLUE" };

    it("prevents self-targeting", () => {
      expect(canTargetOrAttack(bluePlayer, bluePlayer)).toBe(false);
    });

    it("prevents friendly fire between teammates of the same human faction", () => {
      expect(canTargetOrAttack(bluePlayer, bluePlayer2)).toBe(false);
    });

    it("allows combat between opposing human factions (Blue vs Red)", () => {
      expect(canTargetOrAttack(bluePlayer, redPlayer)).toBe(true);
      expect(canTargetOrAttack(redPlayer, bluePlayer)).toBe(true);
    });

    it("prevents infighting between Zombie faction members (players, AI, undead lair)", () => {
      expect(canTargetOrAttack(zombiePlayer, zombieAi)).toBe(false);
      expect(canTargetOrAttack(zombieAi, zombiePlayer)).toBe(false);
      expect(canTargetOrAttack(zombiePlayer, undeadLair)).toBe(false);
    });

    it("allows Zombies to attack Humans and vice-versa", () => {
      expect(canTargetOrAttack(zombiePlayer, bluePlayer)).toBe(true);
      expect(canTargetOrAttack(bluePlayer, zombiePlayer)).toBe(true);
      expect(canTargetOrAttack(zombieAi, redPlayer)).toBe(true);
    });

    it("enforces no blanket Zombie PvE immunity: living monsters, elites and bosses attack Zombies", () => {
      expect(canTargetOrAttack(livingNeutral, zombiePlayer)).toBe(true);
      expect(canTargetOrAttack(eliteNeutral, zombiePlayer)).toBe(true);
      expect(canTargetOrAttack(bossNeutral, zombiePlayer)).toBe(true);

      // And attack Humans too
      expect(canTargetOrAttack(livingNeutral, bluePlayer)).toBe(true);
      expect(canTargetOrAttack(eliteNeutral, redPlayer)).toBe(true);
      expect(canTargetOrAttack(bossNeutral, bluePlayer)).toBe(true);

      // Zombies and Humans can fight back
      expect(canTargetOrAttack(zombiePlayer, livingNeutral)).toBe(true);
      expect(canTargetOrAttack(bluePlayer, bossNeutral)).toBe(true);
    });

    it("evaluates castle structure targeting: opposing factions can attack, friendly faction cannot", () => {
      expect(canTargetOrAttack(bluePlayer, redCastleGate)).toBe(true);
      expect(canTargetOrAttack(zombiePlayer, redCastleGate)).toBe(true);
      expect(canTargetOrAttack(redPlayer, redCastleGate)).toBe(false); // Friendly structure

      expect(canTargetOrAttack(redPlayer, blueCastleGate)).toBe(true);
      expect(canTargetOrAttack(bluePlayer, blueCastleGate)).toBe(false);
    });

    it("evaluates trap targeting: hurts enemies and neutrals, ignores owner's faction", () => {
      expect(canTargetOrAttack(blueTrap, redPlayer)).toBe(true);
      expect(canTargetOrAttack(blueTrap, zombiePlayer)).toBe(true);
      expect(canTargetOrAttack(blueTrap, livingNeutral)).toBe(true);
      expect(canTargetOrAttack(blueTrap, bluePlayer)).toBe(false); // Ignored by friendly trap
    });
  });

  describe("Infection & Transformation Window (§5)", () => {
    it("keeps Zombies immune to infection meter", () => {
      const zombState = createInfectionState("z_1", "ZOMBIE");
      const res = addInfection(zombState, 50, 1000);
      expect(res.state.infectionMeter).toBe(0);
      expect(res.triggeredDowned).toBe(false);
    });

    it("adds infection and applies Tank resistance mitigation", () => {
      const humanState = createInfectionState("h_1", "BLUE");

      // Unresisted (Warrior): 40 raw -> 40 added
      const r1 = addInfection(humanState, 40, 1000, "WARRIOR");
      expect(r1.actualAmountAdded).toBe(40);
      expect(r1.state.infectionMeter).toBe(40);

      // Tank with 1.25 resistance: 40 raw -> round(40 / 1.25) = 32 added
      const r2 = addInfection(humanState, 40, 1000, "TANK");
      expect(r2.actualAmountAdded).toBe(32);
      expect(r2.state.infectionMeter).toBe(32);
    });

    it("triggers Downed state and sets 8-second transformation window at 100 infection", () => {
      const humanState = createInfectionState("h_1", "BLUE");
      const nowMs = 50000;
      const res = addInfection(humanState, 100, nowMs);

      expect(res.triggeredDowned).toBe(true);
      expect(res.state.isDowned).toBe(true);
      expect(res.state.infectionMeter).toBe(MAX_INFECTION_METER);
      expect(res.state.downedAtTimestamp).toBe(nowMs);
      expect(res.state.transformationWindowExpiresAt).toBe(nowMs + TRANSFORMATION_WINDOW_MS);
    });

    it("rescues downed player when cured before transformation window expires", () => {
      const humanState = createInfectionState("h_1", "BLUE");
      const nowMs = 50000;
      const downed = addInfection(humanState, 100, nowMs).state;
      expect(downed.isDowned).toBe(true);

      // Teammate applies 30 cure
      const cureRes = applyCure(downed, 30);
      expect(cureRes.rescued).toBe(true);
      expect(cureRes.state.isDowned).toBe(false);
      expect(cureRes.state.infectionMeter).toBe(70);
      expect(cureRes.state.transformationWindowExpiresAt).toBeUndefined();
    });

    it("converts player to Zombie if transformation window expires", () => {
      const humanState = createInfectionState("h_1", "BLUE");
      const nowMs = 10000;
      const downed = addInfection(humanState, 100, nowMs).state;

      // 7.9 seconds later: not yet expired
      const beforeExpiry = checkTransformationExpiry(downed, nowMs + 7900);
      expect(beforeExpiry.converted).toBe(false);
      expect(beforeExpiry.state.faction).toBe("BLUE");

      // 8.0 seconds later: window expires, conversion occurs!
      const atExpiry = checkTransformationExpiry(downed, nowMs + 8000);
      expect(atExpiry.converted).toBe(true);
      expect(atExpiry.state.faction).toBe("ZOMBIE");
      expect(atExpiry.state.isConvertedToZombie).toBe(true);
      expect(atExpiry.state.isDowned).toBe(false);
      expect(atExpiry.state.infectionMeter).toBe(0);
    });
  });

  describe("Zombie Biomass & Graveyard Speed Mechanics (§4)", () => {
    it("handles Biomass healing: consumes stock, enforces cooldown, heals 5% max HP", () => {
      const maxHp = 1000;
      const currentHp = 800;
      const nowMs = 100000;

      // Human cannot consume Biomass
      const humanRes = consumeBiomass(currentHp, maxHp, 5, 0, nowMs, "BLUE");
      expect(humanRes.success).toBe(false);
      expect(humanRes.error).toContain("Only Zombie");

      // Zombie with 0 stock cannot consume
      const noStockRes = consumeBiomass(currentHp, maxHp, 0, 0, nowMs, "ZOMBIE");
      expect(noStockRes.success).toBe(false);
      expect(noStockRes.error).toContain("No Biomass");

      // Zombie consumes successfully
      const successRes = consumeBiomass(currentHp, maxHp, 3, 0, nowMs, "ZOMBIE");
      expect(successRes.success).toBe(true);
      expect(successRes.healedAmount).toBe(50); // 5% of 1000
      expect(successRes.newHp).toBe(850);
      expect(successRes.newBiomassStock).toBe(2);

      // Cooldown enforced: 2 seconds later -> fails
      const cdRes = consumeBiomass(850, maxHp, 2, nowMs, nowMs + 2000, "ZOMBIE");
      expect(cdRes.success).toBe(false);
      expect(cdRes.error).toContain("cooldown");

      // After cooldown (5s later) -> succeeds
      const afterCdRes = consumeBiomass(
        850,
        maxHp,
        2,
        nowMs,
        nowMs + BIOMASS_COOLDOWN_MS + 100,
        "ZOMBIE"
      );
      expect(afterCdRes.success).toBe(true);
    });

    it("applies +10% movement speed bonus only to Zombies in Graveyard zones", () => {
      expect(getMovementSpeedMultiplier("ZOMBIE", true)).toBeCloseTo(1.0 + ZOMBIE_GRAVEYARD_SPEED_BONUS);
      expect(getMovementSpeedMultiplier("ZOMBIE", false)).toBe(1.0);
      expect(getMovementSpeedMultiplier("BLUE", true)).toBe(1.0);
      expect(getMovementSpeedMultiplier("RED", true)).toBe(1.0);
    });
  });
});
