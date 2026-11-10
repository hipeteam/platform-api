import { describe, expect, it } from "vitest";
import { FsStateSnapshotSchema } from "../../src/protocol/faction-survival-schemas.js";
import {
  BASE_RUN_SPEED,
  BASE_WALK_SPEED,
  FactionSurvivalEngine,
} from "../../src/rooms/faction-survival/faction-survival-engine.js";
import { DEFAULT_MATCH_DURATION_MS } from "../../src/rooms/faction-survival/objective-state-machine.js";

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
    expect(zombP?.x).toBe(800); // Spawned in the central graveyard
  });

  it("starts objective and displayed match clocks when a delayed lobby starts", () => {
    const engine = new FactionSurvivalEngine("room_delayed_start_clock");
    engine.addPlayer("p_blue", { preferredFaction: "BLUE" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });

    const delayedStartMs = Date.now() + 2 * DEFAULT_MATCH_DURATION_MS;
    expect(engine.generateSnapshot(delayedStartMs - 1).matchTimeRemainingSec).toBe(
      DEFAULT_MATCH_DURATION_MS / 1000
    );

    engine.startMatch({ nowMs: delayedStartMs });
    expect(engine.objectiveStateMachine.matchStartTimestamp).toBe(delayedStartMs);
    expect(engine.generateSnapshot(delayedStartMs).matchTimeRemainingSec).toBe(
      DEFAULT_MATCH_DURATION_MS / 1000
    );

    const beforeTimeout = engine.update(0, delayedStartMs + DEFAULT_MATCH_DURATION_MS - 1);
    expect(beforeTimeout.isFinished).toBe(false);
    expect(
      engine.generateSnapshot(delayedStartMs + DEFAULT_MATCH_DURATION_MS - 1)
        .matchTimeRemainingSec
    ).toBe(1);

    const timeout = engine.update(0, delayedStartMs + DEFAULT_MATCH_DURATION_MS);
    expect(timeout.isFinished).toBe(true);
    expect(timeout.outcome?.matchDurationMs).toBe(DEFAULT_MATCH_DURATION_MS);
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

  it("normalizes diagonal movement to the same speed as cardinal movement", () => {
    const engine = new FactionSurvivalEngine("room_diagonal_move_test");
    engine.addPlayer("p1", { preferredFaction: "BLUE" });
    engine.addPlayer("p2", { preferredFaction: "RED" });
    engine.startMatch();

    const player = engine.getPlayer("p1")!;
    const startX = player.x;
    const startY = player.y;
    engine.handleInput("p1", {
      protocol: 1,
      type: "FS_INPUT_INTENT",
      roomId: "room_diagonal_move_test",
      timestamp: new Date().toISOString(),
      dx: 1,
      dy: 1,
      facing: "RIGHT",
      isRunning: false,
    });

    engine.update(100);

    expect(Math.hypot(player.x - startX, player.y - startY)).toBeCloseTo(18, 1);
    expect(player.x - startX).toBeCloseTo(player.y - startY, 1);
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

  it("uses the attack aim point, eliminates lethal targets, drops carried flags and scores KOs", () => {
    const engine = new FactionSurvivalEngine("room_aim_elimination_test");
    engine.addPlayer("p_blue", { preferredFaction: "BLUE" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });
    const nowMs = 100000;
    engine.startMatch({ nowMs });

    const bluePlayer = engine.getPlayer("p_blue")!;
    const redPlayer = engine.getPlayer("p_red")!;
    bluePlayer.x = 300;
    bluePlayer.y = 520;
    redPlayer.x = 350;
    redPlayer.y = 520;
    redPlayer.hp = 1;

    engine.objectiveStateMachine.damageStructure("blue_castle_gate", 2000, nowMs + 1);
    engine.objectiveStateMachine.pickupFlag(
      { id: redPlayer.playerId, faction: "RED", x: 105, y: 520 },
      "BLUE",
      nowMs + 2
    );
    redPlayer.isCarryingFlag = true;

    const acknowledgement = engine.handleAction("p_blue", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_aim_elimination_test",
      actionId: "aimed-lethal-hit",
      actionType: "LIGHT_ATTACK",
      targetX: 350,
      targetY: 520,
    }, nowMs + 100);

    expect(acknowledgement.success).toBe(true);
    expect(redPlayer.isEliminated).toBe(true);
    expect(redPlayer.hp).toBe(0);
    expect(redPlayer.isCarryingFlag).toBe(false);
    expect(engine.objectiveStateMachine.flags.BLUE.state).toBe("DROPPED");
    expect(engine.objectiveStateMachine.killScores.BLUE).toBe(1);
    expect(engine.drainEvents().map((event) => event.eventType)).toContain("PLAYER_ELIMINATED");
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

  it("rejects skill attacks beyond the skill's combat range without starting cooldown", () => {
    const engine = new FactionSurvivalEngine("room_skill_range_test");
    engine.addPlayer("p_warrior", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });
    const nowMs = 100000;
    engine.startMatch({ nowMs });
    engine.drainEvents();

    const warrior = engine.getPlayer("p_warrior")!;
    const red = engine.getPlayer("p_red")!;
    warrior.x = 300;
    warrior.y = 500;
    red.x = 500;
    red.y = 500;
    const initialRedHp = red.hp;

    const acknowledgement = engine.handleAction("p_warrior", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_range_test",
      actionId: "remote-heavy-strike",
      actionType: "USE_SKILL",
      skillId: "HEAVY_STRIKE",
      targetEntityId: "p_red",
    }, nowMs);

    expect(acknowledgement.success).toBe(false);
    expect(acknowledgement.reason).toBe("Target out of attack range");
    expect(red.hp).toBe(initialRedHp);
    expect(warrior.skillCooldowns.HEAVY_STRIKE).toBeUndefined();
    expect(engine.drainEvents()).toEqual([]);
  });

  it("routes lethal skill damage through elimination, KO scoring, and flag drop", () => {
    const engine = new FactionSurvivalEngine("room_skill_elimination_test");
    engine.addPlayer("p_blue", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red", { preferredFaction: "RED" });
    const nowMs = 100000;
    engine.startMatch({ nowMs });
    engine.drainEvents();

    const blue = engine.getPlayer("p_blue")!;
    const red = engine.getPlayer("p_red")!;
    blue.x = 120;
    blue.y = 520;
    red.x = 105;
    red.y = 520;
    red.hp = 1;
    engine.objectiveStateMachine.damageStructure("blue_castle_gate", 2000, nowMs + 1);
    const pickup = engine.objectiveStateMachine.pickupFlag(
      { id: red.playerId, faction: "RED", x: red.x, y: red.y },
      "BLUE",
      nowMs + 2
    );
    expect(pickup.success).toBe(true);
    red.isCarryingFlag = true;

    const acknowledgement = engine.handleAction("p_blue", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_elimination_test",
      actionId: "lethal-heavy-strike",
      actionType: "USE_SKILL",
      skillId: "HEAVY_STRIKE",
      targetEntityId: "p_red",
    }, nowMs + 100);

    expect(acknowledgement.success).toBe(true);
    expect(red.hp).toBe(0);
    expect(red.isEliminated).toBe(true);
    expect(red.isCarryingFlag).toBe(false);
    expect(engine.objectiveStateMachine.flags.BLUE.state).toBe("DROPPED");
    expect(engine.objectiveStateMachine.killScores.BLUE).toBe(1);
    expect(engine.drainEvents().map((event) => event.eventType)).toEqual([
      "FLAG_DROPPED",
      "PLAYER_ELIMINATED",
      "PLAYER_DAMAGE",
      "SKILL_USED",
    ]);
  });

  it("uses the configured hit count for Whirlwind and Multi Shot", () => {
    const whirlwindEngine = new FactionSurvivalEngine("room_whirlwind_test");
    whirlwindEngine.addPlayer("p_blue", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    whirlwindEngine.addPlayer("p_red", { preferredFaction: "RED" });
    whirlwindEngine.addPlayer("p_zombie", { preferredFaction: "ZOMBIE_VOLUNTEER" });
    whirlwindEngine.startMatch({ nowMs: 100000 });

    const warrior = whirlwindEngine.getPlayer("p_blue")!;
    const red = whirlwindEngine.getPlayer("p_red")!;
    const zombie = whirlwindEngine.getPlayer("p_zombie")!;
    warrior.x = 500;
    warrior.y = 500;
    red.x = 520;
    red.y = 500;
    zombie.x = 500;
    zombie.y = 520;
    const initialRedHp = red.hp;
    const initialZombieHp = zombie.hp;

    const whirlwindAck = whirlwindEngine.handleAction("p_blue", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_whirlwind_test",
      actionId: "whirlwind-all-nearby",
      actionType: "USE_SKILL",
      skillId: "WHIRLWIND",
    }, 100000);

    expect(whirlwindAck.success).toBe(true);
    expect(red.hp).toBeLessThan(initialRedHp);
    expect(zombie.hp).toBeLessThan(initialZombieHp);
    expect(whirlwindEngine.drainEvents().filter((event) => event.eventType === "PLAYER_DAMAGE"))
      .toHaveLength(2);

    const multiShotEngine = new FactionSurvivalEngine("room_multi_shot_test");
    multiShotEngine.addPlayer("p_ranger", { preferredFaction: "BLUE", preferredClass: "RANGER" });
    multiShotEngine.addPlayer("p_red_1", { preferredFaction: "RED" });
    multiShotEngine.addPlayer("p_red_2", { preferredFaction: "RED" });
    multiShotEngine.addPlayer("p_red_3", { preferredFaction: "RED" });
    multiShotEngine.addPlayer("p_zombie", { preferredFaction: "ZOMBIE_VOLUNTEER" });
    multiShotEngine.startMatch({ nowMs: 100000 });

    const ranger = multiShotEngine.getPlayer("p_ranger")!;
    const targets = ["p_red_1", "p_red_2", "p_zombie"]
      .map((playerId) => multiShotEngine.getPlayer(playerId)!);
    const friendly = multiShotEngine.getPlayer("p_red_3")!;
    ranger.x = 500;
    ranger.y = 500;
    targets.forEach((target, index) => {
      target.x = 540 + index * 10;
      target.y = 500;
    });
    friendly.x = 550;
    friendly.y = 500;

    const multiShotAck = multiShotEngine.handleAction("p_ranger", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_multi_shot_test",
      actionId: "multi-shot-three-targets",
      actionType: "USE_SKILL",
      skillId: "MULTI_SHOT",
      targetEntityId: "p_red_1",
    }, 100000);

    expect(multiShotAck.success).toBe(true);
    expect(targets.filter((target) => target.hp < target.maxHp)).toHaveLength(3);
    expect(friendly.hp).toBe(friendly.maxHp);
    expect(multiShotEngine.drainEvents().filter((event) => event.eventType === "PLAYER_DAMAGE"))
      .toHaveLength(3);
  });

  it("applies Shield Wall damage reduction and Fortify repair bonus", () => {
    const engine = new FactionSurvivalEngine("room_skill_effects_test");
    engine.addPlayer("p_tank", { preferredFaction: "BLUE", preferredClass: "TANK" });
    engine.addPlayer("p_blue_ally", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red", { preferredFaction: "RED", preferredClass: "WARRIOR" });
    engine.addPlayer("p_red_ally", { preferredFaction: "RED", preferredClass: "RANGER" });
    engine.startMatch({ nowMs: 100000 });

    const tank = engine.getPlayer("p_tank")!;
    const blueAlly = engine.getPlayer("p_blue_ally")!;
    const red = engine.getPlayer("p_red")!;
    expect(tank.faction).toBe("BLUE");
    expect(blueAlly.faction).toBe("BLUE");
    expect(red.faction).toBe("RED");
    tank.x = 300;
    tank.y = 500;
    blueAlly.x = 310;
    blueAlly.y = 500;
    red.x = 320;
    red.y = 500;

    const shieldAck = engine.handleAction("p_tank", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "shield-wall",
      actionType: "USE_SKILL",
      skillId: "SHIELD_WALL",
    }, 100000);
    expect(shieldAck.success).toBe(true);
    expect(tank.shieldedUntilMs).toBe(105000);
    expect(blueAlly.shieldedUntilMs).toBe(105000);

    const hpBeforeAttack = tank.hp;
    const attackAck = engine.handleAction("p_red", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "attack-shielded-tank",
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_tank",
    }, 100001);
    expect(attackAck.success).toBe(true);
    expect(hpBeforeAttack - tank.hp).toBeLessThan(100);

    const allyHpBeforeAttack = blueAlly.hp;
    const allyAttackAck = engine.handleAction("p_red", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "attack-shielded-ally",
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_blue_ally",
    }, 100002);
    expect(allyAttackAck.success).toBe(true);
    expect(allyHpBeforeAttack - blueAlly.hp).toBeLessThan(100);

    const fortifyAck = engine.handleAction("p_tank", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "fortify",
      actionType: "USE_SKILL",
      skillId: "FORTIFY",
    }, 100003);
    expect(fortifyAck.success).toBe(true);
    expect(tank.fortifiedUntilMs).toBe(108003);

    const ownGate = engine.objectiveStateMachine.structures.get("blue_castle_gate")!;
    engine.objectiveStateMachine.damageStructure(ownGate.id, 1000, 100004);
    const hpBeforeRepair = ownGate.currentHp;
    const repairAck = engine.handleAction("p_tank", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "fortified-repair",
      actionType: "REPAIR_STRUCTURE",
    }, 100005);
    expect(repairAck.success).toBe(true);
    expect(ownGate.currentHp - hpBeforeRepair).toBe(378);

    engine.objectiveStateMachine.damageStructure(ownGate.id, 500, 108003);
    const hpBeforeUnbuffedRepair = ownGate.currentHp;
    const expiredFortifyAck = engine.handleAction("p_tank", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "repair-after-fortify-expired",
      actionType: "REPAIR_STRUCTURE",
    }, 108003);
    expect(expiredFortifyAck.success).toBe(true);
    expect(ownGate.currentHp - hpBeforeUnbuffedRepair).toBe(270);

    const hpBeforeExpiredShieldAttack = tank.hp;
    const expiredShieldAttack = engine.handleAction("p_red", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_skill_effects_test",
      actionId: "attack-after-shield-expired",
      actionType: "LIGHT_ATTACK",
      targetEntityId: "p_tank",
    }, 105001);
    expect(expiredShieldAttack.success).toBe(true);
    expect(hpBeforeExpiredShieldAttack - tank.hp).toBeGreaterThan(50);
  });

  it("does not consume cooldown or report success for unsupported skill effects", () => {
    const engine = new FactionSurvivalEngine("room_unsupported_skill_test");
    engine.addPlayer("p_tank", { preferredFaction: "BLUE", preferredClass: "TANK" });
    engine.addPlayer("p_ranger", { preferredFaction: "RED", preferredClass: "RANGER" });
    engine.addPlayer("p_warrior", { preferredFaction: "BLUE", preferredClass: "WARRIOR" });
    engine.addPlayer("p_zombie", { preferredFaction: "ZOMBIE_VOLUNTEER" });
    engine.startMatch({ nowMs: 100000 });

    for (const [playerId, skillId, expectedReason] of [
      ["p_tank", "TAUNT", "server-controlled AI"],
      ["p_ranger", "EXPLOSIVE_ARROW", "area radius"],
      ["p_warrior", "CHARGE", "dash and collision"],
      ["p_ranger", "SNARE_TRAP", "trap lifecycle"],
    ] as const) {
      const acknowledgement = engine.handleAction(playerId, {
        protocol: "v1",
        type: "FS_ACTION_INTENT",
        roomId: "room_unsupported_skill_test",
        actionId: `unsupported-${skillId}`,
        actionType: "USE_SKILL",
        skillId,
      }, 100000);

      expect(acknowledgement.success).toBe(false);
      expect(acknowledgement.reason).toContain(expectedReason);
      expect(engine.getPlayer(playerId)?.skillCooldowns[skillId]).toBeUndefined();
    }

    const unknownSkill = engine.handleAction("p_warrior", {
      protocol: "v1",
      type: "FS_ACTION_INTENT",
      roomId: "room_unsupported_skill_test",
      actionId: "missing-skill-target",
      actionType: "USE_SKILL",
      skillId: "HEAVY_STRIKE",
    }, 100001);
    expect(unknownSkill.success).toBe(false);
    expect(unknownSkill.reason).toContain("No valid enemy target");
    expect(engine.getPlayer("p_warrior")?.skillCooldowns.HEAVY_STRIKE).toBeUndefined();
  });
});
