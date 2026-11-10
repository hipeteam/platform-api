/**
 * Faction Survival Warfare — Domain & Lobby types.
 * Aligned with docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §9.
 */

export type FactionId = "BLUE" | "RED" | "ZOMBIE";

export type HumanClassId = "WARRIOR" | "RANGER" | "TANK";

export type CharacterClassId = HumanClassId | "ZOMBIE_DEFAULT";

export type PreferredFactionChoice = "BLUE" | "RED" | "ZOMBIE_VOLUNTEER" | "RANDOM";

export interface LobbyPlayer {
  playerId: string;
  preferredFaction?: PreferredFactionChoice;
  preferredClass?: HumanClassId;
  isReady: boolean;
  joinedAt: number;
}

export interface TeamCapacities {
  maxPerHumanTeam: number;
  initialZombies: number;
}

export interface AssignedPlayerRole {
  playerId: string;
  faction: FactionId;
  isInitialZombie: boolean;
  characterClass: CharacterClassId;
}

export interface RoleAssignmentEvidence {
  playerCount: number;
  isOdd: boolean;
  zombieSelectionMethod: "VOLUNTEER" | "FAIRNESS_NON_RECENT" | "RANDOM_ALL" | "NONE";
  selectedZombiePlayerId?: string;
  bluePlayerIds: string[];
  redPlayerIds: string[];
  timestamp: number;
}

export interface RoleAssignmentOutcome {
  success: boolean;
  error?: string;
  assignedRoles: Record<string, AssignedPlayerRole>;
  blueCount: number;
  redCount: number;
  zombieCount: number;
  evidence: RoleAssignmentEvidence;
}
