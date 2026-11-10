import crypto from "crypto";
import { logger } from "../logger.js";
import { DamageCalculator } from "./damage-calculator.js";
import { EloCalculator, DEFAULT_BASE_RATING } from "./elo.js";
import type { CombatPetState } from "./types.js";
import type { PvPMatchResult, PvPMatchState, PvPTurnAction } from "./pvp-types.js";

export interface PvPEngineOptions {
  roomId: string;
  player1Id: string;
  player2Id: string;
  player1Pet: CombatPetState;
  player2Pet: CombatPetState;
  turnDurationSeconds?: number;
  maxTurns?: number;
  player1Rating?: number;
  player2Rating?: number;
}

export class PvPEngine {
  public matchState: PvPMatchState;
  public turnDurationSeconds: number;
  public maxTurns: number;
  public player1Rating: number;
  public player2Rating: number;
  public isSettled = false;

  constructor(options: PvPEngineOptions) {
    this.turnDurationSeconds = options.turnDurationSeconds || 15;
    this.maxTurns = options.maxTurns || 20;
    this.player1Rating = options.player1Rating || DEFAULT_BASE_RATING;
    this.player2Rating = options.player2Rating || DEFAULT_BASE_RATING;

    const deadline = new Date(Date.now() + this.turnDurationSeconds * 1000).toISOString();

    const normalizePet = (pet: CombatPetState, ownerId: string): CombatPetState => ({
      ...pet,
      petId: pet.petId || `pet_${ownerId.slice(0, 8)}`,
      ownerId: pet.ownerId || ownerId,
      name: pet.name || "Battle Pet",
      element: pet.element || "FIRE",
      level: Number.isFinite(pet.level) ? pet.level : 1,
      maxHp: Number.isFinite(pet.maxHp) && pet.maxHp > 0 ? pet.maxHp : 1000,
      currentHp: Number.isFinite(pet.currentHp) && pet.currentHp >= 0 ? pet.currentHp : (pet.maxHp || 1000),
      atk: Number.isFinite(pet.atk) && pet.atk > 0 ? pet.atk : 100,
      def: Number.isFinite(pet.def) && pet.def >= 0 ? pet.def : 50,
      spd: Number.isFinite(pet.spd) && pet.spd >= 0 ? pet.spd : 60,
      maxEnergy: Number.isFinite(pet.maxEnergy) && pet.maxEnergy > 0 ? pet.maxEnergy : 100,
      currentEnergy: Number.isFinite(pet.currentEnergy) && pet.currentEnergy >= 0 ? pet.currentEnergy : 100,
      currentShield: Number.isFinite(pet.currentShield) ? pet.currentShield : 0,
      skills: (pet.skills && pet.skills.length > 0 ? pet.skills : [
        { id: "basic_strike", name: "Basic Strike", type: "ATTACK" as const, multiplier: 1.0, energyCost: 0, cooldownTurns: 0 },
      ]).map((s) => ({
        ...s,
        type: s.type || "ATTACK",
        multiplier: Number.isFinite(s.multiplier) && s.multiplier > 0 ? s.multiplier : 1.0,
        energyCost: Number.isFinite(s.energyCost) && s.energyCost >= 0 ? s.energyCost : 0,
        cooldownTurns: Number.isFinite(s.cooldownTurns) ? s.cooldownTurns : 0,
      })),
      skillCooldowns: pet.skillCooldowns || {},
      statusEffects: pet.statusEffects || {},
    });

    this.matchState = {
      roomId: options.roomId,
      player1Id: options.player1Id,
      player2Id: options.player2Id,
      player1Pet: normalizePet(options.player1Pet, options.player1Id),
      player2Pet: normalizePet(options.player2Pet, options.player2Id),
      currentTurn: 1,
      turnDeadline: deadline,
      turnActions: new Map<string, PvPTurnAction>(),
      isFinished: false,
    };
  }

  public getPetByPlayer(playerId: string): CombatPetState | undefined {
    if (playerId === this.matchState.player1Id) return this.matchState.player1Pet;
    if (playerId === this.matchState.player2Id) return this.matchState.player2Pet;
    return undefined;
  }

  public getOpponentPet(playerId: string): CombatPetState | undefined {
    if (playerId === this.matchState.player1Id) return this.matchState.player2Pet;
    if (playerId === this.matchState.player2Id) return this.matchState.player1Pet;
    return undefined;
  }

  /**
   * Submit an action for the current turn.
   */
  public submitAction(
    playerId: string,
    action: Omit<PvPTurnAction, "turnId" | "playerId" | "timestamp">
  ): { success: boolean; error?: string; bothSubmitted: boolean } {
    if (this.matchState.isFinished) {
      return { success: false, error: "Match has already finished", bothSubmitted: false };
    }

    if (playerId !== this.matchState.player1Id && playerId !== this.matchState.player2Id) {
      return { success: false, error: "Player is not a participant in this duel", bothSubmitted: false };
    }

    const pet = this.getPetByPlayer(playerId)!;
    if (pet.currentHp <= 0) {
      return { success: false, error: "Pet is knocked out", bothSubmitted: false };
    }

    const skill = pet.skills.find((s) => s.id === action.skillId);
    if (!skill) {
      return { success: false, error: "Skill not found on pet", bothSubmitted: false };
    }

    if (pet.currentEnergy < skill.energyCost) {
      return { success: false, error: "Insufficient energy", bothSubmitted: false };
    }

    const fullAction: PvPTurnAction = {
      turnId: this.matchState.currentTurn,
      actionId: action.actionId,
      playerId,
      petInstanceId: action.petInstanceId,
      skillId: action.skillId,
      targetId: action.targetId,
      timestamp: new Date().toISOString(),
      isDefaultTimeoutAction: false,
    };

    this.matchState.turnActions.set(playerId, fullAction);

    const bothSubmitted =
      this.matchState.turnActions.has(this.matchState.player1Id) &&
      this.matchState.turnActions.has(this.matchState.player2Id);

    return { success: true, bothSubmitted };
  }

  /**
   * Resolve the current turn. Executed when both players have submitted or upon timeout.
   */
  public resolveTurn(): {
    turn: number;
    events: {
      actorId: string;
      skillId: string;
      damageDealt: number;
      targetHpRemaining: number;
      isCrit: boolean;
    }[];
    isFinished: boolean;
    result?: PvPMatchResult;
  } {
    if (this.matchState.isFinished) {
      return { turn: this.matchState.currentTurn, events: [], isFinished: true, result: this.matchState.result };
    }

    const events: {
      actorId: string;
      skillId: string;
      damageDealt: number;
      targetHpRemaining: number;
      isCrit: boolean;
    }[] = [];

    // 1. Auto-inject default basic action for any player who timed out
    this.injectDefaultActionIfMissing(this.matchState.player1Id);
    this.injectDefaultActionIfMissing(this.matchState.player2Id);

    const action1 = this.matchState.turnActions.get(this.matchState.player1Id)!;
    const action2 = this.matchState.turnActions.get(this.matchState.player2Id)!;

    // 2. Sort actions by pet speed descending (faster pet moves first)
    const p1Pet = this.matchState.player1Pet;
    const p2Pet = this.matchState.player2Pet;

    let actionOrder: { action: PvPTurnAction; actorPet: CombatPetState; targetPet: CombatPetState }[];

    if (p1Pet.spd >= p2Pet.spd) {
      actionOrder = [
        { action: action1, actorPet: p1Pet, targetPet: p2Pet },
        { action: action2, actorPet: p2Pet, targetPet: p1Pet },
      ];
    } else {
      actionOrder = [
        { action: action2, actorPet: p2Pet, targetPet: p1Pet },
        { action: action1, actorPet: p1Pet, targetPet: p2Pet },
      ];
    }

    // 3. Execute actions in order
    for (const step of actionOrder) {
      // If actor was knocked out by faster opponent, they cannot act
      if (step.actorPet.currentHp <= 0) continue;

      const skill = step.actorPet.skills.find((s) => s.id === step.action.skillId) || step.actorPet.skills[0];

      // Deduct energy
      step.actorPet.currentEnergy = Math.max(0, step.actorPet.currentEnergy - skill.energyCost);

      // Roll server RNG for critical hit (10%)
      const isCrit = Math.random() < 0.1;

      // Calculate authoritative damage using Confirmed Option B
      const damageCalc = DamageCalculator.calculateDamage(
        step.actorPet.atk,
        skill,
        step.targetPet.def,
        {
          isCrit,
          elementalModifier: 1.0, // Strictly 1.0 in Beta
        }
      );

      const dmg = damageCalc.hpDamageDealt;
      step.targetPet.currentHp = Math.max(0, step.targetPet.currentHp - dmg);

      events.push({
        actorId: step.action.playerId,
        skillId: skill.id,
        damageDealt: dmg,
        targetHpRemaining: step.targetPet.currentHp,
        isCrit: damageCalc.isCrit,
      });

      // Check if target was knocked out
      if (step.targetPet.currentHp <= 0) break;
    }

    // 4. Check for Winner / Game Over
    const p1Alive = this.matchState.player1Pet.currentHp > 0;
    const p2Alive = this.matchState.player2Pet.currentHp > 0;

    let isFinished = false;
    let winnerId: string | undefined;
    let loserId: string | undefined;

    if (!p1Alive && p2Alive) {
      isFinished = true;
      winnerId = this.matchState.player2Id;
      loserId = this.matchState.player1Id;
    } else if (!p2Alive && p1Alive) {
      isFinished = true;
      winnerId = this.matchState.player1Id;
      loserId = this.matchState.player2Id;
    } else if (!p1Alive && !p2Alive) {
      isFinished = true; // Double KO -> Draw
    } else if (this.matchState.currentTurn >= this.maxTurns) {
      // Max turns reached -> higher % HP wins
      isFinished = true;
      const p1Pct = this.matchState.player1Pet.currentHp / this.matchState.player1Pet.maxHp;
      const p2Pct = this.matchState.player2Pet.currentHp / this.matchState.player2Pet.maxHp;
      if (p1Pct > p2Pct) {
        winnerId = this.matchState.player1Id;
        loserId = this.matchState.player2Id;
      } else if (p2Pct > p1Pct) {
        winnerId = this.matchState.player2Id;
        loserId = this.matchState.player1Id;
      }
    }

    if (isFinished) {
      this.matchState.isFinished = true;
      this.matchState.result = this.settleMatch(winnerId, loserId);
    } else {
      // Advance to next turn
      this.matchState.currentTurn += 1;
      this.matchState.turnActions.clear();
      this.matchState.turnDeadline = new Date(
        Date.now() + this.turnDurationSeconds * 1000
      ).toISOString();

      // Energy recharge (+10 per turn)
      this.matchState.player1Pet.currentEnergy = Math.min(
        this.matchState.player1Pet.maxEnergy,
        this.matchState.player1Pet.currentEnergy + 10
      );
      this.matchState.player2Pet.currentEnergy = Math.min(
        this.matchState.player2Pet.maxEnergy,
        this.matchState.player2Pet.currentEnergy + 10
      );
    }

    return {
      turn: this.matchState.currentTurn - (isFinished ? 0 : 1),
      events,
      isFinished,
      result: this.matchState.result,
    };
  }

  private injectDefaultActionIfMissing(playerId: string): void {
    if (!this.matchState.turnActions.has(playerId)) {
      const pet = this.getPetByPlayer(playerId)!;
      const defaultSkill = pet.skills[0]; // Basic attack
      const opponentPet = this.getOpponentPet(playerId)!;

      this.matchState.turnActions.set(playerId, {
        turnId: this.matchState.currentTurn,
        actionId: crypto.randomUUID(),
        playerId,
        petInstanceId: pet.petId,
        skillId: defaultSkill ? defaultSkill.id : "basic_strike",
        targetId: opponentPet.petId,
        timestamp: new Date().toISOString(),
        isDefaultTimeoutAction: true,
      });
    }
  }

  /**
   * Settle match result and Elo ratings idempotently.
   */
  public settleMatch(winnerId?: string, loserId?: string): PvPMatchResult {
    if (this.isSettled && this.matchState.result) {
      return this.matchState.result;
    }
    this.isSettled = true;

    const matchId = crypto.randomUUID();
    let status: "FINISHED" | "DRAW" = "FINISHED";
    let scoreA = 0.5;

    if (winnerId === this.matchState.player1Id) {
      scoreA = 1.0;
    } else if (winnerId === this.matchState.player2Id) {
      scoreA = 0.0;
    } else {
      status = "DRAW";
      scoreA = 0.5;
    }

    const { changeA, changeB } = EloCalculator.calculateRatingChanges(
      this.matchState.player1Id,
      this.player1Rating,
      this.matchState.player2Id,
      this.player2Rating,
      scoreA
    );

    const rewards = [
      {
        playerId: this.matchState.player1Id,
        gold: winnerId === this.matchState.player1Id ? 200 : status === "DRAW" ? 100 : 50,
        exp: winnerId === this.matchState.player1Id ? 150 : status === "DRAW" ? 80 : 40,
      },
      {
        playerId: this.matchState.player2Id,
        gold: winnerId === this.matchState.player2Id ? 200 : status === "DRAW" ? 100 : 50,
        exp: winnerId === this.matchState.player2Id ? 150 : status === "DRAW" ? 80 : 40,
      },
    ];

    const result: PvPMatchResult = {
      matchId,
      roomId: this.matchState.roomId,
      status,
      winnerId,
      loserId,
      turnsTotal: this.matchState.currentTurn,
      ratingChanges: [changeA, changeB],
      rewards,
      settledAt: new Date().toISOString(),
    };

    this.matchState.result = result;
    logger.info({ matchId, winnerId, status, ratingChanges: [changeA, changeB] }, "PvP match settled");
    return result;
  }

  /**
   * Annul match due to disconnect timeout or server error (Confirmed Beta Option B: 0 rating change).
   */
  public annulMatch(reason = "DISCONNECT_TIMEOUT"): PvPMatchResult {
    if (this.isSettled && this.matchState.result) {
      return this.matchState.result;
    }
    this.isSettled = true;
    this.matchState.isFinished = true;

    const matchId = crypto.randomUUID();
    const { changeA, changeB } = EloCalculator.calculateAnnulment(
      this.matchState.player1Id,
      this.player1Rating,
      this.matchState.player2Id,
      this.player2Rating
    );

    const result: PvPMatchResult = {
      matchId,
      roomId: this.matchState.roomId,
      status: "ANNULLED",
      turnsTotal: this.matchState.currentTurn,
      ratingChanges: [changeA, changeB], // 0 delta
      rewards: [
        { playerId: this.matchState.player1Id, gold: 0, exp: 0 },
        { playerId: this.matchState.player2Id, gold: 0, exp: 0 },
      ],
      annulmentReason: reason,
      settledAt: new Date().toISOString(),
    };

    this.matchState.result = result;
    logger.info({ matchId, reason }, "PvP match annulled with 0 rating adjustment");
    return result;
  }
}
