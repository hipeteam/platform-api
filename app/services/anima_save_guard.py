"""Reject account snapshots that exceed one legal play action."""

from __future__ import annotations

import re
from typing import Any

SPECIES_ID = re.compile(r"^[a-z][a-z0-9_]{0,40}$")
CURRENT_SEASON = "newbie-2026-11-07-r2"
MAX_BEASTS = 120
MAX_LEVEL = 65
MAX_STARS = 5
MAX_PITY = 90
MAX_STAGE = 63
MAX_GEMS = 20_000
MAX_GOLD = 2_000_000
MAX_SHARDS = 100_000
MAX_FOOD = 50_000
MAX_STAMINA = 100
GEM_GAIN = 180
GOLD_GAIN = 15_000
SHARD_GAIN = 800
FOOD_GAIN = 80
NEW_BEASTS = 10
LEVEL_GAIN = 20


def _whole(value: Any, label: str, low: int, high: int) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        raise ValueError(f"{label} không hợp lệ.")
    if value < low or value > high:
        raise ValueError(f"{label} vượt mức cho phép.")
    return value


def _optional(source: dict[str, Any], key: str, low: int, high: int) -> int | None:
    if key not in source or source[key] is None:
        return None
    return _whole(source[key], key, low, high)


def _beast_key(beast: dict[str, Any], index: int) -> str:
    instance_id = beast.get("instanceId")
    if isinstance(instance_id, str) and instance_id:
        return instance_id
    return f"#{index}"


def guard_snapshot(snapshot: dict[str, Any], previous: dict[str, Any] | None = None) -> None:
    if not isinstance(snapshot, dict):
        raise ValueError("Bản lưu không hợp lệ.")
    season = snapshot.get("season")
    if season is not None and season != CURRENT_SEASON:
        raise ValueError("Mùa lưu không hợp lệ.")

    beasts = snapshot.get("beasts", [])
    if not isinstance(beasts, list) or len(beasts) > MAX_BEASTS:
        raise ValueError("Danh sách thú không hợp lệ.")
    current: dict[str, dict[str, Any]] = {}
    for index, beast in enumerate(beasts):
        if not isinstance(beast, dict):
            raise ValueError("Thú không hợp lệ.")
        species_id = beast.get("speciesId")
        if not isinstance(species_id, str) or SPECIES_ID.fullmatch(species_id) is None:
            raise ValueError("Loài thú không hợp lệ.")
        _optional(beast, "level", 1, MAX_LEVEL)
        _optional(beast, "stars", 1, MAX_STARS)
        current[_beast_key(beast, index)] = beast

    resources = snapshot.get("resources")
    if resources is not None:
        if not isinstance(resources, dict):
            raise ValueError("Tài nguyên không hợp lệ.")
        _optional(resources, "gems", 0, MAX_GEMS)
        _optional(resources, "gold", 0, MAX_GOLD)
        _optional(resources, "shards", 0, MAX_SHARDS)
        _optional(resources, "foodBait", 0, MAX_FOOD)
        _optional(resources, "stamina", 0, MAX_STAMINA)
        _optional(resources, "maxStamina", 1, MAX_STAMINA)

    _optional(snapshot, "pity", 0, MAX_PITY)
    _optional(snapshot, "stageProgress", 0, MAX_STAGE)
    cleared = snapshot.get("clearedStages")
    if cleared is not None:
        if not isinstance(cleared, list) or len(cleared) > MAX_STAGE + 1:
            raise ValueError("Ải đã qua không hợp lệ.")
        seen: set[int] = set()
        for stage in cleared:
            number = _whole(stage, "ải", 0, MAX_STAGE)
            if number in seen:
                raise ValueError("Ải đã qua bị lặp.")
            seen.add(number)

    if not isinstance(previous, dict):
        return
    _guard_delta(snapshot, previous, current)


def _gain(current: dict[str, Any], previous: dict[str, Any], key: str, limit: int) -> None:
    if key not in current or key not in previous:
        return
    if current[key] is None or previous[key] is None:
        return
    now = _whole(current[key], key, 0, 10**12)
    before = _whole(previous[key], key, 0, 10**12)
    if now - before > limit:
        raise ValueError(f"{key} tăng quá một lần chơi.")


def _guard_delta(snapshot: dict[str, Any], previous: dict[str, Any], current: dict[str, dict[str, Any]]) -> None:
    resources = snapshot.get("resources")
    previous_resources = previous.get("resources")
    if isinstance(resources, dict) and isinstance(previous_resources, dict):
        _gain(resources, previous_resources, "gems", GEM_GAIN)
        _gain(resources, previous_resources, "gold", GOLD_GAIN)
        _gain(resources, previous_resources, "shards", SHARD_GAIN)
        _gain(resources, previous_resources, "foodBait", FOOD_GAIN)

    previous_beasts = previous.get("beasts")
    known: dict[str, dict[str, Any]] = {}
    if isinstance(previous_beasts, list):
        for index, beast in enumerate(previous_beasts):
            if isinstance(beast, dict):
                known[_beast_key(beast, index)] = beast
    added = 0
    for key, beast in current.items():
        prior = known.get(key)
        level = beast.get("level")
        stars = beast.get("stars")
        if prior is None:
            added += 1
            if isinstance(level, int) and level > 1:
                raise ValueError("Thú mới không đúng cấp.")
            if isinstance(stars, int) and stars > 1:
                raise ValueError("Thú mới không đúng sao.")
            continue
        if isinstance(level, int) and isinstance(prior.get("level"), int) and level - prior["level"] > LEVEL_GAIN:
            raise ValueError("Cấp thú tăng quá một lần chơi.")
        if isinstance(stars, int) and isinstance(prior.get("stars"), int) and stars - prior["stars"] > 1:
            raise ValueError("Sao thú tăng quá một lần chơi.")
    if added > NEW_BEASTS:
        raise ValueError("Nhận quá nhiều thú trong một lần.")

    if isinstance(snapshot.get("pity"), int) and isinstance(previous.get("pity"), int):
        if snapshot["pity"] - previous["pity"] > NEW_BEASTS:
            raise ValueError("Mốc triệu hồi tăng quá một lần quay.")
    if isinstance(snapshot.get("stageProgress"), int) and isinstance(previous.get("stageProgress"), int):
        if snapshot["stageProgress"] - previous["stageProgress"] > 1:
            raise ValueError("Ải tăng quá một lần chơi.")
    if isinstance(snapshot.get("clearedStages"), list) and isinstance(previous.get("clearedStages"), list):
        grown = len(snapshot["clearedStages"]) - len(previous["clearedStages"])
        if grown > 1:
            raise ValueError("Vượt quá một ải trong một lần.")
