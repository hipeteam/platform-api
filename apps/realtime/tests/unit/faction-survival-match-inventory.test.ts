import { describe, expect, it } from "vitest";
import {
  MatchInventoryManager,
  MAX_EQUIPMENT_SLOTS,
  TOOL_DEFINITIONS,
} from "../../src/rooms/faction-survival/match-inventory.js";

describe("Faction Survival — Match Inventory & Resource System (§7, §8)", () => {
  it("registers player with zero initial resources and 5 empty slots", () => {
    const mgr = new MatchInventoryManager();
    const inv = mgr.registerPlayer("p1", "BLUE");

    expect(inv.playerId).toBe("p1");
    expect(inv.faction).toBe("BLUE");
    expect(inv.resources.gold).toBe(0);
    expect(inv.resources.material).toBe(0);
    expect(inv.toolSlots).toHaveLength(MAX_EQUIPMENT_SLOTS);
    expect(inv.toolSlots.every((s) => s === null)).toBe(true);
  });

  it("adds and tracks match resources server-authoritatively", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p1", "BLUE");

    const r1 = mgr.addResource("p1", "GOLD", 100);
    expect(r1.gold).toBe(100);

    const r2 = mgr.addResource("p1", "MATERIAL", 50);
    expect(r2.material).toBe(50);

    const r3 = mgr.addResource("p1", "RARE_CORE", 2);
    expect(r3.rareCore).toBe(2);
  });

  it("handles crafting: checks faction, cost, stacking, and slot limits", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p_blue", "BLUE");
    mgr.registerPlayer("p_zomb", "ZOMBIE");

    // Zombie cannot craft human Repair Kit
    const zCraft = mgr.craftTool("p_zomb", "REPAIR_KIT");
    expect(zCraft.success).toBe(false);
    expect(zCraft.error).toContain("Faction ZOMBIE is not allowed");

    // Insufficient material for Blue player
    const failCost = mgr.craftTool("p_blue", "REPAIR_KIT");
    expect(failCost.success).toBe(false);
    expect(failCost.error).toContain("Insufficient material");

    // Give 150 material
    mgr.addResource("p_blue", "MATERIAL", 150);

    // Craft 1st Repair Kit (cost 50 material)
    const c1 = mgr.craftTool("p_blue", "REPAIR_KIT");
    expect(c1.success).toBe(true);
    expect(c1.slotIndex).toBe(0);
    const pBlue = mgr.getPlayerState("p_blue")!;
    expect(pBlue.resources.material).toBe(100);
    expect(pBlue.toolSlots[0]).toBe("REPAIR_KIT");
    expect(pBlue.toolQuantities[0]).toBe(1);

    // Craft 2nd Repair Kit -> stacks in slot 0 (maxStack = 3)
    const c2 = mgr.craftTool("p_blue", "REPAIR_KIT");
    expect(c2.success).toBe(true);
    expect(c2.slotIndex).toBe(0);
    expect(pBlue.toolQuantities[0]).toBe(2);
  });

  it("enforces cooldowns and slot clearing when tools are consumed", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p1", "BLUE");
    mgr.addResource("p1", "MATERIAL", 50);
    mgr.craftTool("p1", "REPAIR_KIT");

    const nowMs = 100000;

    // Use 1st time -> succeeds
    const u1 = mgr.useTool("p1", 0, nowMs);
    expect(u1.success).toBe(true);
    expect(u1.toolId).toBe("REPAIR_KIT");
    expect(u1.remainingQuantity).toBe(0);

    // Slot is now empty because quantity reached 0
    const inv = mgr.getPlayerState("p1")!;
    expect(inv.toolSlots[0]).toBeNull();

    // Trying to use empty slot fails
    const uEmpty = mgr.useTool("p1", 0, nowMs + 1000);
    expect(uEmpty.success).toBe(false);
    expect(uEmpty.error).toBe("Slot is empty");
  });

  it("enforces tool cooldown when stacked items are used in quick succession", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p1", "BLUE");
    mgr.addResource("p1", "MATERIAL", 100);
    mgr.craftTool("p1", "REPAIR_KIT");
    mgr.craftTool("p1", "REPAIR_KIT"); // Stack of 2

    const nowMs = 100000;
    const u1 = mgr.useTool("p1", 0, nowMs);
    expect(u1.success).toBe(true);
    expect(u1.remainingQuantity).toBe(1);

    // Use immediately -> cooldown error
    const cdMs = TOOL_DEFINITIONS.REPAIR_KIT.cooldownMs;
    const uTooSoon = mgr.useTool("p1", 0, nowMs + 1000);
    expect(uTooSoon.success).toBe(false);
    expect(uTooSoon.error).toContain("cooldown");

    // After cooldown -> succeeds
    const uAfterCd = mgr.useTool("p1", 0, nowMs + cdMs + 100);
    expect(uAfterCd.success).toBe(true);
    expect(uAfterCd.remainingQuantity).toBe(0);
  });

  it("disables and clears Human-only tools when player converts to Zombie (§5)", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p1", "BLUE");
    mgr.addResource("p1", "MATERIAL", 100);
    mgr.craftTool("p1", "REPAIR_KIT");

    const invBefore = mgr.getPlayerState("p1")!;
    expect(invBefore.toolSlots[0]).toBe("REPAIR_KIT");

    // Player converts to Zombie
    mgr.onPlayerConvertedToZombie("p1");

    const invAfter = mgr.getPlayerState("p1")!;
    expect(invAfter.faction).toBe("ZOMBIE");
    expect(invAfter.toolSlots[0]).toBeNull();
    expect(invAfter.toolQuantities[0]).toBe(0);
  });

  it("resets all match inventory and resources at match end (§8)", () => {
    const mgr = new MatchInventoryManager();
    mgr.registerPlayer("p1", "BLUE");
    mgr.addResource("p1", "GOLD", 500);

    mgr.resetMatch();
    expect(mgr.getPlayerState("p1")).toBeUndefined();
  });
});
