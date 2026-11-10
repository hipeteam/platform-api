/**
 * Faction Survival Warfare — Combat Rules, Faction Matrix & Infection Engine.
 *
 * Implements server-authoritative rules per:
 * docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §3, §4, §5, §6.
 */

import type {
  BiomassConsumeResult,
  ClassCombatModifiers,
  EntityDescriptor,
  PlayerActionKind,
  PlayerInfectionState,
} from "./combat-types.js";
import type { FactionId, HumanClassId } from "./types.js";

// ---------------------------------------------------------------------------
// Constants (per GAMEPLAY_RULES.md §4, §5, §11)
// ---------------------------------------------------------------------------

export const MAX_INFECTION_METER = 100;
export const TRANSFORMATION_WINDOW_MS = 8000; // 8 seconds downed window before conversion
export const ZOMBIE_GRAVEYARD_SPEED_BONUS = 0.10; // +10% move speed in Graveyard zone
export const BIOMASS_HEAL_PERCENT = 0.05; // 5% max HP heal (within 3-6% spec)
export const BIOMASS_COOLDOWN_MS = 5000; // 5s cooldown between biomass uses

// ---------------------------------------------------------------------------
// Human Class Modifiers (§6)
// ---------------------------------------------------------------------------

export const CLASS_COMBAT_MODIFIERS: Record<HumanClassId, ClassCombatModifiers> = {
  WARRIOR: {
    classId: "WARRIOR",
    meleeDamageMultiplier: 1.25,
    rangedDamageMultiplier: 0.8,
    siegeDamageMultiplier: 1.4, // Assault / siege specialist
    maxHpMultiplier: 1.1,
    repairMultiplier: 1.0,
    trapEffectMultiplier: 0.9,
    healingMultiplier: 1.0,
    cureMultiplier: 1.0,
    infectionResistance: 1.0,
  },
  RANGER: {
    classId: "RANGER",
    meleeDamageMultiplier: 0.85,
    rangedDamageMultiplier: 1.3, // Ranged damage & scout specialist
    siegeDamageMultiplier: 0.9,
    maxHpMultiplier: 0.95,
    repairMultiplier: 0.9,
    trapEffectMultiplier: 1.35, // High trap efficiency
    healingMultiplier: 1.0,
    cureMultiplier: 1.1,
    infectionResistance: 1.0,
  },
  TANK: {
    classId: "TANK",
    meleeDamageMultiplier: 1.0,
    rangedDamageMultiplier: 0.75,
    siegeDamageMultiplier: 1.0,
    maxHpMultiplier: 1.4, // High HP/DEF
    repairMultiplier: 1.35, // Fortify & defense specialist
    trapEffectMultiplier: 1.0,
    healingMultiplier: 1.15,
    cureMultiplier: 1.0,
    infectionResistance: 1.25, // Reduces infection pressure
  },
};

export function getCombatModifiers(classId: HumanClassId): ClassCombatModifiers {
  return CLASS_COMBAT_MODIFIERS[classId];
}

// ---------------------------------------------------------------------------
// Faction Capabilities (§3)
// ---------------------------------------------------------------------------

/**
 * Returns true if the faction is permitted to perform the specified action.
 */
export function canPerformAction(faction: FactionId, action: PlayerActionKind): boolean {
  switch (action) {
    case "ATTACK":
      return true; // All factions can attack valid targets

    case "CARRY_ENEMY_FLAG":
    case "REPAIR_CASTLE":
    case "BUILD_DEFENSE":
    case "USE_HEALING_POTION":
    case "USE_ANTIDOTE":
    case "CURE_TEAMMATE":
      // Humans only (Blue and Red)
      return faction === "BLUE" || faction === "RED";

    case "USE_BIOMASS":
      // Zombie only
      return faction === "ZOMBIE";

    default:
      return false;
  }
}

// ---------------------------------------------------------------------------
// Faction & Entity Relationship Matrix (§4 Monster Relationship Matrix)
// ---------------------------------------------------------------------------

/**
 * Evaluates whether attacker can attack target based on faction and entity types.
 * Server-authoritative: client cannot bypass target restrictions.
 */
export function canTargetOrAttack(
  attacker: EntityDescriptor,
  target: EntityDescriptor
): boolean {
  // 1. Cannot attack self
  if (attacker.id === target.id) {
    return false;
  }

  // 2. Castle structure targeting
  if (target.kind === "CASTLE_STRUCTURE") {
    // Cannot attack own castle structure
    if (attacker.faction && attacker.faction === target.faction) {
      return false;
    }
    // Opposing humans and zombies can attack opposing structures
    return true;
  }

  // 3. Human Traps
  if (target.kind === "HUMAN_TRAP") {
    return false; // Traps are triggered by movement/proximity, not attacked directly
  }

  if (attacker.kind === "HUMAN_TRAP") {
    // Trap does not hit its owner or allies
    if (attacker.faction && target.faction === attacker.faction) {
      return false;
    }
    return true; // Hits opposing humans, zombies, and neutral monsters
  }

  // 4. Zombie Allegiance
  const isAttackerZombie =
    attacker.faction === "ZOMBIE" ||
    attacker.kind === "ZOMBIE_PLAYER" ||
    attacker.kind === "ZOMBIE_AI" ||
    attacker.kind === "UNDEAD_LAIR";

  const isTargetZombie =
    target.faction === "ZOMBIE" ||
    target.kind === "ZOMBIE_PLAYER" ||
    target.kind === "ZOMBIE_AI" ||
    target.kind === "UNDEAD_LAIR";

  if (isAttackerZombie && isTargetZombie) {
    return false; // Zombie faction members NEVER attack each other
  }

  // 5. Friendly fire check between humans
  if (attacker.faction && target.faction && attacker.faction === target.faction) {
    return false; // Blue cannot hurt Blue, Red cannot hurt Red
  }

  // 6. Neutral Monsters
  const isAttackerNeutral =
    attacker.kind === "NEUTRAL_LIVING_MONSTER" ||
    attacker.kind === "NEUTRAL_ELITE_MONSTER" ||
    attacker.kind === "NEUTRAL_BOSS";

  const isTargetNeutral =
    target.kind === "NEUTRAL_LIVING_MONSTER" ||
    target.kind === "NEUTRAL_ELITE_MONSTER" ||
    target.kind === "NEUTRAL_BOSS";

  if (isAttackerNeutral && isTargetNeutral) {
    return false; // Neutral monsters do not fight each other
  }

  // Living neutral monsters, elites, and bosses attack both Humans and Zombies
  if (isAttackerNeutral) {
    return isTargetZombie || target.faction === "BLUE" || target.faction === "RED";
  }

  // Humans and Zombies can attack neutral monsters
  if (isTargetNeutral) {
    return true;
  }

  // 7. General combat between opposing factions (Blue vs Red, Blue vs Zombie, Red vs Zombie)
  if (attacker.faction && target.faction && attacker.faction !== target.faction) {
    return true;
  }

  return false;
}

// ---------------------------------------------------------------------------
// Infection & Transformation Engine (§5)
// ---------------------------------------------------------------------------

export function createInfectionState(
  playerId: string,
  faction: FactionId
): PlayerInfectionState {
  return {
    playerId,
    faction,
    infectionMeter: 0,
    isDowned: false,
    isConvertedToZombie: faction === "ZOMBIE",
  };
}

export interface AddInfectionResult {
  state: PlayerInfectionState;
  triggeredDowned: boolean;
  actualAmountAdded: number;
}

/**
 * Add infection points to a player.
 * Uses class infectionResistance to mitigate added points.
 * Triggers Downed / Transformation Window when meter reaches 100.
 */
export function addInfection(
  current: PlayerInfectionState,
  rawAmount: number,
  nowMs: number,
  classId?: HumanClassId
): AddInfectionResult {
  // Zombies are immune to infection meter (§4)
  if (current.faction === "ZOMBIE" || current.isConvertedToZombie) {
    return { state: { ...current }, triggeredDowned: false, actualAmountAdded: 0 };
  }

  // If already downed, infection remains at 100
  if (current.isDowned) {
    return { state: { ...current }, triggeredDowned: false, actualAmountAdded: 0 };
  }

  const resistance = classId ? CLASS_COMBAT_MODIFIERS[classId].infectionResistance : 1.0;
  const scaledAmount = Math.max(1, Math.round(rawAmount / resistance));
  const newMeter = Math.min(MAX_INFECTION_METER, current.infectionMeter + scaledAmount);
  const reachedMax = newMeter >= MAX_INFECTION_METER;

  const nextState: PlayerInfectionState = {
    ...current,
    infectionMeter: newMeter,
    isDowned: reachedMax,
    downedAtTimestamp: reachedMax ? nowMs : current.downedAtTimestamp,
    transformationWindowExpiresAt: reachedMax
      ? nowMs + TRANSFORMATION_WINDOW_MS
      : current.transformationWindowExpiresAt,
  };

  return {
    state: nextState,
    triggeredDowned: reachedMax,
    actualAmountAdded: newMeter - current.infectionMeter,
  };
}

export interface ApplyCureResult {
  state: PlayerInfectionState;
  rescued: boolean;
  effectiveCureAmount: number;
}

/**
 * Apply antidote or cure item to reduce infection.
 * If player is downed, curing them rescues them back to human gameplay.
 */
export function applyCure(
  current: PlayerInfectionState,
  cureAmount: number,
  classId?: HumanClassId
): ApplyCureResult {
  // Zombies cannot be cured (§4)
  if (current.faction === "ZOMBIE" || current.isConvertedToZombie) {
    return { state: { ...current }, rescued: false, effectiveCureAmount: 0 };
  }

  const cureMult = classId ? CLASS_COMBAT_MODIFIERS[classId].cureMultiplier : 1.0;
  const effectiveCure = Math.round(cureAmount * cureMult);
  const newMeter = Math.max(0, current.infectionMeter - effectiveCure);

  const wasDowned = current.isDowned;
  const isRescued = wasDowned && newMeter < MAX_INFECTION_METER;

  const nextState: PlayerInfectionState = {
    ...current,
    infectionMeter: newMeter,
    isDowned: isRescued ? false : current.isDowned,
    transformationWindowExpiresAt: isRescued
      ? undefined
      : current.transformationWindowExpiresAt,
    downedAtTimestamp: isRescued ? undefined : current.downedAtTimestamp,
  };

  return {
    state: nextState,
    rescued: isRescued,
    effectiveCureAmount: current.infectionMeter - newMeter,
  };
}

export interface TransformationCheckResult {
  state: PlayerInfectionState;
  converted: boolean;
}

/**
 * Check if the 8-second transformation window has expired.
 * On expiry, authoritatively converts player to Zombie faction.
 */
export function checkTransformationExpiry(
  current: PlayerInfectionState,
  nowMs: number
): TransformationCheckResult {
  if (!current.isDowned || current.isConvertedToZombie) {
    return { state: { ...current }, converted: false };
  }

  const expiresAt = current.transformationWindowExpiresAt ?? 0;
  if (nowMs >= expiresAt) {
    // Window expired: player converts to Zombie!
    const nextState: PlayerInfectionState = {
      playerId: current.playerId,
      faction: "ZOMBIE",
      infectionMeter: 0,
      isDowned: false,
      downedAtTimestamp: undefined,
      transformationWindowExpiresAt: undefined,
      isConvertedToZombie: true,
    };
    return { state: nextState, converted: true };
  }

  return { state: { ...current }, converted: false };
}

// ---------------------------------------------------------------------------
// Zombie Biomass & Speed Mechanics (§4)
// ---------------------------------------------------------------------------

/**
 * Consume Biomass to heal Zombie HP.
 * Validates cooldown, stock, and faction.
 */
export function consumeBiomass(
  currentHp: number,
  maxHp: number,
  biomassStock: number,
  lastUsedAtMs: number,
  nowMs: number,
  faction: FactionId
): BiomassConsumeResult {
  if (faction !== "ZOMBIE") {
    return {
      success: false,
      newHp: currentHp,
      newBiomassStock: biomassStock,
      healedAmount: 0,
      nextAllowedAtMs: lastUsedAtMs,
      error: "Only Zombie faction can consume Biomass",
    };
  }

  if (biomassStock <= 0) {
    return {
      success: false,
      newHp: currentHp,
      newBiomassStock: 0,
      healedAmount: 0,
      nextAllowedAtMs: lastUsedAtMs,
      error: "No Biomass available",
    };
  }

  const elapsed = nowMs - lastUsedAtMs;
  if (elapsed < BIOMASS_COOLDOWN_MS) {
    return {
      success: false,
      newHp: currentHp,
      newBiomassStock: biomassStock,
      healedAmount: 0,
      nextAllowedAtMs: lastUsedAtMs + BIOMASS_COOLDOWN_MS,
      error: "Biomass is on cooldown",
    };
  }

  const healAmount = Math.max(1, Math.round(maxHp * BIOMASS_HEAL_PERCENT));
  const newHp = Math.min(maxHp, currentHp + healAmount);

  return {
    success: true,
    newHp,
    newBiomassStock: biomassStock - 1,
    healedAmount: newHp - currentHp,
    nextAllowedAtMs: nowMs + BIOMASS_COOLDOWN_MS,
  };
}

/**
 * Calculates movement speed multiplier.
 * Zombies get +10% speed ONLY inside Graveyard zones (§4).
 */
export function getMovementSpeedMultiplier(
  faction: FactionId,
  inGraveyardZone: boolean
): number {
  if (faction === "ZOMBIE" && inGraveyardZone) {
    return 1.0 + ZOMBIE_GRAVEYARD_SPEED_BONUS;
  }
  return 1.0;
}

// ---------------------------------------------------------------------------
// Damage Calculation (§6)
// ---------------------------------------------------------------------------

// Base ATK values per combat type (starting test values, tunable)
export const BASE_ATK_MELEE = 100;      // Light attack base
export const BASE_ATK_HEAVY = 160;      // Heavy strike base
export const BASE_ATK_RANGED = 90;      // Ranged/arrow base
export const BASE_ATK_SIEGE = 150;      // Siege/bomb base
export const BASE_DEF_HUMAN = 20;       // Human base DEF (before class)
export const BASE_DEF_ZOMBIE = 10;      // Zombie base DEF

export type AttackType = "MELEE_LIGHT" | "MELEE_HEAVY" | "RANGED" | "SIEGE";

export interface DamageCalculationInput {
  attackType: AttackType;
  attackerClassId?: HumanClassId;         // undefined for zombie
  attackerFaction: FactionId;
  targetDef: number;                       // resolved DEF of target
  skillMultiplier?: number;                // 1.0 default; >1 for skill boosts
}

export interface DamageCalculationResult {
  finalDamage: number;
  baseAtk: number;
  classMultiplier: number;
  defReduction: number;  // factor applied
}

/**
 * Server-authoritative damage formula.
 * finalDamage = floor( baseATK × classMultiplier × skillMultiplier × (100 / (100 + targetDEF)) )
 * Clamped to [1, 9999].
 * Per GAMEPLAY_RULES.md §6 and GoPet confirmed formula pattern.
 */
export function calculateDamage(input: DamageCalculationInput): DamageCalculationResult {
  const { attackType, attackerClassId, skillMultiplier = 1.0, targetDef } = input;

  let baseAtk: number;
  let classMultiplier = 1.0;

  // Resolve base ATK by attack type
  switch (attackType) {
    case "MELEE_LIGHT":  baseAtk = BASE_ATK_MELEE;  break;
    case "MELEE_HEAVY":  baseAtk = BASE_ATK_HEAVY;  break;
    case "RANGED":       baseAtk = BASE_ATK_RANGED; break;
    case "SIEGE":        baseAtk = BASE_ATK_SIEGE;  break;
  }

  // Apply class multiplier for humans
  if (attackerClassId && CLASS_COMBAT_MODIFIERS[attackerClassId]) {
    const mods = CLASS_COMBAT_MODIFIERS[attackerClassId];
    switch (attackType) {
      case "MELEE_LIGHT":
      case "MELEE_HEAVY":
        classMultiplier = mods.meleeDamageMultiplier;
        break;
      case "RANGED":
        classMultiplier = mods.rangedDamageMultiplier;
        break;
      case "SIEGE":
        classMultiplier = mods.siegeDamageMultiplier;
        break;
    }
  }

  // DEF reduction factor: (100 / (100 + DEF)), min DEF=0
  const safeDef = Math.max(0, targetDef);
  const defReduction = 100 / (100 + safeDef);

  const raw = baseAtk * classMultiplier * skillMultiplier * defReduction;
  const finalDamage = Math.max(1, Math.min(9999, Math.floor(raw)));

  return { finalDamage, baseAtk, classMultiplier, defReduction };
}

// ---------------------------------------------------------------------------
// Active Skill Definitions (§6)
// ---------------------------------------------------------------------------

export type ActiveSkillId =
  | "HEAVY_STRIKE"      // Warrior
  | "WHIRLWIND"         // Warrior
  | "CHARGE"            // Warrior
  | "MULTI_SHOT"        // Ranger
  | "EXPLOSIVE_ARROW"   // Ranger
  | "SNARE_TRAP"        // Ranger
  | "SHIELD_WALL"       // Tank
  | "TAUNT"             // Tank
  | "FORTIFY";          // Tank

export interface ActiveSkillDefinition {
  id: ActiveSkillId;
  classId: HumanClassId;
  cooldownMs: number;
  /** Damage multiplier applied on top of base attack (1.0 = normal attack) */
  damageMult: number;
  /** Range in pixels (0 = melee range) */
  rangeOverridePx?: number;
  /** Attack type this skill uses */
  attackType: AttackType;
  /** Number of targets hit (1 = single, -1 = AOE all in range) */
  hitCount: number;
  /** Duration of any effect in ms (0 if instant) */
  effectDurationMs: number;
  description: string;
}

export const ACTIVE_SKILL_DEFINITIONS: Record<ActiveSkillId, ActiveSkillDefinition> = {
  // Warrior skills
  HEAVY_STRIKE: {
    id: "HEAVY_STRIKE",
    classId: "WARRIOR",
    cooldownMs: 6000,
    damageMult: 1.8,
    attackType: "MELEE_HEAVY",
    hitCount: 1,
    effectDurationMs: 0,
    description: "Delivers a powerful melee blow dealing 1.8× damage. 6s cooldown.",
  },
  WHIRLWIND: {
    id: "WHIRLWIND",
    classId: "WARRIOR",
    cooldownMs: 12000,
    damageMult: 0.9,
    attackType: "MELEE_LIGHT",
    hitCount: -1, // AOE: hits all enemies in MELEE_ATTACK_RANGE
    effectDurationMs: 0,
    description: "Spins to hit all nearby enemies for 0.9× damage each. 12s cooldown.",
  },
  CHARGE: {
    id: "CHARGE",
    classId: "WARRIOR",
    cooldownMs: 15000,
    damageMult: 1.4,
    attackType: "MELEE_HEAVY",
    rangeOverridePx: 300, // dashes up to 300px to target
    hitCount: 1,
    effectDurationMs: 500, // 0.5s knockback stun on target
    description: "Charges toward a target dealing 1.4× damage and briefly stunning. 15s cooldown.",
  },

  // Ranger skills
  MULTI_SHOT: {
    id: "MULTI_SHOT",
    classId: "RANGER",
    cooldownMs: 8000,
    damageMult: 0.7,
    attackType: "RANGED",
    hitCount: 3, // 3 arrows in a spread
    effectDurationMs: 0,
    description: "Fires 3 arrows simultaneously, each dealing 0.7× ranged damage. 8s cooldown.",
  },
  EXPLOSIVE_ARROW: {
    id: "EXPLOSIVE_ARROW",
    classId: "RANGER",
    cooldownMs: 18000,
    damageMult: 2.0,
    attackType: "RANGED",
    hitCount: -1, // AOE on impact
    effectDurationMs: 0,
    description: "Fires an explosive arrow dealing 2.0× damage in an area on impact. 18s cooldown.",
  },
  SNARE_TRAP: {
    id: "SNARE_TRAP",
    classId: "RANGER",
    cooldownMs: 20000,
    damageMult: 0.5,
    attackType: "MELEE_LIGHT",
    hitCount: 1,
    effectDurationMs: 3000, // snared for 3s
    description: "Places a snare trap that deals 0.5× damage and roots the first enemy for 3s. 20s cooldown.",
  },

  // Tank skills
  SHIELD_WALL: {
    id: "SHIELD_WALL",
    classId: "TANK",
    cooldownMs: 20000,
    damageMult: 0,   // no damage — defensive
    attackType: "MELEE_LIGHT",
    hitCount: 0,
    effectDurationMs: 5000, // 5s shield wall active
    description: "Raises shield, reducing incoming damage to self and adjacent allies by 50% for 5s. 20s cooldown.",
  },
  TAUNT: {
    id: "TAUNT",
    classId: "TANK",
    cooldownMs: 15000,
    damageMult: 0,
    attackType: "MELEE_LIGHT",
    hitCount: -1, // affects all enemies in radius
    effectDurationMs: 4000, // 4s taunt
    description: "Taunts enemies in range, forcing AI monsters to target the Tank for 4s. 15s cooldown.",
  },
  FORTIFY: {
    id: "FORTIFY",
    classId: "TANK",
    cooldownMs: 25000,
    damageMult: 0,
    attackType: "MELEE_LIGHT",
    hitCount: 0,
    effectDurationMs: 8000, // 8s fortify buff
    description: "Channels repair energy on a structure, restoring +40% extra HP per repair action for 8s. 25s cooldown.",
  },
};

export function getSkillDefinition(skillId: ActiveSkillId): ActiveSkillDefinition {
  return ACTIVE_SKILL_DEFINITIONS[skillId];
}

export function getSkillsForClass(classId: HumanClassId): ActiveSkillDefinition[] {
  return Object.values(ACTIVE_SKILL_DEFINITIONS).filter((s) => s.classId === classId);
}
