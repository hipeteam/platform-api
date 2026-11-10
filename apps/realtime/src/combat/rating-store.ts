import fs from "fs";
import path from "path";
import type { PvPMatchResult } from "./pvp-types.js";

export interface ServerRatingProfile {
  guestId: string;
  rating: number;
  wins: number;
  losses: number;
  streak: number;
}

const DEFAULT_RATING = 1000;

function sanitizeAccountId(value: string | undefined): string {
  return (value || "").trim().slice(0, 80);
}

function emptyProfile(guestId: string): ServerRatingProfile {
  return { guestId, rating: DEFAULT_RATING, wins: 0, losses: 0, streak: 0 };
}

/**
 * Match Elo lives here. Queue rating sent by the client is never read.
 * One process, optional JSON file. Multiple workers still need a shared store.
 */
export class RatingStore {
  private profiles = new Map<string, ServerRatingProfile>();
  private accountByPlayer = new Map<string, string>();
  private appliedMatches = new Set<string>();

  constructor(private filePath?: string) {
    this.load();
  }

  public bindAndGet(playerId: string, guestId?: string): ServerRatingProfile {
    const accountId = sanitizeAccountId(guestId) || playerId;
    this.accountByPlayer.set(playerId, accountId);
    return this.ensure(accountId);
  }

  public getByPlayer(playerId: string): ServerRatingProfile {
    const accountId = this.accountByPlayer.get(playerId) || playerId;
    return this.ensure(accountId);
  }

  public applyResult(result: PvPMatchResult): PvPMatchResult {
    if (!result.matchId || this.appliedMatches.has(result.matchId)) {
      return result;
    }
    this.appliedMatches.add(result.matchId);

    for (const change of result.ratingChanges) {
      const accountId = this.accountByPlayer.get(change.playerId) || change.playerId;
      const profile = this.ensure(accountId);
      profile.rating = Math.max(0, Math.trunc(change.newRating));
      if (result.status === "FINISHED") {
        if (result.winnerId === change.playerId) {
          profile.wins += 1;
          profile.streak = Math.max(1, profile.streak + 1);
        } else if (result.loserId === change.playerId) {
          profile.losses += 1;
          profile.streak = 0;
        }
      }
      change.guestId = accountId;
      change.wins = profile.wins;
      change.losses = profile.losses;
      change.streak = profile.streak;
      change.newRating = profile.rating;
    }

    this.save();
    return result;
  }

  private ensure(accountId: string): ServerRatingProfile {
    const existing = this.profiles.get(accountId);
    if (existing) return existing;
    const created = emptyProfile(accountId);
    this.profiles.set(accountId, created);
    return created;
  }

  private load(): void {
    if (!this.filePath || !fs.existsSync(this.filePath)) return;
    try {
      const parsed = JSON.parse(fs.readFileSync(this.filePath, "utf8")) as {
        profiles?: ServerRatingProfile[];
        appliedMatches?: string[];
      };
      for (const profile of parsed.profiles || []) {
        if (!profile?.guestId) continue;
        this.profiles.set(profile.guestId, {
          guestId: profile.guestId,
          rating: Math.max(0, Math.trunc(profile.rating || DEFAULT_RATING)),
          wins: Math.max(0, Math.trunc(profile.wins || 0)),
          losses: Math.max(0, Math.trunc(profile.losses || 0)),
          streak: Math.max(0, Math.trunc(profile.streak || 0)),
        });
      }
      for (const matchId of parsed.appliedMatches || []) {
        if (matchId) this.appliedMatches.add(matchId);
      }
    } catch {
      // A corrupt ledger must not block matchmaking; the process starts from defaults.
    }
  }

  private save(): void {
    if (!this.filePath) return;
    const payload = {
      profiles: Array.from(this.profiles.values()),
      appliedMatches: Array.from(this.appliedMatches).slice(-2000),
    };
    fs.mkdirSync(path.dirname(this.filePath), { recursive: true });
    const temporary = `${this.filePath}.tmp`;
    fs.writeFileSync(temporary, JSON.stringify(payload));
    fs.renameSync(temporary, this.filePath);
  }
}

function resolveStoreFile(): string | undefined {
  const configured = process.env.PVP_RATING_FILE;
  if (!configured || configured === "memory" || process.env.NODE_ENV === "test") {
    return undefined;
  }
  return configured;
}

export const defaultRatingStore = new RatingStore(resolveStoreFile());
