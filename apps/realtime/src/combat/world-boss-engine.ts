import crypto from "crypto";
import { logger } from "../logger.js";
import { DamageCalculator, MIN_DAMAGE } from "./damage-calculator.js";
import type {
  BattleReward,
  BossAttackTelegraph,
  BossContribution,
  BossPhase,
  CombatBossState,
  CombatPetState,
  PetSkill,
} from "./types.js";

export interface WorldBossEngineOptions {
  bossId?: string;
  name?: string;
  element?: string;
  maxHp?: number;
  maxArmor?: number;
  baseAtk?: number;
  baseDef?: number;
  minParticipationForReward?: number;
}

export class WorldBossEngine {
  public bossState: CombatBossState;
  public pets = new Map<string, CombatPetState>(); // petId -> CombatPetState
  public contributions = new Map<string, BossContribution>(); // playerId -> BossContribution
  public currentTurn = 1;
  public minParticipationForReward: number;
  public rewardsCommitted = false;
  public rewards: BattleReward[] = [];

  constructor(options: WorldBossEngineOptions = {}) {
    const maxHp = options.maxHp || 100000;
    const maxArmor = options.maxArmor || 25000;
    const baseDef = options.baseDef || 100;

    this.bossState = {
      bossId: options.bossId || "boss_gargoyle_1",
      name: options.name || "Iron Gargoyle Overlord",
      element: options.element || "METAL",
      phase: "PHASE_1_ARMOR",
      maxHp,
      currentHp: maxHp,
      maxArmor,
      currentArmor: maxArmor,
      baseAtk: options.baseAtk || 250,
      baseDef,
      activeDef: baseDef * 2, // High defense in Phase 1 Armor
    };

    this.minParticipationForReward = options.minParticipationForReward || 2;
  }

  public registerPet(pet: CombatPetState): void {
    this.pets.set(pet.petId, { ...pet });
    if (!this.contributions.has(pet.ownerId)) {
      this.contributions.set(pet.ownerId, {
        playerId: pet.ownerId,
        damageDealt: 0,
        healingDone: 0,
        shieldProvided: 0,
        breakDamage: 0,
        supportPoints: 0,
        participationCount: 0,
        compositeScore: 0,
        lastActionAt: new Date().toISOString(),
      });
    }
  }

  public getPetByOwner(ownerId: string): CombatPetState | undefined {
    for (const pet of this.pets.values()) {
      if (pet.ownerId === ownerId) return pet;
    }
    return undefined;
  }

  /**
   * Authoritative Action Execution Pipeline.
   */
  public executePlayerAction(
    playerId: string,
    petInstanceId: string,
    skillId: string,
    targetId: string
  ): {
    success: boolean;
    error?: string;
    actionType?: string;
    damageResult?: number;
    healResult?: number;
    shieldResult?: number;
    breakResult?: number;
    bossPhase?: BossPhase;
    bossHpRemaining?: number;
  } {
    // 1. Verify Pet Ownership
    const pet = this.pets.get(petInstanceId);
    if (!pet || pet.ownerId !== playerId) {
      return { success: false, error: "Pet not found or not owned by player" };
    }

    if (pet.currentHp <= 0) {
      return { success: false, error: "Pet is knocked out and cannot act" };
    }

    // 2. Verify Skill Ownership
    const skill = pet.skills.find((s) => s.id === skillId);
    if (!skill) {
      return { success: false, error: "Skill not owned by pet" };
    }

    // 3. Verify Cooldown
    const cooldownRemaining = pet.skillCooldowns[skillId] || 0;
    if (cooldownRemaining > 0) {
      return { success: false, error: `Skill is on cooldown (${cooldownRemaining} turns left)` };
    }

    // 4. Verify Energy
    if (pet.currentEnergy < skill.energyCost) {
      return { success: false, error: `Insufficient energy (requires ${skill.energyCost}, has ${pet.currentEnergy})` };
    }

    // Deduct energy and set cooldown
    pet.currentEnergy -= skill.energyCost;
    if (skill.cooldownTurns > 0) {
      pet.skillCooldowns[skillId] = skill.cooldownTurns;
    }

    // Update contribution tracking
    const contribution = this.contributions.get(playerId)!;
    contribution.participationCount += 1;
    contribution.lastActionAt = new Date().toISOString();

    // 5. Execute Action based on Skill Type
    if (skill.type === "ATTACK" || skill.type === "BREAK") {
      let breakAmount = 0;
      if (this.bossState.phase === "PHASE_1_ARMOR" && skill.breakPower) {
        breakAmount = skill.breakPower;
        this.bossState.currentArmor = Math.max(0, this.bossState.currentArmor - breakAmount);
        contribution.breakDamage += breakAmount;
      }

      // Roll server RNG for critical hit (10% base chance)
      const isCrit = Math.random() < 0.1;
      const damageCalc = DamageCalculator.calculateDamage(
        pet.atk,
        skill,
        this.bossState.activeDef,
        {
          isCrit,
          elementalModifier: 1.0, // Strictly 1.0 in Beta
        }
      );

      const damageDealt = damageCalc.hpDamageDealt;
      this.bossState.currentHp = Math.max(0, this.bossState.currentHp - damageDealt);
      contribution.damageDealt += damageDealt;

      // Check phase transitions
      this.checkPhaseTransitions();

      this.recalculateCompositeScore(contribution);

      return {
        success: true,
        actionType: skill.type,
        damageResult: damageDealt,
        breakResult: breakAmount,
        bossPhase: this.bossState.phase,
        bossHpRemaining: this.bossState.currentHp,
      };
    }

    if (skill.type === "HEAL") {
      const healAmount = DamageCalculator.calculateHeal(pet.atk, skill);
      let totalHealed = 0;

      // Heal all party pets in room
      for (const p of this.pets.values()) {
        if (p.currentHp > 0 && p.currentHp < p.maxHp) {
          const actualHeal = Math.min(p.maxHp - p.currentHp, healAmount);
          p.currentHp += actualHeal;
          totalHealed += actualHeal;
        }
      }

      contribution.healingDone += totalHealed;
      contribution.supportPoints += 50;
      this.recalculateCompositeScore(contribution);

      return {
        success: true,
        actionType: "HEAL",
        healResult: totalHealed,
        bossPhase: this.bossState.phase,
        bossHpRemaining: this.bossState.currentHp,
      };
    }

    if (skill.type === "SHIELD") {
      const shieldAmount = DamageCalculator.calculateShield(pet.def, skill);
      let totalShield = 0;

      for (const p of this.pets.values()) {
        if (p.currentHp > 0) {
          p.currentShield += shieldAmount;
          totalShield += shieldAmount;
        }
      }

      contribution.shieldProvided += totalShield;
      contribution.supportPoints += 50;
      this.recalculateCompositeScore(contribution);

      return {
        success: true,
        actionType: "SHIELD",
        shieldResult: totalShield,
        bossPhase: this.bossState.phase,
        bossHpRemaining: this.bossState.currentHp,
      };
    }

    return { success: true, actionType: skill.type };
  }

  /**
   * Recalculate multi-dimensional composite contribution score.
   */
  private recalculateCompositeScore(c: BossContribution): void {
    // Composite weights: 1.0 damage, 1.5 break, 1.2 healing, 1.2 shields, support points
    c.compositeScore = Math.floor(
      c.damageDealt * 1.0 +
      c.breakDamage * 1.5 +
      c.healingDone * 1.2 +
      c.shieldProvided * 1.2 +
      c.supportPoints
    );
  }

  /**
   * Check and trigger boss phase transitions.
   */
  public checkPhaseTransitions(): BossPhase {
    if (this.bossState.currentHp <= 0) {
      this.bossState.phase = "DEFEATED";
      this.settleRewards();
      return "DEFEATED";
    }

    const hpRatio = this.bossState.currentHp / this.bossState.maxHp;

    // Transition from Phase 1 Armor to Phase 2 Weak Point
    if (this.bossState.phase === "PHASE_1_ARMOR" && this.bossState.currentArmor <= 0) {
      this.bossState.phase = "PHASE_2_WEAK_POINT";
      this.bossState.activeDef = Math.floor(this.bossState.baseDef * 0.5); // 50% defense vulnerability
      logger.info({ bossId: this.bossState.bossId }, "Boss entered PHASE_2_WEAK_POINT");
      return "PHASE_2_WEAK_POINT";
    }

    // Transition to Phase 3 Boss Ultimate when HP drops below 50%
    if (this.bossState.phase === "PHASE_2_WEAK_POINT" && hpRatio < 0.5) {
      this.bossState.phase = "PHASE_3_BOSS_ULTIMATE";
      this.bossState.activeDef = this.bossState.baseDef;
      this.bossState.telegraphedAttack = {
        attackId: "boss_ult_cataclysm",
        name: "Cataclysmic Shockwave",
        isAoe: true,
        estimatedDamage: 400,
        warningTurnsRemaining: 1,
        description: "Boss is gathering immense energy! Cast shields or heal immediately!",
      };
      logger.info({ bossId: this.bossState.bossId }, "Boss entered PHASE_3_BOSS_ULTIMATE with telegraphed AOE");
      return "PHASE_3_BOSS_ULTIMATE";
    }

    // Transition to Final Enrage when HP drops below 20%
    if (this.bossState.phase === "PHASE_3_BOSS_ULTIMATE" && hpRatio < 0.2) {
      this.bossState.phase = "PHASE_FINAL_ENRAGE";
      this.bossState.activeDef = Math.floor(this.bossState.baseDef * 0.8);
      this.bossState.telegraphedAttack = undefined;
      logger.info({ bossId: this.bossState.bossId }, "Boss entered PHASE_FINAL_ENRAGE");
      return "PHASE_FINAL_ENRAGE";
    }

    return this.bossState.phase;
  }

  /**
   * Turn advancement: decrements pet skill cooldowns, restores energy, and executes boss attacks.
   */
  public advanceTurn(): {
    turn: number;
    bossPhase: BossPhase;
    bossAction?: string;
    totalPartyDamage?: number;
  } {
    this.currentTurn += 1;

    // 1. Tick cooldowns and regenerate energy for pets
    for (const pet of this.pets.values()) {
      if (pet.currentHp > 0) {
        pet.currentEnergy = Math.min(pet.maxEnergy, pet.currentEnergy + 10);
        // Clear shields at turn start
        pet.currentShield = 0;

        for (const skillId of Object.keys(pet.skillCooldowns)) {
          if (pet.skillCooldowns[skillId] > 0) {
            pet.skillCooldowns[skillId] -= 1;
          }
        }
      }
    }

    // 2. Execute Boss Attack
    let bossAction = "Basic Swipe";
    let totalPartyDamage = 0;

    if (this.bossState.telegraphedAttack) {
      if (this.bossState.telegraphedAttack.warningTurnsRemaining > 0) {
        this.bossState.telegraphedAttack.warningTurnsRemaining -= 1;
        bossAction = `Charging: ${this.bossState.telegraphedAttack.name}`;
      } else {
        // Unleash Ultimate!
        bossAction = `UNLEASHED: ${this.bossState.telegraphedAttack.name}`;
        const rawDamage = this.bossState.telegraphedAttack.estimatedDamage;

        for (const pet of this.pets.values()) {
          if (pet.currentHp > 0) {
            const actualDamage = Math.max(MIN_DAMAGE, rawDamage - pet.currentShield);
            pet.currentHp = Math.max(0, pet.currentHp - actualDamage);
            totalPartyDamage += actualDamage;
          }
        }

        this.bossState.telegraphedAttack = undefined;
      }
    } else {
      // Normal attack on random pet
      const alivePets = Array.from(this.pets.values()).filter((p) => p.currentHp > 0);
      if (alivePets.length > 0) {
        const target = alivePets[Math.floor(Math.random() * alivePets.length)];
        const dmg = Math.max(MIN_DAMAGE, this.bossState.baseAtk - target.def);
        target.currentHp = Math.max(0, target.currentHp - dmg);
        totalPartyDamage += dmg;
        bossAction = `Attacked ${target.name} for ${dmg} DMG`;
      }
    }

    return {
      turn: this.currentTurn,
      bossPhase: this.bossState.phase,
      bossAction,
      totalPartyDamage,
    };
  }

  /**
   * Settle rewards deterministically based on composite score & anti-AFK criteria.
   */
  public settleRewards(): BattleReward[] {
    if (this.rewardsCommitted) return this.rewards;
    this.rewardsCommitted = true;

    // Rank players by compositeScore descending
    const ranked = Array.from(this.contributions.values()).sort(
      (a, b) => b.compositeScore - a.compositeScore
    );

    this.rewards = ranked.map((c, index) => {
      const isEligible = c.participationCount >= this.minParticipationForReward;
      const rank = index + 1;

      if (!isEligible) {
        // Disqualified by Anti-AFK check
        return {
          playerId: c.playerId,
          gold: 0,
          exp: 0,
          gems: 0,
          rank,
          isEligible: false,
          claimed: false,
        };
      }

      // Rank-based tiered rewards
      const baseGold = 500;
      const rankMultiplier = rank === 1 ? 2.5 : rank === 2 ? 1.8 : rank === 3 ? 1.4 : 1.0;

      return {
        playerId: c.playerId,
        gold: Math.floor(baseGold * rankMultiplier),
        exp: Math.floor(300 * rankMultiplier),
        gems: rank === 1 ? 20 : rank <= 3 ? 10 : 5,
        rank,
        isEligible: true,
        claimed: false,
      };
    });

    logger.info({ rewardsCount: this.rewards.length }, "World Boss rewards settled idempotently");
    return this.rewards;
  }
}
