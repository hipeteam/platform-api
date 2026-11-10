import type { CombatBossState, CombatPetState, PetSkill } from "./types.js";

export const MIN_DAMAGE = 1;
export const MAX_DAMAGE_CAP = 999999;
export const CRIT_MULTIPLIER = 1.5;

export interface DamageCalculationResult {
  rawBaseDamage: number;
  isCrit: boolean;
  critMultiplier: number;
  elementalMultiplier: number;
  buffMultiplier: number;
  finalDamage: number;
  shieldAbsorbed: number;
  hpDamageDealt: number;
}

export class DamageCalculator {
  /**
   * Authoritative Damage Pipeline implementing Confirmed Option B:
   * BaseDamage = ATK * SkillMultiplier * (100 / (100 + DEF))
   */
  public static calculateDamage(
    attackerAtk: number,
    skill: PetSkill,
    defenderDef: number,
    options: {
      isCrit?: boolean;
      elementalModifier?: number; // Defaults strictly to 1.0 in Beta
      attackerBuffsMultiplier?: number;
      defenderShield?: number;
    } = {}
  ): DamageCalculationResult {
    const {
      isCrit = false,
      elementalModifier = 1.0, // Strictly 1.0 in Beta
      attackerBuffsMultiplier = 1.0,
      defenderShield = 0,
    } = options;

    // 1. Raw Base Damage using Percentage Mitigation Formula
    const defFactor = 100 / (100 + Math.max(0, defenderDef));
    const rawBaseDamage = Math.floor(attackerAtk * skill.multiplier * defFactor);

    // 2. Critical Hit Pass
    const critMult = isCrit ? CRIT_MULTIPLIER : 1.0;
    const postCritDamage = Math.floor(rawBaseDamage * critMult);

    // 3. Elemental Affinity Pass (Locked to 1.0 in Beta per project decision)
    const postElementalDamage = Math.floor(postCritDamage * elementalModifier);

    // 4. Status Buff / Debuff Pass
    const postBuffDamage = Math.floor(postElementalDamage * attackerBuffsMultiplier);

    // 5. Min / Max Damage Clamping
    const clampedDamage = Math.max(MIN_DAMAGE, Math.min(MAX_DAMAGE_CAP, postBuffDamage));

    // 6. Shield Absorption Pass
    const shieldAbsorbed = Math.min(defenderShield, clampedDamage);
    const hpDamageDealt = clampedDamage - shieldAbsorbed;

    return {
      rawBaseDamage,
      isCrit,
      critMultiplier: critMult,
      elementalMultiplier: elementalModifier,
      buffMultiplier: attackerBuffsMultiplier,
      finalDamage: clampedDamage,
      shieldAbsorbed,
      hpDamageDealt,
    };
  }

  /**
   * Healing calculation pipeline.
   */
  public static calculateHeal(casterAtk: number, skill: PetSkill): number {
    const healPower = skill.healPower || skill.multiplier;
    return Math.max(1, Math.floor(casterAtk * healPower));
  }

  /**
   * Shield calculation pipeline.
   */
  public static calculateShield(casterDef: number, skill: PetSkill): number {
    const shieldPower = skill.shieldPower || skill.multiplier;
    return Math.max(1, Math.floor(casterDef * shieldPower));
  }
}
