"""Match-scoped player resources and consumable tool slots."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Literal

from .lobby import Faction

ResourceType = Literal["GOLD", "MATERIAL", "XP", "RARE_CORE", "CURE_SUPPLIES", "BIOMASS"]
ToolId = Literal[
    "REPAIR_KIT", "TRAP_KIT", "HEALING_POTION", "ANTIDOTE", "SIEGE_BOMB", "BARRICADE_KIT",
]
MAX_EQUIPMENT_SLOTS = 5

RESOURCE_KEY_MAP = {
    "GOLD": "gold",
    "MATERIAL": "material",
    "XP": "xp",
    "RARE_CORE": "rareCore",
    "CURE_SUPPLIES": "cureSupplies",
    "BIOMASS": "biomass",
}

TOOL_DEFINITIONS = {
    "REPAIR_KIT": {
        "name": "Repair Kit", "allowedFactions": ("BLUE", "RED"), "maxStack": 3,
        "cooldownMs": 8000, "craftCost": {"material": 50},
    },
    "TRAP_KIT": {
        "name": "Trap Kit", "allowedFactions": ("BLUE", "RED"), "maxStack": 3,
        "cooldownMs": 12000, "craftCost": {"material": 30, "gold": 20},
    },
    "HEALING_POTION": {
        "name": "Healing Potion", "allowedFactions": ("BLUE", "RED"), "maxStack": 5,
        "cooldownMs": 15000, "craftCost": {"gold": 50},
    },
    "ANTIDOTE": {
        "name": "Antidote", "allowedFactions": ("BLUE", "RED"), "maxStack": 3,
        "cooldownMs": 10000, "craftCost": {"cureSupplies": 1, "gold": 25},
    },
    "SIEGE_BOMB": {
        "name": "Siege Bomb", "allowedFactions": ("BLUE", "RED"), "maxStack": 2,
        "cooldownMs": 25000, "craftCost": {"material": 100, "rareCore": 1},
    },
    "BARRICADE_KIT": {
        "name": "Barricade Kit", "allowedFactions": ("BLUE", "RED"), "maxStack": 2,
        "cooldownMs": 20000, "craftCost": {"material": 80},
    },
}


@dataclass
class MatchResources:
    gold: int = 0
    material: int = 0
    xp: int = 0
    rareCore: int = 0
    cureSupplies: int = 0
    biomass: int = 0


@dataclass
class PlayerInventoryState:
    player_id: str
    faction: Faction
    resources: MatchResources = field(default_factory=MatchResources)
    tool_slots: list[str | None] = field(default_factory=lambda: [None] * MAX_EQUIPMENT_SLOTS)
    tool_quantities: list[int] = field(default_factory=lambda: [0] * MAX_EQUIPMENT_SLOTS)
    tool_last_used: list[int] = field(default_factory=lambda: [0] * MAX_EQUIPMENT_SLOTS)

    def public(self) -> dict:
        return {
            "playerId": self.player_id,
            "faction": self.faction,
            "resources": vars(self.resources).copy(),
            "toolSlots": list(self.tool_slots),
            "toolQuantities": list(self.tool_quantities),
            "toolLastUsed": list(self.tool_last_used),
        }


class MatchInventoryManager:
    def __init__(self) -> None:
        self._inventories: dict[str, PlayerInventoryState] = {}

    def register_player(self, player_id: str, faction: Faction) -> PlayerInventoryState:
        inventory = PlayerInventoryState(player_id=player_id, faction=faction)
        self._inventories[player_id] = inventory
        return inventory

    def get_player_state(self, player_id: str) -> PlayerInventoryState | None:
        return self._inventories.get(player_id)

    def remove_player(self, player_id: str) -> None:
        self._inventories.pop(player_id, None)

    def add_resource(self, player_id: str, resource: ResourceType, amount: int) -> MatchResources:
        inventory = self._get_inventory(player_id)
        if resource not in RESOURCE_KEY_MAP:
            raise ValueError(f"Unknown resource: {resource}")
        key = RESOURCE_KEY_MAP[resource]
        setattr(inventory.resources, key, max(0, getattr(inventory.resources, key) + max(0, amount)))
        return MatchResources(**vars(inventory.resources))

    def craft_tool(self, player_id: str, tool_id: str) -> dict:
        inventory = self._get_inventory(player_id)
        definition = TOOL_DEFINITIONS.get(tool_id)
        if definition is None:
            return {"success": False, "error": f"Unknown tool item: {tool_id}"}
        if inventory.faction not in definition["allowedFactions"]:
            return {
                "success": False,
                "error": f"Faction {inventory.faction} is not allowed to use {definition['name']}",
            }
        for resource, needed in definition["craftCost"].items():
            available = getattr(inventory.resources, resource)
            if available < needed:
                return {"success": False, "error": f"Insufficient {resource}: need {needed}, have {available}"}

        slot = next(
            (i for i, current in enumerate(inventory.tool_slots)
             if current == tool_id and inventory.tool_quantities[i] < definition["maxStack"]),
            None,
        )
        if slot is None:
            slot = next((i for i, current in enumerate(inventory.tool_slots) if current is None), None)
        if slot is None:
            return {"success": False, "error": "Inventory slots are full"}

        for resource, needed in definition["craftCost"].items():
            setattr(inventory.resources, resource, getattr(inventory.resources, resource) - needed)
        inventory.tool_slots[slot] = tool_id
        inventory.tool_quantities[slot] += 1
        return {"success": True, "slotIndex": slot}

    def use_tool(self, player_id: str, slot_index: int, now_ms: int) -> dict:
        inventory = self._get_inventory(player_id)
        if not 0 <= slot_index < MAX_EQUIPMENT_SLOTS:
            return {"success": False, "error": "Invalid slot index"}
        tool_id = inventory.tool_slots[slot_index]
        if tool_id is None or inventory.tool_quantities[slot_index] <= 0:
            return {"success": False, "error": "Slot is empty"}

        definition = TOOL_DEFINITIONS[tool_id]
        elapsed = now_ms - inventory.tool_last_used[slot_index]
        if elapsed < definition["cooldownMs"]:
            remaining = (definition["cooldownMs"] - elapsed + 999) // 1000
            return {
                "success": False,
                "error": f"{definition['name']} is on cooldown for {remaining}s",
            }
        inventory.tool_last_used[slot_index] = now_ms
        inventory.tool_quantities[slot_index] -= 1
        remaining = inventory.tool_quantities[slot_index]
        if remaining == 0:
            inventory.tool_slots[slot_index] = None
        return {"success": True, "toolId": tool_id, "remainingQuantity": remaining}

    def on_player_converted_to_zombie(self, player_id: str) -> None:
        inventory = self._get_inventory(player_id)
        inventory.faction = "ZOMBIE"
        for index, tool_id in enumerate(inventory.tool_slots):
            if tool_id and "ZOMBIE" not in TOOL_DEFINITIONS[tool_id]["allowedFactions"]:
                inventory.tool_slots[index] = None
                inventory.tool_quantities[index] = 0

    def reset_match(self) -> None:
        self._inventories.clear()

    def _get_inventory(self, player_id: str) -> PlayerInventoryState:
        inventory = self._inventories.get(player_id)
        if inventory is None:
            raise ValueError(f"Player {player_id} is not registered in match inventory")
        return inventory
