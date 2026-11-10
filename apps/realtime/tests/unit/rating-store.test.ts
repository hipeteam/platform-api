import fs from "fs";
import os from "os";
import path from "path";
import { afterEach, describe, expect, it } from "vitest";
import { RatingStore } from "../../src/combat/rating-store.js";
import type { PvPMatchResult } from "../../src/combat/pvp-types.js";

const tempFiles: string[] = [];

function result(overrides: Partial<PvPMatchResult> = {}): PvPMatchResult {
  return {
    matchId: "match-1",
    roomId: "room-1",
    status: "FINISHED",
    winnerId: "session-a",
    loserId: "session-b",
    turnsTotal: 4,
    ratingChanges: [
      { playerId: "session-a", previousRating: 1000, newRating: 1016, delta: 16 },
      { playerId: "session-b", previousRating: 1000, newRating: 984, delta: -16 },
    ],
    rewards: [],
    settledAt: new Date().toISOString(),
    ...overrides,
  };
}

afterEach(() => {
  for (const file of tempFiles.splice(0)) {
    fs.rmSync(file, { force: true });
  }
});

describe("RatingStore", () => {
  it("ignores a client rating and keeps the server profile for the guest", () => {
    const store = new RatingStore();
    store.bindAndGet("session-a", "guest-a");
    const again = store.bindAndGet("session-a-next", "guest-a");
    expect(again.rating).toBe(1000);
    expect(again.guestId).toBe("guest-a");
  });

  it("applies a finished match once and records win, loss, and streak", () => {
    const store = new RatingStore();
    store.bindAndGet("session-a", "guest-a");
    store.bindAndGet("session-b", "guest-b");

    const first = store.applyResult(result());
    store.applyResult(result());

    expect(first.ratingChanges[0]).toMatchObject({
      guestId: "guest-a",
      newRating: 1016,
      wins: 1,
      losses: 0,
      streak: 1,
    });
    expect(store.getByPlayer("session-a")).toMatchObject({ rating: 1016, wins: 1, streak: 1 });
    expect(store.bindAndGet("other-tab", "guest-b")).toMatchObject({ rating: 984, losses: 1, streak: 0 });
  });

  it("does not change win or loss totals when a match is annulled", () => {
    const store = new RatingStore();
    store.bindAndGet("session-a", "guest-a");
    store.applyResult(result({
      matchId: "annul-1",
      status: "ANNULLED",
      winnerId: undefined,
      loserId: undefined,
      ratingChanges: [
        { playerId: "session-a", previousRating: 1000, newRating: 1000, delta: 0 },
      ],
    }));
    expect(store.getByPlayer("session-a")).toMatchObject({ rating: 1000, wins: 0, losses: 0 });
  });

  it("reloads the same profile from disk", () => {
    const file = path.join(os.tmpdir(), `pvp-ratings-${Date.now()}.json`);
    tempFiles.push(file);
    const store = new RatingStore(file);
    store.bindAndGet("session-a", "guest-a");
    store.applyResult(result());

    const reloaded = new RatingStore(file);
    expect(reloaded.bindAndGet("fresh-session", "guest-a")).toMatchObject({
      rating: 1016,
      wins: 1,
      streak: 1,
    });
    reloaded.applyResult(result());
    expect(reloaded.bindAndGet("fresh-session", "guest-a").wins).toBe(1);
  });
});
