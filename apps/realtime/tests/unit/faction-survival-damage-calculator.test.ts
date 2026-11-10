import { describe, expect, it } from "vitest";
import {
  ACTIVE_SKILL_DEFINITIONS,
  BASE_ATK_HEAVY,
  BASE_ATK_MELEE,
  BASE_ATK_RANGED,
  BASE_ATK_SIEGE,
  BASE_DEF_HUMAN,
  BASE_DEF_ZOMBIE,
  calculateDamage,
  getSkillDefinition,
  getSkillsForClass,
} from "../../src/rooms/faction-survival/combat-rules.js";

describe("calculateDamage — Base formula", () => {
  it("applies (100/(100+DEF)) reduction correctly", () => {
    // DEF=0: no reduction, floor(100 * 1.0 * 1.0 * 1.0) = 100
    const r = calculateDamage({ attackType: "MELEE_LIGHT", attackerFaction: "BLUE", targetDef: 0 });
    expect(r.finalDamage).toBe(BASE_ATK_MELEE);

    // DEF=100: half reduction, floor(100 * 1.0 * 1.0 * 0.5) = 50
    const r2 = calculateDamage({ attackType: "MELEE_LIGHT", attackerFaction: "BLUE", targetDef: 100 });
    expect(r2.finalDamage).toBe(Math.floor(BASE_ATK_MELEE * (100 / 200)));
  });

  it("applies Warrior melee multiplier (1.25)", () => {
    const r = calculateDamage({ attackType: "MELEE_LIGHT", attackerClassId: "WARRIOR", attackerFaction: "BLUE", targetDef: 0 });
    expect(r.finalDamage).toBe(Math.floor(BASE_ATK_MELEE * 1.25));
    expect(r.classMultiplier).toBe(1.25);
  });

  it("applies Ranger ranged multiplier (1.3)", () => {
    const r = calculateDamage({ attackType: "RANGED", attackerClassId: "RANGER", attackerFaction: "BLUE", targetDef: 0 });
    expect(r.finalDamage).toBe(Math.floor(BASE_ATK_RANGED * 1.3));
  });

  it("applies Warrior siege multiplier (1.4) for siege attacks", () => {
    const r = calculateDamage({ attackType: "SIEGE", attackerClassId: "WARRIOR", attackerFaction: "BLUE", targetDef: 0 });
    expect(r.finalDamage).toBe(Math.floor(BASE_ATK_SIEGE * 1.4));
  });

  it("clamps damage minimum to 1 even with high DEF", () => {
    const r = calculateDamage({ attackType: "MELEE_LIGHT", attackerFaction: "ZOMBIE", targetDef: 99999 });
    expect(r.finalDamage).toBe(1);
  });

  it("applies skillMultiplier stacked with class multiplier", () => {
    // Warrior heavy strike 1.8× skill mult on MELEE_HEAVY (base 160, class 1.25, skill 1.8)
    const r = calculateDamage({
      attackType: "MELEE_HEAVY",
      attackerClassId: "WARRIOR",
      attackerFaction: "BLUE",
      targetDef: 0,
      skillMultiplier: 1.8,
    });
    expect(r.finalDamage).toBe(Math.floor(BASE_ATK_HEAVY * 1.25 * 1.8));
  });

  it("Zombie attacker has no class multiplier (defaults to 1.0)", () => {
    const r = calculateDamage({ attackType: "MELEE_LIGHT", attackerFaction: "ZOMBIE", targetDef: 0 });
    expect(r.classMultiplier).toBe(1.0);
    expect(r.finalDamage).toBe(BASE_ATK_MELEE);
  });
});

describe("Active Skill Definitions", () => {
  it("returns correct skill definition for HEAVY_STRIKE", () => {
    const s = getSkillDefinition("HEAVY_STRIKE");
    expect(s.classId).toBe("WARRIOR");
    expect(s.cooldownMs).toBe(6000);
    expect(s.damageMult).toBe(1.8);
  });

  it("getSkillsForClass returns exactly 3 skills per class", () => {
    expect(getSkillsForClass("WARRIOR")).toHaveLength(3);
    expect(getSkillsForClass("RANGER")).toHaveLength(3);
    expect(getSkillsForClass("TANK")).toHaveLength(3);
  });

  it("all 9 skills have positive cooldownMs", () => {
    for (const skill of Object.values(ACTIVE_SKILL_DEFINITIONS)) {
      expect(skill.cooldownMs).toBeGreaterThan(0);
    }
  });

  it("Tank defensive skills have 0 damageMult", () => {
    expect(getSkillDefinition("SHIELD_WALL").damageMult).toBe(0);
    expect(getSkillDefinition("TAUNT").damageMult).toBe(0);
    expect(getSkillDefinition("FORTIFY").damageMult).toBe(0);
  });
});
