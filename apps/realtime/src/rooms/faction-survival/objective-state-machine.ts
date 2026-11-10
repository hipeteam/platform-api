/**
 * Faction Survival Warfare — Objective & Flag/Castle State Machine.
 *
 * Implements server-authoritative objective and victory condition evaluation per:
 * docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §2, §10, §11.
 */

import type { FactionId } from "./types.js";

// ---------------------------------------------------------------------------
// Types & Defaults
// ---------------------------------------------------------------------------

export type StructureType = "GATE" | "WALL" | "DEFENSIVE_TURRET";
export type StructureStatus = "INTACT" | "DAMAGED" | "BREACHED";
export type FlagState = "AT_BASE" | "CARRIED" | "DROPPED";

export interface CastleStructureState {
  id: string;
  type: StructureType;
  faction: "BLUE" | "RED";
  maxHp: number;
  currentHp: number;
  status: StructureStatus;
}

export interface FlagStateModel {
  faction: "BLUE" | "RED";
  state: FlagState;
  carrierPlayerId: string | null;
  x: number;
  y: number;
  baseX: number;
  baseY: number;
}

export interface CaptureZone {
  x: number;
  y: number;
  radius: number;
}

export interface MatchOutcome {
  winner: "BLUE" | "RED" | "ZOMBIE" | "DRAW";
  reason:
    | "FLAG_CAPTURED"
    | "ALL_HUMANS_CONVERTED"
    | "ALL_HUMANS_ELIMINATED"
    | "ALL_HUMANS_DISCONNECTED"
    | "TIMEOUT_STRUCTURE_DAMAGE"
    | "TIMEOUT_KILLS"
    | "TIMEOUT_DRAW";
  endedAt: number;
  matchDurationMs: number;
  isOvertime: boolean;
  statistics: {
    blueStructuresBreached: number;
    redStructuresBreached: number;
    blueDamageToRedStructures: number;
    redDamageToBlueStructures: number;
    blueKills: number;
    redKills: number;
    totalZombies: number;
    overtimeTriggered: boolean;
  };
}

export type ObjectiveEventType =
  | "STRUCTURE_BREACHED"
  | "STRUCTURE_DAMAGED"
  | "FLAG_RETURNED"
  | "FLAG_STOLEN"
  | "FLAG_DROPPED"
  | "FLAG_CAPTURED"
  | "OVERTIME_TRIGGERED"
  | "MATCH_CONCLUDED";

export interface MatchEventRecord {
  sequenceNumber: number;
  eventType: ObjectiveEventType;
  timestamp: number;
  actorPlayerId?: string;
  payload: Record<string, unknown>;
}

export const DEFAULT_MATCH_DURATION_MS = 20 * 60 * 1000; // 20 minutes (§11)
export const DEFAULT_OVERTIME_DURATION_MS = 75 * 1000; // 75 seconds (§11)

// ---------------------------------------------------------------------------
// Objective State Machine Class
// ---------------------------------------------------------------------------

export class FactionSurvivalObjectiveStateMachine {
  private sequenceNumber = 0;
  private isOvertimeActive = false;
  private isMatchFinished = false;
  private matchOutcome?: MatchOutcome;
  private matchStartTimestampMs: number;
  private readonly kills = { BLUE: 0, RED: 0 };

  public readonly structures: Map<string, CastleStructureState> = new Map();
  public readonly flags: Record<"BLUE" | "RED", FlagStateModel>;
  public readonly captureZones: Record<"BLUE" | "RED", CaptureZone>;

  constructor(
    public readonly roomId: string,
    matchStartTimestamp: number = Date.now(),
    public readonly matchDurationMs: number = DEFAULT_MATCH_DURATION_MS,
    public readonly overtimeDurationMs: number = DEFAULT_OVERTIME_DURATION_MS,
    initialCoords: {
      blueBase: { x: number; y: number };
      redBase: { x: number; y: number };
      captureRadius?: number;
    } = {
      blueBase: { x: 100, y: 300 },
      redBase: { x: 2900, y: 300 },
      captureRadius: 80,
    }
  ) {
    this.matchStartTimestampMs = matchStartTimestamp;
    const radius = initialCoords.captureRadius ?? 80;

    this.flags = {
      BLUE: {
        faction: "BLUE",
        state: "AT_BASE",
        carrierPlayerId: null,
        x: initialCoords.blueBase.x,
        y: initialCoords.blueBase.y,
        baseX: initialCoords.blueBase.x,
        baseY: initialCoords.blueBase.y,
      },
      RED: {
        faction: "RED",
        state: "AT_BASE",
        carrierPlayerId: null,
        x: initialCoords.redBase.x,
        y: initialCoords.redBase.y,
        baseX: initialCoords.redBase.x,
        baseY: initialCoords.redBase.y,
      },
    };

    this.captureZones = {
      BLUE: {
        x: initialCoords.blueBase.x,
        y: initialCoords.blueBase.y,
        radius,
      },
      RED: {
        x: initialCoords.redBase.x,
        y: initialCoords.redBase.y,
        radius,
      },
    };

    // Default Castle Structures (Blue & Red gates)
    this.addStructure({
      id: "blue_castle_gate",
      type: "GATE",
      faction: "BLUE",
      maxHp: 2000,
      currentHp: 2000,
      status: "INTACT",
    });
    this.addStructure({
      id: "red_castle_gate",
      type: "GATE",
      faction: "RED",
      maxHp: 2000,
      currentHp: 2000,
      status: "INTACT",
    });
  }

  public get matchStartTimestamp(): number {
    return this.matchStartTimestampMs;
  }

  public startMatch(nowMs: number): void {
    this.matchStartTimestampMs = nowMs;
  }

  public get nextSequenceNumber(): number {
    return ++this.sequenceNumber;
  }

  public get isFinished(): boolean {
    return this.isMatchFinished;
  }

  public get isOvertime(): boolean {
    return this.isOvertimeActive;
  }

  public get outcome(): MatchOutcome | undefined {
    return this.matchOutcome;
  }

  public addStructure(structure: CastleStructureState): void {
    this.structures.set(structure.id, { ...structure });
  }

  public recordKill(faction: "BLUE" | "RED"): void {
    this.kills[faction] += 1;
  }

  public get killScores(): Readonly<{ BLUE: number; RED: number }> {
    return this.kills;
  }

  // -------------------------------------------------------------------------
  // 1. Castle Defense & Breach Logic (§10)
  // -------------------------------------------------------------------------

  /**
   * Apply damage to a castle structure.
   * Decrements HP, updates discrete status (INTACT -> DAMAGED -> BREACHED).
   * Gate/wall destruction ALONE never wins (§2, §10).
   */
  public damageStructure(
    structureId: string,
    damage: number,
    nowMs: number,
    attackerPlayerId?: string
  ): {
    structure: CastleStructureState;
    breached: boolean;
    event?: MatchEventRecord;
  } {
    if (this.isMatchFinished) {
      throw new Error("Match is already finished");
    }

    const structure = this.structures.get(structureId);
    if (!structure) {
      throw new Error(`Structure ${structureId} not found`);
    }

    if (structure.status === "BREACHED") {
      return { structure: { ...structure }, breached: false };
    }

    structure.currentHp = Math.max(0, structure.currentHp - damage);

    let breached = false;
    let event: MatchEventRecord | undefined;

    if (structure.currentHp === 0) {
      structure.status = "BREACHED";
      breached = true;
      event = {
        sequenceNumber: this.nextSequenceNumber,
        eventType: "STRUCTURE_BREACHED",
        timestamp: nowMs,
        actorPlayerId: attackerPlayerId,
        payload: {
          structureId: structure.id,
          structureType: structure.type,
          ownerFaction: structure.faction,
        },
      };
    } else if (structure.currentHp < structure.maxHp) {
      structure.status = "DAMAGED";
      event = {
        sequenceNumber: this.nextSequenceNumber,
        eventType: "STRUCTURE_DAMAGED",
        timestamp: nowMs,
        actorPlayerId: attackerPlayerId,
        payload: {
          structureId: structure.id,
          currentHp: structure.currentHp,
          maxHp: structure.maxHp,
          damageDealt: damage,
        },
      };
    }

    return { structure: { ...structure }, breached, event };
  }

  /**
   * Repair a damaged structure.
   */
  public repairStructure(
    structureId: string,
    repairAmount: number,
    repairMultiplier = 1.0
  ): { structure: CastleStructureState; healedAmount: number } {
    if (this.isMatchFinished) {
      throw new Error("Match is already finished");
    }

    const structure = this.structures.get(structureId);
    if (!structure) {
      throw new Error(`Structure ${structureId} not found`);
    }

    const effectiveRepair = Math.round(repairAmount * repairMultiplier);
    const prevHp = structure.currentHp;
    structure.currentHp = Math.min(structure.maxHp, structure.currentHp + effectiveRepair);

    if (structure.currentHp === structure.maxHp) {
      structure.status = "INTACT";
    } else if (structure.currentHp > 0) {
      structure.status = "DAMAGED";
    }

    return {
      structure: { ...structure },
      healedAmount: structure.currentHp - prevHp,
    };
  }

  /**
   * The flag becomes accessible only after the defending castle's gate is breached (§10).
   */
  public canAccessFlag(flagFaction: "BLUE" | "RED"): boolean {
    const gateId = flagFaction === "BLUE" ? "blue_castle_gate" : "red_castle_gate";
    const gate = this.structures.get(gateId);
    if (!gate) {
      return true; // No gate configured -> accessible
    }
    return gate.status === "BREACHED";
  }

  // -------------------------------------------------------------------------
  // 2. Flag Pick up, Drop, Return (§10)
  // -------------------------------------------------------------------------

  /**
   * Pick up a flag.
   * - Zombie cannot pick up flag.
   * - Defender: can pick up own DROPPED flag to return it home immediately (§10).
   * - Attacker: can pick up enemy flag (AT_BASE or DROPPED) if defenses are breached.
   */
  public pickupFlag(
    player: { id: string; faction: FactionId; x: number; y: number },
    flagFaction: "BLUE" | "RED",
    nowMs: number
  ): { success: boolean; error?: string; event?: MatchEventRecord } {
    if (this.isMatchFinished) {
      return { success: false, error: "Match is already finished" };
    }

    if (player.faction === "ZOMBIE") {
      return { success: false, error: "Zombie faction cannot carry flags" };
    }

    const flag = this.flags[flagFaction];

    // Case A: Defender picking up own flag
    if (player.faction === flagFaction) {
      if (flag.state === "AT_BASE") {
        return { success: false, error: "Flag is already at home base" };
      }
      if (flag.state === "CARRIED") {
        return { success: false, error: "Flag is currently carried by enemy" };
      }
      if (flag.state === "DROPPED") {
        // Defender returns dropped flag to base!
        flag.state = "AT_BASE";
        flag.carrierPlayerId = null;
        flag.x = flag.baseX;
        flag.y = flag.baseY;

        const event: MatchEventRecord = {
          sequenceNumber: this.nextSequenceNumber,
          eventType: "FLAG_RETURNED",
          timestamp: nowMs,
          actorPlayerId: player.id,
          payload: {
            flagFaction,
            returnedByPlayerId: player.id,
          },
        };
        return { success: true, event };
      }
    }

    // Case B: Attacker picking up enemy flag
    if (!this.canAccessFlag(flagFaction)) {
      return {
        success: false,
        error: `Cannot steal flag: ${flagFaction} castle gate is not breached yet`,
      };
    }

    if (flag.state === "CARRIED") {
      return { success: false, error: "Flag is already being carried" };
    }

    flag.state = "CARRIED";
    flag.carrierPlayerId = player.id;
    flag.x = player.x;
    flag.y = player.y;

    const event: MatchEventRecord = {
      sequenceNumber: this.nextSequenceNumber,
      eventType: "FLAG_STOLEN",
      timestamp: nowMs,
      actorPlayerId: player.id,
      payload: {
        flagFaction,
        carrierPlayerId: player.id,
      },
    };

    return { success: true, event };
  }

  /**
   * Drop carried flag at last valid position when carrier is downed, killed or converted (§5, §10).
   */
  public dropFlag(
    flagFaction: "BLUE" | "RED",
    dropPos: { x: number; y: number },
    nowMs: number,
    carrierPlayerId?: string
  ): { success: boolean; event?: MatchEventRecord } {
    const flag = this.flags[flagFaction];
    if (flag.state !== "CARRIED") {
      return { success: false };
    }

    flag.state = "DROPPED";
    flag.carrierPlayerId = null;
    flag.x = dropPos.x;
    flag.y = dropPos.y;

    const event: MatchEventRecord = {
      sequenceNumber: this.nextSequenceNumber,
      eventType: "FLAG_DROPPED",
      timestamp: nowMs,
      actorPlayerId: carrierPlayerId,
      payload: {
        flagFaction,
        x: dropPos.x,
        y: dropPos.y,
      },
    };

    return { success: true, event };
  }

  /**
   * Updates carrier coordinates during game tick.
   */
  public updateCarrierPosition(
    carrierPlayerId: string,
    x: number,
    y: number
  ): void {
    for (const flag of Object.values(this.flags)) {
      if (flag.state === "CARRIED" && flag.carrierPlayerId === carrierPlayerId) {
        flag.x = x;
        flag.y = y;
      }
    }
  }

  // -------------------------------------------------------------------------
  // 3. Victory Evaluation (§2)
  // -------------------------------------------------------------------------

  /**
   * Check if carrier reached own home capture zone with the enemy flag.
   */
  public checkCaptureZone(
    player: { id: string; faction: "BLUE" | "RED"; x: number; y: number },
    nowMs: number
  ): {
    captured: boolean;
    outcome?: MatchOutcome;
    event?: MatchEventRecord;
  } {
    if (this.isMatchFinished) {
      return { captured: false, outcome: this.matchOutcome };
    }

    const enemyFaction = player.faction === "BLUE" ? "RED" : "BLUE";
    const enemyFlag = this.flags[enemyFaction];

    if (enemyFlag.state !== "CARRIED" || enemyFlag.carrierPlayerId !== player.id) {
      return { captured: false };
    }

    const homeZone = this.captureZones[player.faction];
    const dx = player.x - homeZone.x;
    const dy = player.y - homeZone.y;
    const dist = Math.hypot(dx, dy);

    if (dist <= homeZone.radius) {
      // Capture success!
      enemyFlag.state = "AT_BASE";
      enemyFlag.carrierPlayerId = null;
      enemyFlag.x = enemyFlag.baseX;
      enemyFlag.y = enemyFlag.baseY;

      this.isMatchFinished = true;
      const outcome: MatchOutcome = {
        winner: player.faction,
        reason: "FLAG_CAPTURED",
        endedAt: nowMs,
        matchDurationMs: nowMs - this.matchStartTimestamp,
        isOvertime: this.isOvertimeActive,
        statistics: this.gatherStatistics(),
      };
      this.matchOutcome = outcome;

      const event: MatchEventRecord = {
        sequenceNumber: this.nextSequenceNumber,
        eventType: "FLAG_CAPTURED",
        timestamp: nowMs,
        actorPlayerId: player.id,
        payload: {
          capturingFaction: player.faction,
          capturedFlagFaction: enemyFaction,
          winner: player.faction,
        },
      };

      return { captured: true, outcome, event };
    }

    return { captured: false };
  }

  /**
   * Zombie Victory Check: All human players converted to Zombie (§2).
   */
  public checkZombieConversionVictory(
    activeHumanCount: number,
    activeZombieCount: number,
    nowMs: number,
    reason: "ALL_HUMANS_CONVERTED" | "ALL_HUMANS_ELIMINATED" = "ALL_HUMANS_CONVERTED"
  ): {
    zombieWon: boolean;
    outcome?: MatchOutcome;
    event?: MatchEventRecord;
  } {
    if (this.isMatchFinished) {
      return { zombieWon: false, outcome: this.matchOutcome };
    }

    if (activeHumanCount === 0) {
      return {
        zombieWon: true,
        ...this.concludeZombieVictory(reason, nowMs),
      };
    }

    return { zombieWon: false };
  }

  public concludeZombieVictory(
    reason: "ALL_HUMANS_CONVERTED" | "ALL_HUMANS_ELIMINATED" | "ALL_HUMANS_DISCONNECTED",
    nowMs: number
  ): { outcome?: MatchOutcome; event?: MatchEventRecord } {
    if (this.isMatchFinished) return { outcome: this.matchOutcome };

    this.isMatchFinished = true;
    const outcome: MatchOutcome = {
      winner: "ZOMBIE",
      reason,
      endedAt: nowMs,
      matchDurationMs: nowMs - this.matchStartTimestamp,
      isOvertime: this.isOvertimeActive,
      statistics: this.gatherStatistics(),
    };
    this.matchOutcome = outcome;

    return {
      outcome,
      event: {
        sequenceNumber: this.nextSequenceNumber,
        eventType: "MATCH_CONCLUDED",
        timestamp: nowMs,
        payload: { winner: "ZOMBIE", reason },
      },
    };
  }

  /**
   * Match Timeout & Overtime Check (§2, §11).
   * - If time expired and a flag is CARRIED: activate 75s overtime.
   * - If overtime expired without a winner: end as DRAW.
   * - Never award automatic Zombie victory on timeout (§2).
   */
  public checkMatchTimeout(nowMs: number): {
    timedOut: boolean;
    overtimeTriggered: boolean;
    outcome?: MatchOutcome;
    event?: MatchEventRecord;
  } {
    if (this.isMatchFinished) {
      return {
        timedOut: false,
        overtimeTriggered: false,
        outcome: this.matchOutcome,
      };
    }

    const elapsed = nowMs - this.matchStartTimestamp;

    // Normal match time expired
    if (!this.isOvertimeActive && elapsed >= this.matchDurationMs) {
      const isAnyFlagCarried =
        this.flags.BLUE.state === "CARRIED" || this.flags.RED.state === "CARRIED";

      if (isAnyFlagCarried) {
        // Activate overtime (§2: 60-90s, default 75s)
        this.isOvertimeActive = true;
        const event: MatchEventRecord = {
          sequenceNumber: this.nextSequenceNumber,
          eventType: "OVERTIME_TRIGGERED",
          timestamp: nowMs,
          payload: {
            overtimeDurationMs: this.overtimeDurationMs,
          },
        };
        return { timedOut: false, overtimeTriggered: true, event };
      } else {
        return this.resolveTimeoutOutcome(nowMs);
      }
    }

    // Overtime expired
    if (
      this.isOvertimeActive &&
      elapsed >= this.matchDurationMs + this.overtimeDurationMs
    ) {
      return this.resolveTimeoutOutcome(nowMs);
    }

    return { timedOut: false, overtimeTriggered: false };
  }

  private resolveTimeoutOutcome(nowMs: number): {
    timedOut: boolean;
    overtimeTriggered: boolean;
    outcome: MatchOutcome;
    event: MatchEventRecord;
  } {
    this.isMatchFinished = true;
    const statistics = this.gatherStatistics();
    let winner: MatchOutcome["winner"] = "DRAW";
    let reason: MatchOutcome["reason"] = "TIMEOUT_DRAW";
    if (statistics.blueDamageToRedStructures !== statistics.redDamageToBlueStructures) {
      winner = statistics.blueDamageToRedStructures > statistics.redDamageToBlueStructures ? "BLUE" : "RED";
      reason = "TIMEOUT_STRUCTURE_DAMAGE";
    } else if (statistics.blueKills !== statistics.redKills) {
      winner = statistics.blueKills > statistics.redKills ? "BLUE" : "RED";
      reason = "TIMEOUT_KILLS";
    }

    const outcome: MatchOutcome = {
      winner,
      reason,
      endedAt: nowMs,
      matchDurationMs: nowMs - this.matchStartTimestamp,
      isOvertime: this.isOvertimeActive,
      statistics,
    };
    this.matchOutcome = outcome;

    const event: MatchEventRecord = {
      sequenceNumber: this.nextSequenceNumber,
      eventType: "MATCH_CONCLUDED",
      timestamp: nowMs,
      payload: {
        winner,
        reason,
      },
    };

    return {
      timedOut: true,
      overtimeTriggered: false,
      outcome,
      event,
    };
  }

  private gatherStatistics() {
    let blueBreached = 0;
    let redBreached = 0;
    let blueDamageToRedStructures = 0;
    let redDamageToBlueStructures = 0;
    for (const struct of this.structures.values()) {
      const damage = struct.maxHp - struct.currentHp;
      if (struct.faction === "RED") blueDamageToRedStructures += damage;
      if (struct.faction === "BLUE") redDamageToBlueStructures += damage;
      if (struct.status === "BREACHED") {
        if (struct.faction === "BLUE") blueBreached++;
        if (struct.faction === "RED") redBreached++;
      }
    }
    return {
      blueStructuresBreached: blueBreached,
      redStructuresBreached: redBreached,
      blueDamageToRedStructures,
      redDamageToBlueStructures,
      blueKills: this.kills.BLUE,
      redKills: this.kills.RED,
      totalZombies: 0,
      overtimeTriggered: this.isOvertimeActive,
    };
  }
}
