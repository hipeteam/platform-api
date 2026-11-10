/**
 * Faction Survival Warfare — Match Resources & Equipment/Tool System.
 *
 * Implements server-authoritative match-bound resources and tool slots per:
 * docs/TEAM_GAMING_HUB_PLAN/GAMEPLAY_RULES.md §7, §8.
 */

import type { FactionId } from "./types.js";

// ---------------------------------------------------------------------------
// Types & Item Catalog
// ---------------------------------------------------------------------------

export type MatchResourceType =
  | "GOLD"
  | "MATERIAL"
  | "XP"
  | "RARE_CORE"
  | "CURE_SUPPLIES"
  | "BIOMASS";

export interface MatchResources {
  gold: number;
  material: number;
  xp: number;
  rareCore: number;
  cureSupplies: number;
  biomass: number;
}

export type ConsumableToolId =
  | "REPAIR_KIT"
  | "TRAP_KIT"
  | "HEALING_POTION"
  | "ANTIDOTE"
  | "SIEGE_BOMB"
  | "BARRICADE_KIT";

export interface ToolItemDefinition {
  id: ConsumableToolId;
  name: string;
  allowedFactions: FactionId[];
  maxStack: number;
  cooldownMs: number;
  craftCost: Partial<MatchResources>;
}

export const TOOL_DEFINITIONS: Record<ConsumableToolId, ToolItemDefinition> = {
  REPAIR_KIT: {
    id: "REPAIR_KIT",
    name: "Repair Kit",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 3,
    cooldownMs: 8000,
    craftCost: { material: 50 },
  },
  TRAP_KIT: {
    id: "TRAP_KIT",
    name: "Trap Kit",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 3,
    cooldownMs: 12000,
    craftCost: { material: 30, gold: 20 },
  },
  HEALING_POTION: {
    id: "HEALING_POTION",
    name: "Healing Potion",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 5,
    cooldownMs: 15000,
    craftCost: { gold: 50 },
  },
  ANTIDOTE: {
    id: "ANTIDOTE",
    name: "Antidote",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 3,
    cooldownMs: 10000,
    craftCost: { cureSupplies: 1, gold: 25 },
  },
  SIEGE_BOMB: {
    id: "SIEGE_BOMB",
    name: "Siege Bomb",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 2,
    cooldownMs: 25000,
    craftCost: { material: 100, rareCore: 1 },
  },
  BARRICADE_KIT: {
    id: "BARRICADE_KIT",
    name: "Barricade Kit",
    allowedFactions: ["BLUE", "RED"],
    maxStack: 2,
    cooldownMs: 20000,
    craftCost: { material: 80 },
  },
};

export const MAX_EQUIPMENT_SLOTS = 5; // 5 equipped slots per §7

export interface PlayerInventoryState {
  playerId: string;
  faction: FactionId;
  resources: MatchResources;
  toolSlots: (ConsumableToolId | null)[];
  toolQuantities: number[];
  toolLastUsed: number[];
}

// ---------------------------------------------------------------------------
// Match Inventory & Resource Manager Class
// ---------------------------------------------------------------------------

export const RESOURCE_KEY_MAP: Record<MatchResourceType, keyof MatchResources> = {
  GOLD: "gold",
  MATERIAL: "material",
  XP: "xp",
  RARE_CORE: "rareCore",
  CURE_SUPPLIES: "cureSupplies",
  BIOMASS: "biomass",
};

export class MatchInventoryManager {
  private inventories: Map<string, PlayerInventoryState> = new Map();

  public registerPlayer(playerId: string, faction: FactionId): PlayerInventoryState {
    const initial: PlayerInventoryState = {
      playerId,
      faction,
      resources: {
        gold: 0,
        material: 0,
        xp: 0,
        rareCore: 0,
        cureSupplies: 0,
        biomass: 0,
      },
      toolSlots: Array(MAX_EQUIPMENT_SLOTS).fill(null),
      toolQuantities: Array(MAX_EQUIPMENT_SLOTS).fill(0),
      toolLastUsed: Array(MAX_EQUIPMENT_SLOTS).fill(0),
    };
    this.inventories.set(playerId, initial);
    return initial;
  }

  public getPlayerState(playerId: string): PlayerInventoryState | undefined {
    return this.inventories.get(playerId);
  }

  public removePlayer(playerId: string): void {
    this.inventories.delete(playerId);
  }

  /**
   * Add resource to player. Server-authoritative.
   */
  public addResource(
    playerId: string,
    resource: MatchResourceType,
    amount: number
  ): MatchResources {
    const inv = this.getInventoryOrThrow(playerId);
    const key = RESOURCE_KEY_MAP[resource];
    inv.resources[key] = Math.max(0, inv.resources[key] + Math.max(0, amount));
    return { ...inv.resources };
  }

  /**
   * Craft or purchase a tool item.
   * Deducts resources and places in first available matching slot or empty slot.
   */
  public craftTool(
    playerId: string,
    toolId: ConsumableToolId
  ): { success: boolean; slotIndex?: number; error?: string } {
    const inv = this.getInventoryOrThrow(playerId);
    const def = TOOL_DEFINITIONS[toolId];

    if (!def) {
      return { success: false, error: `Unknown tool item: ${toolId}` };
    }

    // Faction permission check
    if (!def.allowedFactions.includes(inv.faction)) {
      return {
        success: false,
        error: `Faction ${inv.faction} is not allowed to use ${def.name}`,
      };
    }

    // Cost verification
    for (const [resKey, needed] of Object.entries(def.craftCost)) {
      const key = resKey as keyof MatchResources;
      if (inv.resources[key] < (needed ?? 0)) {
        return {
          success: false,
          error: `Insufficient ${resKey}: need ${needed}, have ${inv.resources[key]}`,
        };
      }
    }

    // Find slot (stack existing or find empty)
    let targetSlot = -1;
    for (let i = 0; i < MAX_EQUIPMENT_SLOTS; i++) {
      if (inv.toolSlots[i] === toolId && inv.toolQuantities[i] < def.maxStack) {
        targetSlot = i;
        break;
      }
    }

    if (targetSlot === -1) {
      for (let i = 0; i < MAX_EQUIPMENT_SLOTS; i++) {
        if (inv.toolSlots[i] === null) {
          targetSlot = i;
          break;
        }
      }
    }

    if (targetSlot === -1) {
      return { success: false, error: "Inventory slots are full" };
    }

    // Deduct resources
    for (const [resKey, needed] of Object.entries(def.craftCost)) {
      const key = resKey as keyof MatchResources;
      inv.resources[key] -= needed ?? 0;
    }

    // Add item
    inv.toolSlots[targetSlot] = toolId;
    inv.toolQuantities[targetSlot] += 1;

    return { success: true, slotIndex: targetSlot };
  }

  /**
   * Use an equipped tool item.
   * Enforces cooldown and decrements quantity.
   */
  public useTool(
    playerId: string,
    slotIndex: number,
    nowMs: number
  ): { success: boolean; toolId?: ConsumableToolId; remainingQuantity?: number; error?: string } {
    const inv = this.getInventoryOrThrow(playerId);

    if (slotIndex < 0 || slotIndex >= MAX_EQUIPMENT_SLOTS) {
      return { success: false, error: "Invalid slot index" };
    }

    const toolId = inv.toolSlots[slotIndex];
    if (!toolId || inv.toolQuantities[slotIndex] <= 0) {
      return { success: false, error: "Slot is empty" };
    }

    const def = TOOL_DEFINITIONS[toolId];
    const lastUsed = inv.toolLastUsed[slotIndex];
    if (nowMs - lastUsed < def.cooldownMs) {
      return {
        success: false,
        error: `${def.name} is on cooldown for ${Math.ceil((def.cooldownMs - (nowMs - lastUsed)) / 1000)}s`,
      };
    }

    inv.toolLastUsed[slotIndex] = nowMs;
    inv.toolQuantities[slotIndex] -= 1;

    const remaining = inv.toolQuantities[slotIndex];
    if (remaining === 0) {
      inv.toolSlots[slotIndex] = null;
    }

    return {
      success: true,
      toolId,
      remainingQuantity: remaining,
    };
  }

  /**
   * Handle player conversion to Zombie:
   * Per §5: "When converted: drop any carried flag, disable Human-only healing/repair/cure/flag actions, enable Zombie abilities and Biomass."
   * Clears human-only tool items from slots.
   */
  public onPlayerConvertedToZombie(playerId: string): void {
    const inv = this.getInventoryOrThrow(playerId);
    inv.faction = "ZOMBIE";
    for (let i = 0; i < MAX_EQUIPMENT_SLOTS; i++) {
      const item = inv.toolSlots[i];
      if (item && !TOOL_DEFINITIONS[item].allowedFactions.includes("ZOMBIE")) {
        inv.toolSlots[i] = null;
        inv.toolQuantities[i] = 0;
      }
    }
  }

  /**
   * Reset all match resources at match end (§8).
   */
  public resetMatch(): void {
    this.inventories.clear();
  }

  private getInventoryOrThrow(playerId: string): PlayerInventoryState {
    const inv = this.inventories.get(playerId);
    if (!inv) {
      throw new Error(`Player ${playerId} is not registered in match inventory`);
    }
    return inv;
  }
}
