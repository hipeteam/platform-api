/**
 * Faction Survival Warfare — Lobby & Team Balancing Engine.
 *
 * Implements server-authoritative role and faction assignment per:
 * docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §9.
 */

import crypto from "node:crypto";
import type {
  AssignedPlayerRole,
  CharacterClassId,
  LobbyPlayer,
  PreferredFactionChoice,
  RoleAssignmentEvidence,
  RoleAssignmentOutcome,
  TeamCapacities,
} from "./types.js";

export const MIN_PLAYERS = 2;
export const MAX_PLAYERS = 10;

/** Default cryptographically secure pseudo-random float generator [0, 1). */
export function defaultCsprng(): number {
  return crypto.randomBytes(4).readUInt32LE(0) / 0x100000000;
}

/**
 * Calculate team capacities based on human player count (2 to 10).
 * Throws RangeError if count is out of bounds.
 */
export function calculateTeamCapacities(playerCount: number): TeamCapacities {
  if (playerCount < MIN_PLAYERS || playerCount > MAX_PLAYERS) {
    throw new RangeError(
      `Player count must be between ${MIN_PLAYERS} and ${MAX_PLAYERS}, got ${playerCount}`
    );
  }

  const isOdd = playerCount % 2 === 1;
  const initialZombies = isOdd ? 1 : 0;
  const maxPerHumanTeam = isOdd ? (playerCount - 1) / 2 : playerCount / 2;

  return { maxPerHumanTeam, initialZombies };
}

export interface RoleAssignmentOptions {
  rng?: () => number;
  recentZombies?: string[];
}

/**
 * Assign match roles server-authoritatively.
 *
 * Rules:
 * - Even player counts (2, 4, 6, 8, 10): 0 initial Zombie. Blue and Red capacity = N / 2.
 * - Odd player counts (3, 5, 7, 9): exactly 1 initial Zombie chosen server-side.
 *   - Priority 1: Pick randomly from players with preferredFaction == "ZOMBIE_VOLUNTEER".
 *   - Priority 2: If no volunteers and recentZombies provided, pick from players who were not recently Zombie.
 *   - Priority 3: Pick randomly from all joined players.
 * - Remaining players are assigned to Blue or Red (capacity = (N-1)/2 each).
 *   - Player preference honoured up to team capacity.
 *   - Overflow or unassigned players auto-balanced to fill vacancies.
 */
export function assignMatchRoles(
  players: LobbyPlayer[],
  options: RoleAssignmentOptions = {}
): RoleAssignmentOutcome {
  const rng = options.rng ?? defaultCsprng;
  const recentZombies = new Set(options.recentZombies ?? []);

  const count = players.length;
  if (count < MIN_PLAYERS || count > MAX_PLAYERS) {
    return {
      success: false,
      error: `Cannot assign roles: player count must be ${MIN_PLAYERS}–${MAX_PLAYERS}, got ${count}`,
      assignedRoles: {},
      blueCount: 0,
      redCount: 0,
      zombieCount: 0,
      evidence: {
        playerCount: count,
        isOdd: count % 2 === 1,
        zombieSelectionMethod: "NONE",
        bluePlayerIds: [],
        redPlayerIds: [],
        timestamp: Date.now(),
      },
    };
  }

  const capacities = calculateTeamCapacities(count);
  const isOdd = count % 2 === 1;

  const assignedRoles: Record<string, AssignedPlayerRole> = {};
  let selectedZombiePlayerId: string | undefined;
  let zombieSelectionMethod: RoleAssignmentEvidence["zombieSelectionMethod"] = "NONE";

  const remainingPlayers: LobbyPlayer[] = [...players];

  // -------------------------------------------------------------------------
  // 1. Odd count: Pick exactly 1 initial Zombie
  // -------------------------------------------------------------------------
  if (isOdd) {
    const volunteers = remainingPlayers.filter(
      (p) => p.preferredFaction === "ZOMBIE_VOLUNTEER"
    );

    let chosenZombie: LobbyPlayer;

    if (volunteers.length > 0) {
      const idx = Math.floor(rng() * volunteers.length);
      chosenZombie = volunteers[idx];
      zombieSelectionMethod = "VOLUNTEER";
    } else if (recentZombies.size > 0) {
      // Check fairness: non-recent zombies
      const nonRecent = remainingPlayers.filter((p) => !recentZombies.has(p.playerId));
      if (nonRecent.length > 0) {
        const idx = Math.floor(rng() * nonRecent.length);
        chosenZombie = nonRecent[idx];
        zombieSelectionMethod = "FAIRNESS_NON_RECENT";
      } else {
        const idx = Math.floor(rng() * remainingPlayers.length);
        chosenZombie = remainingPlayers[idx];
        zombieSelectionMethod = "RANDOM_ALL";
      }
    } else {
      const idx = Math.floor(rng() * remainingPlayers.length);
      chosenZombie = remainingPlayers[idx];
      zombieSelectionMethod = "RANDOM_ALL";
    }

    selectedZombiePlayerId = chosenZombie.playerId;
    assignedRoles[chosenZombie.playerId] = {
      playerId: chosenZombie.playerId,
      faction: "ZOMBIE",
      isInitialZombie: true,
      characterClass: "ZOMBIE_DEFAULT",
    };

    // Remove selected zombie from remaining humans
    const removeIdx = remainingPlayers.findIndex(
      (p) => p.playerId === chosenZombie.playerId
    );
    remainingPlayers.splice(removeIdx, 1);
  }

  // -------------------------------------------------------------------------
  // 2. Assign remaining players to Blue and Red up to capacity
  // -------------------------------------------------------------------------
  const maxPerTeam = capacities.maxPerHumanTeam;
  const blueTeam: LobbyPlayer[] = [];
  const redTeam: LobbyPlayer[] = [];
  const unassigned: LobbyPlayer[] = [];

  // Honour explicit preference where possible
  for (const player of remainingPlayers) {
    if (player.preferredFaction === "BLUE") {
      if (blueTeam.length < maxPerTeam) {
        blueTeam.push(player);
      } else {
        unassigned.push(player); // Blue is full, overflows to auto-balance
      }
    } else if (player.preferredFaction === "RED") {
      if (redTeam.length < maxPerTeam) {
        redTeam.push(player);
      } else {
        unassigned.push(player); // Red is full, overflows to auto-balance
      }
    } else {
      // RANDOM or ZOMBIE_VOLUNTEER (not selected as zombie)
      unassigned.push(player);
    }
  }

  // Deterministically shuffle unassigned players using provided rng
  for (let i = unassigned.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [unassigned[i], unassigned[j]] = [unassigned[j], unassigned[i]];
  }

  // Auto-balance into vacancies
  for (const player of unassigned) {
    if (blueTeam.length < maxPerTeam && redTeam.length < maxPerTeam) {
      // Both have space: pick the one with fewer, or randomly if tied
      if (blueTeam.length < redTeam.length) {
        blueTeam.push(player);
      } else if (redTeam.length < blueTeam.length) {
        redTeam.push(player);
      } else {
        if (rng() < 0.5) {
          blueTeam.push(player);
        } else {
          redTeam.push(player);
        }
      }
    } else if (blueTeam.length < maxPerTeam) {
      blueTeam.push(player);
    } else if (redTeam.length < maxPerTeam) {
      redTeam.push(player);
    } else {
      throw new Error("Logic error: human team capacities exceeded");
    }
  }

  // -------------------------------------------------------------------------
  // 3. Populate final assigned roles
  // -------------------------------------------------------------------------
  for (const player of blueTeam) {
    assignedRoles[player.playerId] = {
      playerId: player.playerId,
      faction: "BLUE",
      isInitialZombie: false,
      characterClass: player.preferredClass ?? "WARRIOR",
    };
  }

  for (const player of redTeam) {
    assignedRoles[player.playerId] = {
      playerId: player.playerId,
      faction: "RED",
      isInitialZombie: false,
      characterClass: player.preferredClass ?? "WARRIOR",
    };
  }

  return {
    success: true,
    assignedRoles,
    blueCount: blueTeam.length,
    redCount: redTeam.length,
    zombieCount: selectedZombiePlayerId ? 1 : 0,
    evidence: {
      playerCount: count,
      isOdd,
      zombieSelectionMethod,
      selectedZombiePlayerId,
      bluePlayerIds: blueTeam.map((p) => p.playerId),
      redPlayerIds: redTeam.map((p) => p.playerId),
      timestamp: Date.now(),
    },
  };
}

/**
 * FactionSurvivalLobby manages the lifecycle of a pre-match room.
 */
export class FactionSurvivalLobby {
  private players: Map<string, LobbyPlayer> = new Map();
  private locked = false;
  private lastAssignment?: RoleAssignmentOutcome;

  constructor(public readonly roomId: string) {}

  public get playerCount(): number {
    return this.players.size;
  }

  public get isLocked(): boolean {
    return this.locked;
  }

  public get assignmentOutcome(): RoleAssignmentOutcome | undefined {
    return this.lastAssignment;
  }

  public addPlayer(player: LobbyPlayer): void {
    if (this.locked) {
      throw new Error("Cannot add player: lobby is locked");
    }
    if (this.players.size >= MAX_PLAYERS) {
      throw new Error(`Cannot add player: lobby is full (max ${MAX_PLAYERS})`);
    }
    if (this.players.has(player.playerId)) {
      throw new Error(`Player ${player.playerId} is already in lobby`);
    }
    this.players.set(player.playerId, { ...player });
  }

  public removePlayer(playerId: string): void {
    if (this.locked) {
      throw new Error("Cannot remove player directly from locked lobby; unlock first");
    }
    this.players.delete(playerId);
  }

  public setPlayerPreference(
    playerId: string,
    prefs: { preferredFaction?: PreferredFactionChoice; preferredClass?: CharacterClassId }
  ): void {
    if (this.locked) {
      throw new Error("Cannot change preferences: lobby is locked");
    }
    const player = this.players.get(playerId);
    if (!player) {
      throw new Error(`Player ${playerId} not found in lobby`);
    }
    if (prefs.preferredFaction !== undefined) {
      player.preferredFaction = prefs.preferredFaction;
    }
    if (prefs.preferredClass !== undefined && prefs.preferredClass !== "ZOMBIE_DEFAULT") {
      player.preferredClass = prefs.preferredClass;
    }
  }

  public setPlayerReady(playerId: string, isReady: boolean): void {
    if (this.locked) {
      throw new Error("Cannot change ready status: lobby is locked");
    }
    const player = this.players.get(playerId);
    if (!player) {
      throw new Error(`Player ${playerId} not found in lobby`);
    }
    player.isReady = isReady;
  }

  public canLock(): { ok: boolean; reason?: string } {
    if (this.locked) {
      return { ok: false, reason: "Lobby is already locked" };
    }
    if (this.players.size < MIN_PLAYERS) {
      return {
        ok: false,
        reason: `Need at least ${MIN_PLAYERS} players to start (currently ${this.players.size})`,
      };
    }
    for (const player of this.players.values()) {
      if (!player.isReady) {
        return { ok: false, reason: `Player ${player.playerId} is not ready` };
      }
    }
    return { ok: true };
  }

  public lockAndAssign(options: RoleAssignmentOptions = {}): RoleAssignmentOutcome {
    const lockCheck = this.canLock();
    if (!lockCheck.ok) {
      throw new Error(lockCheck.reason ?? "Cannot lock lobby");
    }

    const playerList = Array.from(this.players.values());
    const outcome = assignMatchRoles(playerList, options);
    if (!outcome.success) {
      throw new Error(outcome.error ?? "Failed to assign roles");
    }

    this.locked = true;
    this.lastAssignment = outcome;
    return outcome;
  }

  public unlock(): void {
    this.locked = false;
    this.lastAssignment = undefined;
  }

  public getPlayers(): LobbyPlayer[] {
    return Array.from(this.players.values()).map((p) => ({ ...p }));
  }
}
