import { describe, it, expect } from "vitest";
import { DamageCalculator, MIN_DAMAGE, MAX_DAMAGE_CAP } from "../../src/combat/damage-calculator.js";
import type { PetSkill } from "../../src/combat/types.js";

describe("DamageCalculator Unit Tests (Confirmed Option B)", () => {
  const standardSkill: PetSkill = {
    id: "skill_strike",
    name: "Strike",
    type: "ATTACK",
    multiplier: 1.5,
    energyCost: 10,
    cooldownTurns: 0,
  };

  it("calculates exact percentage damage mitigation formula: ATK * Multiplier * (100 / (100 + DEF))", () => {
    // ATK = 100, SkillMultiplier = 1.5, DEF = 50
    // Expected: 100 * 1.5 * (100 / 150) = 150 * 0.6666... = 100
    const result = DamageCalculator.calculateDamage(100, standardSkill, 50);
    expect(result.rawBaseDamage).toBe(100);
    expect(result.finalDamage).toBe(100);
    expect(result.hpDamageDealt).toBe(100);
  });

  it("enforces MIN_DAMAGE = 1 when defender defense is excessively high", () => {
    const result = DamageCalculator.calculateDamage(10, standardSkill, 999999);
    expect(result.finalDamage).toBe(MIN_DAMAGE);
    expect(result.hpDamageDealt).toBe(MIN_DAMAGE);
  });

  it("enforces MAX_DAMAGE_CAP when damage reaches extreme overflow values", () => {
    const extremeSkill: PetSkill = {
      ...standardSkill,
      multiplier: 100000,
    };
    const result = DamageCalculator.calculateDamage(100000, extremeSkill, 0);
    expect(result.finalDamage).toBe(MAX_DAMAGE_CAP);
  });

  it("applies CRIT_MULTIPLIER = 1.5 when isCrit is true", () => {
    // Base 100 * 1.5 = 150
    const normal = DamageCalculator.calculateDamage(100, standardSkill, 50, { isCrit: false });
    const crit = DamageCalculator.calculateDamage(100, standardSkill, 50, { isCrit: true });

    expect(normal.finalDamage).toBe(100);
    expect(crit.finalDamage).toBe(150);
    expect(crit.isCrit).toBe(true);
  });

  it("locks elemental modifier to 1.0 default for Beta", () => {
    const result = DamageCalculator.calculateDamage(100, standardSkill, 50, {
      elementalModifier: 1.0,
    });
    expect(result.elementalMultiplier).toBe(1.0);
  });

  it("absorbs damage with shields before reducing HP", () => {
    // Damage = 100, Shield = 40 -> 40 absorbed, 60 HP damage
    const result = DamageCalculator.calculateDamage(100, standardSkill, 50, {
      defenderShield: 40,
    });
    expect(result.finalDamage).toBe(100);
    expect(result.shieldAbsorbed).toBe(40);
    expect(result.hpDamageDealt).toBe(60);
  });

  it("absorbs 100% of damage when shield exceeds incoming damage", () => {
    // Damage = 100, Shield = 200 -> 100 absorbed, 0 HP damage
    const result = DamageCalculator.calculateDamage(100, standardSkill, 50, {
      defenderShield: 200,
    });
    expect(result.shieldAbsorbed).toBe(100);
    expect(result.hpDamageDealt).toBe(0);
  });

  it("calculates healing and shields correctly", () => {
    const healSkill: PetSkill = {
      id: "skill_heal",
      name: "Heal",
      type: "HEAL",
      multiplier: 1.0,
      healPower: 1.5,
      energyCost: 20,
      cooldownTurns: 1,
    };
    const heal = DamageCalculator.calculateHeal(200, healSkill);
    expect(heal).toBe(300); // 200 * 1.5

    const shieldSkill: PetSkill = {
      id: "skill_shield",
      name: "Shield",
      type: "SHIELD",
      multiplier: 1.0,
      shieldPower: 2.0,
      energyCost: 20,
      cooldownTurns: 1,
    };
    const shield = DamageCalculator.calculateShield(100, shieldSkill);
    expect(shield).toBe(200); // 100 * 2.0
  });
});
