import { describe, expect, it } from "vitest";
import { FsStateSnapshotSchema } from "../../src/protocol/faction-survival-schemas.js";
import {
  BASE_RUN_SPEED,
  BASE_WALK_SPEED,
  FactionSurvivalEngine,
} from "../../src/rooms/faction-survival/faction-survival-engine.js";

describe("Faction Survival — Authoritative Realtime Room Engine", () => {
  it("initializes lobby, starts match with correct spawns and emits MATCH_START", () => {
    const engine = new FactionSurvivalEngine("room_fs_full_test");
    engine.addPlayer("p1", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p2", { preferredFaction: "RED", preferredClass: "RANGER" });
    engine.addPlayer("p3", { preferredFaction: "ZOMBIE_VOLUNTEER" });

    const nowMs = 100000;
    engine.startMatch({ nowMs });

    expect(engine.isMatchActive).toBe(true);

    const blueP = engine.getPlayer("p1");
    expect(blueP).toBeDefined();
    expect(blueP?.faction).toBe("BLUE");
    expect(blueP?.x).toBe(118);
    expect(blueP?.y).toBe(510);

    const redP = engine.getPlayer("p2");
    expect(redP?.faction).toBe("RED");
    expect(redP?.x).toBe(1482);

    const zombP = engine.getPlayer("p3");
    expect(zombP?.faction).toBe("ZOMBIE");
    expect(zombP?.x).toBe(380); // Spawned at west graveyard
  });

  it("simulates continuous movement at 30Hz with clamped velocities", () => {
    const engine = new FactionSurvivalEngine("room_move_test");
    engine.addPlayer("p1", { preferredFaction: "BLUE" });
    engine.addPlayer("p2", { preferredFaction: "RED" });
    engine.startMatch();

    const p1 = engine.getPlayer("p1")!;
    const startX = p1.x;

    // Send walking input to the right (dx: 1.0)
    engine.handleInput("p1", {
      protocol: 1,
      type: "FS_INPUT_INTENT",
      roomId: "room_move_test",
      timestamp: new Date().toISOString(),
      dx: 1.0,
      dy: 0,
      facing: "RIGHT",
      isRunning: false,
    });

    // Run 1 tick of 100ms
    engine.update(100);

    // Delta = BASE_WALK_SPEED (180) * 0.1 = 18px
    expect(p1.x).toBeCloseTo(startX + 18, 1);
  });

  it("returns the cached acknowledgement without executing a replayed action ID", () => {
    const engine = new FactionSurvivalEngine("room_action_replay_test");
    engine.addPlayer("p1", { preferredFaction: "BLUE" });
    engine.addPlayer("p2", { preferredFaction: "RED" });
    engine.startMatch({ nowMs: 100000 });

    const attacker = engine.getPlayer("p1")!;
    const target = engine.getPlayer("p2")!;
    attacker.x = 200;
    attacker.y = 500;
    target.x = 220;
    target.y = 500;

    const action = {
      protocol: "v1" as const,
      type: "FS_ACTION_INTENT" as const,
      roomId: "room_action_replay_test",
      actionId: "8a34dd15-eeb9-4734-9a7a-f2959cba38f7",
      actionType: "LIGHT_ATTACK" as const,
      targetEntityId: "p2",
    };
    const firstAcknowledgement = engine.handleAction("p1", action, 100000);
    const hpAfterFirstExecution = target.hp;
    const replayAcknowledgement = engine.handleAction(
      "p1",
      { ...action, actionType: "HEAVY_STRIKE" },
      100500
    );

    expect(firstAcknowledgement.success).toBe(true);
    expect(replayAcknowledgement).toEqual(firstAcknowledgement);
    expect(target.hp).toBe(hpAfterFirstExecution);
  });

  it("handles combat damage and infection leading to conversion", () => {
    const engine = new FactionSurvivalEngine("room_combat_test");
    engine.addPlayer("p_human", { preferredFaction: "BLUE" });
    engine.addPlayer("p_zomb", { preferredFaction: "ZOMBIE_VOLUNTEER" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });

    const nowMs = 100000;
    engine.startMatch({ nowMs });

    const human = engine.getPlayer("p_human")!;
    const zomb = engine.getPlayer("p_zomb")!;

    // Place them in melee range
    zomb.x = 200;
    zomb.y = 510;
    human.x = 220;
    human.y = 510;

    // Zombie attacks human 3 times to max out infection (3 * 35 = 105 -> 100)
    engine.handleAction("p_zomb", {
      protocol: 1,
      type: "FS_ACTION_INTENT",
      roomId: "room_combat_test",
      actionId: "act_atk_1",
      timestamp: new Date().toISOString(),
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_human",
    }, nowMs);

    engine.handleAction("p_zomb", {
      protocol: 1,
      type: "FS_ACTION_INTENT",
      roomId: "room_combat_test",
      actionId: "act_atk_2",
      timestamp: new Date().toISOString(),
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_human",
    }, nowMs + 500);

    engine.handleAction("p_zomb", {
      protocol: 1,
      type: "FS_ACTION_INTENT",
      roomId: "room_combat_test",
      actionId: "act_atk_3",
      timestamp: new Date().toISOString(),
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_human",
    }, nowMs + 1000);

    expect(human.infectionState.isDowned).toBe(true);

    // 8 seconds pass without cure -> player converts to Zombie!
    const tickResult = engine.update(100, nowMs + 9500);
    expect(human.faction).toBe("ZOMBIE");
    expect(human.infectionState.isConvertedToZombie).toBe(true);
    expect(human.infectionState.isDowned).toBe(false);

    const convertedEvent = tickResult.events.find((e) => e.eventType === "PLAYER_CONVERTED");
    expect(convertedEvent).toBeDefined();
  });

  it("handles castle siege, flag steal and victory resolution", () => {
    const engine = new FactionSurvivalEngine("room_siege_victory");
    engine.addPlayer("p_blue", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });

    const nowMs = 100000;
    engine.startMatch({ nowMs });

    const bluePlayer = engine.getPlayer("p_blue")!;

    // 1. Move Blue to Red Gate and destroy it
    bluePlayer.x = 1395;
    bluePlayer.y = 555;

    // Warrior siege attack deals 150 * 1.4 = 210 dmg per attack
    for (let i = 0; i < 10; i++) {
      engine.handleAction("p_blue", {
        protocol: 1,
        type: "FS_ACTION_INTENT",
        roomId: "room_siege_victory",
        actionId: `act_siege_${i}`,
        timestamp: new Date().toISOString(),
        actionType: "HEAVY_STRIKE",
        targetEntityId: "red_castle_gate",
      }, nowMs);
    }

    expect(engine.objectiveStateMachine.structures.get("red_castle_gate")?.status).toBe("BREACHED");

    // 2. Blue steals Red flag
    bluePlayer.x = 1495;
    bluePlayer.y = 520;
    const stealAck = engine.handleAction("p_blue", {
      protocol: 1,
      type: "FS_ACTION_INTENT",
      roomId: "room_siege_victory",
      actionId: "act_steal",
      timestamp: new Date().toISOString(),
      actionType: "INTERACT_FLAG",
    }, nowMs);

    expect(stealAck.success).toBe(true);
    expect(bluePlayer.isCarryingFlag).toBe(true);

    // 3. Blue teleports/runs back to Blue home base
    bluePlayer.x = 105;
    bluePlayer.y = 520;

    // Run tick to evaluate capture
    const res = engine.update(33, nowMs + 10000);
    expect(res.isFinished).toBe(true);
    expect(res.outcome?.winner).toBe("BLUE");
    expect(res.outcome?.reason).toBe("FLAG_CAPTURED");
  });

  it("drops a disconnected carrier's flag, removes their inventory, and awards Zombie victory when no Humans remain", () => {
    const engine = new FactionSurvivalEngine("room_disconnect_elimination");
    engine.addPlayer("p_blue", { preferredFaction: "BLUE" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });
    engine.addPlayer("p_zombie", { preferredFaction: "ZOMBIE_VOLUNTEER" });
    engine.startMatch({ nowMs: 100000 });
    engine.drainEvents();

    const bluePlayer = engine.getPlayer("p_blue")!;
    engine.objectiveStateMachine.damageStructure("red_castle_gate", 2000, 100001);
    engine.objectiveStateMachine.pickupFlag(
      { id: "p_blue", faction: "BLUE", x: 1495, y: 520 },
      "RED",
      100002
    );
    bluePlayer.isCarryingFlag = true;
    expect(engine.inventoryManager.getPlayerState("p_blue")).toBeDefined();

    const firstRemoval = engine.removeDisconnectedPlayer("p_blue", 100003);
    expect(firstRemoval.removed).toBe(true);
    expect(firstRemoval.isFinished).toBe(false);
    expect(engine.objectiveStateMachine.flags.RED.state).toBe("DROPPED");
    expect(engine.inventoryManager.getPlayerState("p_blue")).toBeUndefined();
    expect(firstRemoval.events.map((event) => event.eventType)).toEqual([
      "FLAG_DROPPED",
      "PLAYER_REMOVED",
    ]);

    const lastHumanRemoval = engine.removeDisconnectedPlayer("p_red", 100004);
    expect(lastHumanRemoval.isFinished).toBe(true);
    expect(lastHumanRemoval.outcome).toMatchObject({
      winner: "ZOMBIE",
      reason: "ALL_HUMANS_DISCONNECTED",
    });
    expect(lastHumanRemoval.events.at(-1)).toMatchObject({
      eventType: "MATCH_CONCLUDED",
      payload: { winner: "ZOMBIE", reason: "ALL_HUMANS_DISCONNECTED" },
    });
  });

  it("generates state snapshot conforming to FsStateSnapshotSchema", () => {
    const engine = new FactionSurvivalEngine("room_snapshot_test");
    engine.addPlayer("p1", { preferredFaction: "BLUE" });
    engine.addPlayer("p2", { preferredFaction: "RED" });
    engine.startMatch();

    const snapshot = engine.generateSnapshot();
    const parseResult = FsStateSnapshotSchema.safeParse(snapshot);
    expect(parseResult.success).toBe(true);
    expect(snapshot.players).toHaveLength(2);
    expect(snapshot.structures.length).toBeGreaterThanOrEqual(2);
  });

  it("handles USE_SKILL action, damage execution, class validation and cooldowns", () => {
    const engine = new FactionSurvivalEngine("room_skill_test");
    engine.addPlayer("p_warrior", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red", { preferredFaction: "RED", preferredClass: "TANK" });
    engine.addPlayer("p_zombie", { preferredFaction: "ZOMBIE_VOLUNTEER" });

    const nowMs = 100000;
    engine.startMatch({ nowMs });

    const warrior = engine.getPlayer("p_warrior")!;
    const red = engine.getPlayer("p_red")!;
    warrior.x = 300;
    warrior.y = 500;
    red.x = 320;
    red.y = 500;

    const initialRedHp = red.hp;

    // 1. Warrior uses HEAVY_STRIKE (Warrior skill) on Red
    const ack1 = engine.handleAction(
      "p_warrior",
      {
        protocol: "v1" as const,
        type: "FS_ACTION_INTENT" as const,
        roomId: "room_skill_test",
        actionId: "act_skill_1",
        actionType: "USE_SKILL",
        skillId: "HEAVY_STRIKE",
        targetEntityId: "p_red",
      },
      nowMs
    );
    expect(ack1.success).toBe(true);
    expect(red.hp).toBeLessThan(initialRedHp);

    // 2. Cooldown check: using HEAVY_STRIKE again 2 seconds later should fail (6s CD)
    const ack2 = engine.handleAction(
      "p_warrior",
      {
        protocol: "v1" as const,
        type: "FS_ACTION_INTENT" as const,
        roomId: "room_skill_test",
        actionId: "act_skill_2",
        actionType: "USE_SKILL",
        skillId: "HEAVY_STRIKE",
        targetEntityId: "p_red",
      },
      nowMs + 2000
    );
    expect(ack2.success).toBe(false);
    expect(ack2.reason).toContain("cooldown");

    // 3. Class mismatch: Warrior cannot use Ranger skill MULTI_SHOT
    const ack3 = engine.handleAction(
      "p_warrior",
      {
        protocol: "v1" as const,
        type: "FS_ACTION_INTENT" as const,
        roomId: "room_skill_test",
        actionId: "act_skill_3",
        actionType: "USE_SKILL",
        skillId: "MULTI_SHOT",
        targetEntityId: "p_red",
      },
      nowMs + 10000
    );
    expect(ack3.success).toBe(false);
    expect(ack3.reason).toContain("not available for class WARRIOR");

    // 4. Zombie cannot use human skills
    const ack4 = engine.handleAction(
      "p_zombie",
      {
        protocol: "v1" as const,
        type: "FS_ACTION_INTENT" as const,
        roomId: "room_skill_test",
        actionId: "act_skill_4",
        actionType: "USE_SKILL",
        skillId: "HEAVY_STRIKE",
      },
      nowMs + 10000
    );
    expect(ack4.success).toBe(false);
    expect(ack4.reason).toContain("Zombies do not have Human class skills");
  });
});
