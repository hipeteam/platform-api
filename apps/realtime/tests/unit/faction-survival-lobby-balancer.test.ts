import { describe, expect, it } from "vitest";
import {
  assignMatchRoles,
  calculateTeamCapacities,
  FactionSurvivalLobby,
  MAX_PLAYERS,
  MIN_PLAYERS,
} from "../../src/rooms/faction-survival/lobby-balancer.js";
import type { LobbyPlayer } from "../../src/rooms/faction-survival/types.js";

function makePlayer(id: string, overrides: Partial<LobbyPlayer> = {}): LobbyPlayer {
  return {
    playerId: id,
    preferredFaction: "RANDOM",
    preferredClass: "WARRIOR",
    isReady: true,
    joinedAt: Date.now(),
    ...overrides,
  };
}

describe("Faction Survival — Lobby Balancer & Role Assignment", () => {
  describe("calculateTeamCapacities", () => {
    it("throws RangeError for invalid player counts", () => {
      expect(() => calculateTeamCapacities(1)).toThrow(RangeError);
      expect(() => calculateTeamCapacities(0)).toThrow(RangeError);
      expect(() => calculateTeamCapacities(11)).toThrow(RangeError);
    });

    it("calculates exact capacities for sizes 2 to 10 per GAMEPLAY_RULES.md §9", () => {
      expect(calculateTeamCapacities(2)).toEqual({ maxPerHumanTeam: 1, initialZombies: 0 });
      expect(calculateTeamCapacities(3)).toEqual({ maxPerHumanTeam: 1, initialZombies: 1 });
      expect(calculateTeamCapacities(4)).toEqual({ maxPerHumanTeam: 2, initialZombies: 0 });
      expect(calculateTeamCapacities(5)).toEqual({ maxPerHumanTeam: 2, initialZombies: 1 });
      expect(calculateTeamCapacities(6)).toEqual({ maxPerHumanTeam: 3, initialZombies: 0 });
      expect(calculateTeamCapacities(7)).toEqual({ maxPerHumanTeam: 3, initialZombies: 1 });
      expect(calculateTeamCapacities(8)).toEqual({ maxPerHumanTeam: 4, initialZombies: 0 });
      expect(calculateTeamCapacities(9)).toEqual({ maxPerHumanTeam: 4, initialZombies: 1 });
      expect(calculateTeamCapacities(10)).toEqual({ maxPerHumanTeam: 5, initialZombies: 0 });
    });
  });

  describe("assignMatchRoles — Even Player Counts (2 and 4)", () => {
    it("assigns 1 Blue and 1 Red for 2 players with 0 initial Zombie", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p1", { preferredFaction: "BLUE" }),
        makePlayer("p2", { preferredFaction: "RED" }),
      ];

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.blueCount).toBe(1);
      expect(outcome.redCount).toBe(1);
      expect(outcome.zombieCount).toBe(0);
      expect(outcome.assignedRoles["p1"].faction).toBe("BLUE");
      expect(outcome.assignedRoles["p2"].faction).toBe("RED");
      expect(outcome.assignedRoles["p1"].isInitialZombie).toBe(false);
      expect(outcome.assignedRoles["p2"].isInitialZombie).toBe(false);
    });

    it("auto-balances 4 players when 3 players choose the same faction", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p1", { preferredFaction: "BLUE" }),
        makePlayer("p2", { preferredFaction: "BLUE" }),
        makePlayer("p3", { preferredFaction: "BLUE" }), // Overflows capacity (max 2)
        makePlayer("p4", { preferredFaction: "RED" }),
      ];

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.blueCount).toBe(2);
      expect(outcome.redCount).toBe(2);
      expect(outcome.zombieCount).toBe(0);

      // p4 must be RED, exactly 2 must be BLUE, exactly 2 must be RED
      const roles = Object.values(outcome.assignedRoles);
      const bluePlayers = roles.filter((r) => r.faction === "BLUE");
      const redPlayers = roles.filter((r) => r.faction === "RED");
      expect(bluePlayers).toHaveLength(2);
      expect(redPlayers).toHaveLength(2);
    });
  });

  describe("assignMatchRoles — Odd Player Counts (3 and 5)", () => {
    it("assigns Zombie role to voluntary candidate first", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p1", { preferredFaction: "BLUE" }),
        makePlayer("p2", { preferredFaction: "ZOMBIE_VOLUNTEER" }),
        makePlayer("p3", { preferredFaction: "RED" }),
      ];

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.zombieCount).toBe(1);
      expect(outcome.blueCount).toBe(1);
      expect(outcome.redCount).toBe(1);

      expect(outcome.assignedRoles["p2"].faction).toBe("ZOMBIE");
      expect(outcome.assignedRoles["p2"].isInitialZombie).toBe(true);
      expect(outcome.assignedRoles["p2"].characterClass).toBe("ZOMBIE_DEFAULT");
      expect(outcome.evidence.zombieSelectionMethod).toBe("VOLUNTEER");
    });

    it("selects Zombie randomly when nobody volunteers (3 players)", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p1", { preferredFaction: "BLUE" }),
        makePlayer("p2", { preferredFaction: "RED" }),
        makePlayer("p3", { preferredFaction: "RANDOM" }),
      ];

      // Use a fixed RNG that picks index 0 (p1)
      const outcome = assignMatchRoles(players, { rng: () => 0.0 });
      expect(outcome.success).toBe(true);
      expect(outcome.zombieCount).toBe(1);
      expect(outcome.assignedRoles["p1"].faction).toBe("ZOMBIE");
      expect(outcome.assignedRoles["p1"].isInitialZombie).toBe(true);
      expect(outcome.blueCount).toBe(1);
      expect(outcome.redCount).toBe(1);
      expect(outcome.evidence.zombieSelectionMethod).toBe("RANDOM_ALL");
    });

    it("applies fairness safeguard to avoid recent Zombie players in consecutive matches", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p_recent", { preferredFaction: "RANDOM" }),
        makePlayer("p_fresh1", { preferredFaction: "RANDOM" }),
        makePlayer("p_fresh2", { preferredFaction: "RANDOM" }),
      ];

      // p_recent was recent zombie. The algorithm should pick from p_fresh1 or p_fresh2
      const outcome = assignMatchRoles(players, {
        recentZombies: ["p_recent"],
        rng: () => 0.0,
      });

      expect(outcome.success).toBe(true);
      expect(outcome.evidence.zombieSelectionMethod).toBe("FAIRNESS_NON_RECENT");
      expect(outcome.evidence.selectedZombiePlayerId).not.toBe("p_recent");
      expect(outcome.assignedRoles["p_recent"].faction).not.toBe("ZOMBIE");
    });

    it("handles 5 players: 1 Zombie, 2 Blue, 2 Red", () => {
      const players: LobbyPlayer[] = [
        makePlayer("p1", { preferredFaction: "BLUE", preferredClass: "WARRIOR" }),
        makePlayer("p2", { preferredFaction: "BLUE", preferredClass: "TANK" }),
        makePlayer("p3", { preferredFaction: "RED", preferredClass: "RANGER" }),
        makePlayer("p4", { preferredFaction: "RED", preferredClass: "WARRIOR" }),
        makePlayer("p5", { preferredFaction: "ZOMBIE_VOLUNTEER" }),
      ];

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.zombieCount).toBe(1);
      expect(outcome.blueCount).toBe(2);
      expect(outcome.redCount).toBe(2);

      expect(outcome.assignedRoles["p5"].faction).toBe("ZOMBIE");
      expect(outcome.assignedRoles["p1"].characterClass).toBe("WARRIOR");
      expect(outcome.assignedRoles["p2"].characterClass).toBe("TANK");
      expect(outcome.assignedRoles["p3"].characterClass).toBe("RANGER");
    });

    it("handles 10 players: 0 Zombie, 5 Blue, 5 Red with auto-balancing", () => {
      const players: LobbyPlayer[] = [];
      // 8 players want BLUE, 2 want RED
      for (let i = 1; i <= 8; i++) {
        players.push(makePlayer(`p${i}`, { preferredFaction: "BLUE" }));
      }
      for (let i = 9; i <= 10; i++) {
        players.push(makePlayer(`p${i}`, { preferredFaction: "RED" }));
      }

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.zombieCount).toBe(0);
      expect(outcome.blueCount).toBe(5);
      expect(outcome.redCount).toBe(5);
    });

    it("handles 9 players: 1 Zombie, 4 Blue, 4 Red", () => {
      const players: LobbyPlayer[] = [];
      for (let i = 1; i <= 8; i++) {
        players.push(makePlayer(`p${i}`, { preferredFaction: "RANDOM" }));
      }
      players.push(makePlayer("p_vol", { preferredFaction: "ZOMBIE_VOLUNTEER" }));

      const outcome = assignMatchRoles(players);
      expect(outcome.success).toBe(true);
      expect(outcome.zombieCount).toBe(1);
      expect(outcome.blueCount).toBe(4);
      expect(outcome.redCount).toBe(4);
      expect(outcome.assignedRoles["p_vol"].faction).toBe("ZOMBIE");
    });
  });

  describe("FactionSurvivalLobby State Manager", () => {
    it("manages players, ready states, locking, and assignment lifecycle", () => {
      const lobby = new FactionSurvivalLobby("room_test_101");
      expect(lobby.playerCount).toBe(0);
      expect(lobby.isLocked).toBe(false);

      // Add player 1
      lobby.addPlayer(makePlayer("p1", { isReady: false }));
      expect(lobby.playerCount).toBe(1);

      // Cannot lock with 1 player
      expect(lobby.canLock().ok).toBe(false);
      expect(lobby.canLock().reason).toContain(`Need at least ${MIN_PLAYERS}`);

      // Add player 2
      lobby.addPlayer(makePlayer("p2", { isReady: false }));
      expect(lobby.playerCount).toBe(2);

      // Cannot lock if players not ready
      expect(lobby.canLock().ok).toBe(false);
      expect(lobby.canLock().reason).toContain("not ready");

      // Set players ready
      lobby.setPlayerReady("p1", true);
      lobby.setPlayerReady("p2", true);
      expect(lobby.canLock().ok).toBe(true);

      // Lock and assign
      const outcome = lobby.lockAndAssign();
      expect(outcome.success).toBe(true);
      expect(lobby.isLocked).toBe(true);
      expect(lobby.assignmentOutcome).toBeDefined();

      // Cannot modify while locked
      expect(() => lobby.addPlayer(makePlayer("p3"))).toThrow("lobby is locked");
      expect(() => lobby.removePlayer("p1")).toThrow("unlock first");
      expect(() => lobby.setPlayerReady("p1", false)).toThrow("lobby is locked");

      // Unlock allows changes again
      lobby.unlock();
      expect(lobby.isLocked).toBe(false);
      expect(lobby.assignmentOutcome).toBeUndefined();

      // Remove player
      lobby.removePlayer("p2");
      expect(lobby.playerCount).toBe(1);
      expect(lobby.canLock().ok).toBe(false);
    });

    it("rejects more than MAX_PLAYERS (10)", () => {
      const lobby = new FactionSurvivalLobby("room_max_test");
      for (let i = 1; i <= MAX_PLAYERS; i++) {
        lobby.addPlayer(makePlayer(`p${i}`));
      }
      expect(lobby.playerCount).toBe(10);
      expect(() => lobby.addPlayer(makePlayer("p11"))).toThrow("lobby is full");
    });
  });
});
