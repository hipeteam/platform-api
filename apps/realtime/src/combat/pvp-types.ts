import type { CombatPetState } from "./types.js";

export interface PvPTurnAction {
  turnId: number;
  actionId: string;
  playerId: string;
  petInstanceId: string;
  skillId: string;
  targetId: string;
  timestamp: string;
  isDefaultTimeoutAction?: boolean;
}

export interface PvPRatingChange {
  playerId: string;
  guestId?: string;
  previousRating: number;
  newRating: number;
  delta: number;
  wins?: number;
  losses?: number;
  streak?: number;
}

export interface PvPMatchResult {
  matchId: string;
  roomId: string;
  status: "FINISHED" | "ANNULLED" | "DRAW";
  winnerId?: string;
  loserId?: string;
  turnsTotal: number;
  ratingChanges: PvPRatingChange[];
  rewards: {
    playerId: string;
    gold: number;
    exp: number;
  }[];
  annulmentReason?: string;
  settledAt: string;
}

export interface PvPMatchState {
  roomId: string;
  player1Id: string;
  player2Id: string;
  player1Pet: CombatPetState;
  player2Pet: CombatPetState;
  currentTurn: number;
  turnDeadline: string; // ISO timestamp when current turn window closes
  turnActions: Map<string, PvPTurnAction>; // playerId -> action
  isFinished: boolean;
  result?: PvPMatchResult;
}
