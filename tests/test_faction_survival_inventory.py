"""Parity tests for match resources and consumable tool slots."""

from app.services.faction_survival.inventory import (
    MAX_EQUIPMENT_SLOTS,
    MatchInventoryManager,
    TOOL_DEFINITIONS,
)


def test_registration_resources_and_resource_clamping():
    manager = MatchInventoryManager()
    inventory = manager.register_player("blue", "BLUE")

    assert inventory.resources.gold == 0
    assert len(inventory.tool_slots) == MAX_EQUIPMENT_SLOTS
    assert inventory.public()["toolSlots"] == [None] * MAX_EQUIPMENT_SLOTS
    assert manager.add_resource("blue", "GOLD", 100).gold == 100
    assert manager.add_resource("blue", "GOLD", -20).gold == 100


def test_crafting_checks_faction_cost_stack_capacity_and_unknown_tools():
    manager = MatchInventoryManager()
    blue = manager.register_player("blue", "BLUE")
    manager.register_player("zombie", "ZOMBIE")

    assert manager.craft_tool("zombie", "REPAIR_KIT") == {
        "success": False,
        "error": "Faction ZOMBIE is not allowed to use Repair Kit",
    }
    assert manager.craft_tool("blue", "REPAIR_KIT")["error"].startswith("Insufficient material")
    assert manager.craft_tool("blue", "NOT_A_TOOL")["error"] == "Unknown tool item: NOT_A_TOOL"

    manager.add_resource("blue", "MATERIAL", 150)
    assert manager.craft_tool("blue", "REPAIR_KIT") == {"success": True, "slotIndex": 0}
    assert manager.craft_tool("blue", "REPAIR_KIT") == {"success": True, "slotIndex": 0}
    assert blue.resources.material == 50
    assert blue.tool_quantities[0] == 2


def test_tool_use_enforces_slots_cooldowns_and_clears_empty_stack():
    manager = MatchInventoryManager()
    manager.register_player("blue", "BLUE")
    manager.add_resource("blue", "MATERIAL", 100)
    manager.craft_tool("blue", "REPAIR_KIT")
    manager.craft_tool("blue", "REPAIR_KIT")

    assert manager.use_tool("blue", -1, 100_000)["error"] == "Invalid slot index"
    assert manager.use_tool("blue", 0, 100_000) == {
        "success": True, "toolId": "REPAIR_KIT", "remainingQuantity": 1,
    }
    assert "cooldown" in manager.use_tool("blue", 0, 101_000)["error"]
    assert manager.use_tool("blue", 0, 108_100) == {
        "success": True, "toolId": "REPAIR_KIT", "remainingQuantity": 0,
    }
    assert manager.get_player_state("blue").tool_slots[0] is None
    assert manager.use_tool("blue", 0, 120_000)["error"] == "Slot is empty"


def test_conversion_clears_human_tools_and_reset_removes_inventories():
    manager = MatchInventoryManager()
    inventory = manager.register_player("blue", "BLUE")
    manager.add_resource("blue", "MATERIAL", 50)
    manager.craft_tool("blue", "REPAIR_KIT")
    manager.on_player_converted_to_zombie("blue")

    assert inventory.faction == "ZOMBIE"
    assert inventory.tool_slots[0] is None
    assert inventory.tool_quantities[0] == 0
    manager.reset_match()
    assert manager.get_player_state("blue") is None


def test_tool_catalog_matches_the_authoritative_realtime_rules():
    assert TOOL_DEFINITIONS["ANTIDOTE"]["craftCost"] == {"cureSupplies": 1, "gold": 25}
    assert TOOL_DEFINITIONS["SIEGE_BOMB"]["cooldownMs"] == 25_000
