"""Faction Survival lobby and deterministic faction/class assignment."""

from __future__ import annotations

import secrets
import time
from dataclasses import dataclass
from typing import Callable, Literal

MIN_PLAYERS = 2
MAX_PLAYERS = 10
Faction = Literal["BLUE", "RED", "ZOMBIE"]
HumanClass = Literal["WARRIOR", "RANGER", "TANK"]
PreferredRole = Literal["BLUE", "RED", "VOLUNTEER_ZOMBIE", "AUTO"]
FactionPreference = Literal["BLUE", "RED", "ZOMBIE_VOLUNTEER", "RANDOM"]


def calculate_team_capacities(player_count: int) -> dict:
    if not MIN_PLAYERS <= player_count <= MAX_PLAYERS:
        raise ValueError(
            f"Player count must be between {MIN_PLAYERS} and {MAX_PLAYERS}, got {player_count}"
        )
    is_odd = player_count % 2 == 1
    return {
        "maxPerHumanTeam": (player_count - 1) // 2 if is_odd else player_count // 2,
        "initialZombies": int(is_odd),
    }


@dataclass
class LobbyPlayer:
    player_id: str
    preferred_faction: FactionPreference = "RANDOM"
    preferred_class: HumanClass = "WARRIOR"
    is_ready: bool = False
    joined_at: int = 0

    def public(self) -> dict:
        return {
            "playerId": self.player_id,
            "preferredFaction": self.preferred_faction,
            "preferredClass": self.preferred_class,
            "isReady": self.is_ready,
            "joinedAt": self.joined_at,
        }


def assign_match_roles(
    players: list[LobbyPlayer],
    rng: Callable[[], float] | None = None,
    recent_zombies: set[str] | None = None,
    now_ms: int | None = None,
) -> dict:
    """Mirror lobby-balancer.ts; RNG and time injection make this testable."""
    random_value = rng or (lambda: secrets.randbits(32) / 0x100000000)
    recent = recent_zombies or set()
    count = len(players)
    evidence = {
        "playerCount": count,
        "isOdd": count % 2 == 1,
        "zombieSelectionMethod": "NONE",
        "bluePlayerIds": [],
        "redPlayerIds": [],
        "timestamp": int(time.time() * 1000) if now_ms is None else now_ms,
    }
    if not MIN_PLAYERS <= count <= MAX_PLAYERS:
        return {
            "success": False,
            "error": f"Cannot assign roles: player count must be {MIN_PLAYERS}–{MAX_PLAYERS}, got {count}",
            "assignedRoles": {},
            "blueCount": 0,
            "redCount": 0,
            "zombieCount": 0,
            "evidence": evidence,
        }

    capacity = calculate_team_capacities(count)["maxPerHumanTeam"]
    remaining = list(players)
    roles: dict[str, dict] = {}
    zombie_id = None
    if count % 2:
        volunteers = [p for p in remaining if p.preferred_faction == "ZOMBIE_VOLUNTEER"]
        if volunteers:
            pool, method = volunteers, "VOLUNTEER"
        elif recent:
            pool = [p for p in remaining if p.player_id not in recent]
            method = "FAIRNESS_NON_RECENT" if pool else "RANDOM_ALL"
            if not pool:
                pool = remaining
        else:
            pool, method = remaining, "RANDOM_ALL"
        chosen = pool[min(int(random_value() * len(pool)), len(pool) - 1)]
        zombie_id = chosen.player_id
        roles[zombie_id] = {
            "playerId": zombie_id,
            "faction": "ZOMBIE",
            "isInitialZombie": True,
            "characterClass": "ZOMBIE_DEFAULT",
        }
        remaining.remove(chosen)
        evidence.update(
            selectedZombiePlayerId=zombie_id,
            zombieSelectionMethod=method,
        )

    blue: list[LobbyPlayer] = []
    red: list[LobbyPlayer] = []
    unassigned: list[LobbyPlayer] = []
    for player in remaining:
        if player.preferred_faction == "BLUE" and len(blue) < capacity:
            blue.append(player)
        elif player.preferred_faction == "RED" and len(red) < capacity:
            red.append(player)
        else:
            unassigned.append(player)

    for index in range(len(unassigned) - 1, 0, -1):
        other = min(int(random_value() * (index + 1)), index)
        unassigned[index], unassigned[other] = unassigned[other], unassigned[index]
    for player in unassigned:
        if len(blue) < capacity and len(red) < capacity:
            if len(blue) < len(red):
                blue.append(player)
            elif len(red) < len(blue):
                red.append(player)
            elif random_value() < 0.5:
                blue.append(player)
            else:
                red.append(player)
        elif len(blue) < capacity:
            blue.append(player)
        else:
            red.append(player)

    for faction, team in (("BLUE", blue), ("RED", red)):
        for player in team:
            roles[player.player_id] = {
                "playerId": player.player_id,
                "faction": faction,
                "isInitialZombie": False,
                "characterClass": player.preferred_class,
            }
    evidence["bluePlayerIds"] = [p.player_id for p in blue]
    evidence["redPlayerIds"] = [p.player_id for p in red]
    return {
        "success": True,
        "assignedRoles": roles,
        "blueCount": len(blue),
        "redCount": len(red),
        "zombieCount": int(zombie_id is not None),
        "evidence": evidence,
    }


class FactionSurvivalLobby:
    def __init__(self, room_id: str):
        self.room_id = room_id
        self.players: dict[str, LobbyPlayer] = {}
        self.is_locked = False
        self.assignment_outcome: dict | None = None

    @property
    def player_count(self) -> int:
        return len(self.players)

    def add_player(self, player: LobbyPlayer) -> None:
        if self.is_locked:
            raise ValueError("Cannot add player: lobby is locked")
        if player.player_id in self.players:
            raise ValueError(f"Player {player.player_id} is already in lobby")
        if len(self.players) >= MAX_PLAYERS:
            raise ValueError(f"Cannot add player: lobby is full (max {MAX_PLAYERS})")
        self.players[player.player_id] = player

    def remove_player(self, player_id: str) -> None:
        if self.is_locked:
            raise ValueError("Cannot remove player directly from locked lobby")
        self.players.pop(player_id, None)

    def set_ready(self, player_id: str, ready: bool) -> None:
        if self.is_locked:
            raise ValueError("Cannot change ready status: lobby is locked")
        if player_id not in self.players:
            raise ValueError(f"Player {player_id} not found in lobby")
        self.players[player_id].is_ready = ready

    def set_player_preference(
        self,
        player_id: str,
        *,
        preferred_faction: FactionPreference | None = None,
        preferred_class: HumanClass | None = None,
    ) -> None:
        if self.is_locked:
            raise ValueError("Cannot change preferences: lobby is locked")
        player = self.players.get(player_id)
        if player is None:
            raise ValueError(f"Player {player_id} not found in lobby")
        if preferred_faction is not None:
            player.preferred_faction = preferred_faction
        if preferred_class is not None:
            player.preferred_class = preferred_class

    def can_lock(self) -> tuple[bool, str | None]:
        if self.is_locked:
            return False, "Lobby is already locked"
        if self.player_count < MIN_PLAYERS:
            return False, f"Need at least {MIN_PLAYERS} players to start (currently {self.player_count})"
        for player in self.players.values():
            if not player.is_ready:
                return False, f"Player {player.player_id} is not ready"
        return True, None

    def can_start(self) -> tuple[bool, str | None]:
        """Gate to start a match: the room host must be ready and every member must be ready.

        Host is a member of the lobby, so ``all members ready`` implies ``host ready``.
        Kept as a named entry point so callers express intent ("start match") rather than
        "lock lobby".
        """
        return self.can_lock()

    def get_players(self) -> list[LobbyPlayer]:
        return list(self.players.values())

    def lock_and_assign(self, rng: Callable[[], float] | None = None, now_ms: int | None = None) -> dict:
        allowed, reason = self.can_lock()
        if not allowed:
            raise ValueError(reason)
        outcome = assign_match_roles(self.get_players(), rng=rng, now_ms=now_ms)
        if not outcome["success"]:
            raise ValueError(outcome["error"])
        self.is_locked = True
        self.assignment_outcome = outcome
        return outcome

    def unlock(self) -> None:
        self.is_locked = False
        self.assignment_outcome = None
