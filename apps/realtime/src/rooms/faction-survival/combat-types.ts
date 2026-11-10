/**
 * Faction Survival Warfare — Combat, Relations & Infection Types.
 * Aligned with docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §3, §4, §5, §6.
 */

import type { CharacterClassId, FactionId, HumanClassId } from "./types.js";

export type EntityKind =
  | "HUMAN_PLAYER"
  | "ZOMBIE_PLAYER"
  | "ZOMBIE_AI"
  | "UNDEAD_LAIR"
  | "NEUTRAL_LIVING_MONSTER"
  | "NEUTRAL_ELITE_MONSTER"
  | "NEUTRAL_BOSS"
  | "HUMAN_TRAP"
  | "CASTLE_STRUCTURE";

export interface EntityDescriptor {
  id: string;
  kind: EntityKind;
  faction?: FactionId; // BLUE, RED, or ZOMBIE (undefined for neutrals)
  ownerId?: string; // For traps or structures
}

export interface ClassCombatModifiers {
  classId: HumanClassId;
  meleeDamageMultiplier: number;
  rangedDamageMultiplier: number;
  siegeDamageMultiplier: number;
  maxHpMultiplier: number;
  repairMultiplier: number;
  trapEffectMultiplier: number;
  healingMultiplier: number;
  cureMultiplier: number;
  infectionResistance: number;
}

export type PlayerActionKind =
  | "ATTACK"
  | "CARRY_ENEMY_FLAG"
  | "REPAIR_CASTLE"
  | "BUILD_DEFENSE"
  | "USE_HEALING_POTION"
  | "USE_ANTIDOTE"
  | "USE_BIOMASS"
  | "CURE_TEAMMATE";

export interface PlayerInfectionState {
  playerId: string;
  faction: FactionId;
  infectionMeter: number; // 0 to 100
  isDowned: boolean;
  downedAtTimestamp?: number;
  transformationWindowExpiresAt?: number;
  isConvertedToZombie: boolean;
}

export interface BiomassConsumeResult {
  success: boolean;
  newHp: number;
  newBiomassStock: number;
  healedAmount: number;
  nextAllowedAtMs: number;
  error?: string;
}
