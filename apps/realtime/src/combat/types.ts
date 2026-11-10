export type SkillType = "ATTACK" | "HEAL" | "SHIELD" | "BREAK" | "BUFF" | "DEBUFF";

export type BossPhase =
  | "PHASE_1_ARMOR"
  | "PHASE_2_WEAK_POINT"
  | "PHASE_3_BOSS_ULTIMATE"
  | "PHASE_FINAL_ENRAGE"
  | "DEFEATED"
  | "TIMEOUT";

export interface PetSkill {
  id: string;
  name: string;
  type: SkillType;
  multiplier: number;         // e.g. 1.5 for 150% ATK
  energyCost: number;         // e.g. 20
  cooldownTurns: number;      // e.g. 2
  breakPower?: number;        // reduces boss armor in phase 1
  healPower?: number;         // restores ally HP
  shieldPower?: number;       // gives damage shield
  buffModifier?: number;      // e.g. +20% ATK
}

export interface CombatPetState {
  petId: string;
  ownerId: string;
  name: string;
  element: string; // "FIRE" | "WATER" | "WOOD" | "EARTH" | "METAL"
  level: number;
  maxHp: number;
  currentHp: number;
  atk: number;
  def: number;
  spd: number;
  maxEnergy: number;
  currentEnergy: number;
  currentShield: number;
  skills: PetSkill[];
  skillCooldowns: Record<string, number>; // skillId -> remaining turns
  statusEffects: Record<string, { duration: number; value: number }>;
}

export interface BossAttackTelegraph {
  attackId: string;
  name: string;
  isAoe: boolean;
  targetId?: string;
  estimatedDamage: number;
  warningTurnsRemaining: number;
  description: string;
}

export interface CombatBossState {
  bossId: string;
  name: string;
  element: string;
  phase: BossPhase;
  maxHp: number;
  currentHp: number;
  maxArmor: number;
  currentArmor: number;
  baseAtk: number;
  baseDef: number;
  activeDef: number; // Modulated by current phase (e.g. lower in WEAK_POINT)
  telegraphedAttack?: BossAttackTelegraph;
}

export interface BossContribution {
  playerId: string;
  damageDealt: number;
  healingDone: number;
  shieldProvided: number;
  breakDamage: number;
  supportPoints: number;
  participationCount: number;
  compositeScore: number;
  lastActionAt: string;
}

export interface BattleReward {
  playerId: string;
  gold: number;
  exp: number;
  gems: number;
  rank: number;
  isEligible: boolean; // false if anti-AFK threshold failed
  claimed: boolean;
}
