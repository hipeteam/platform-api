import { describe, it, expect } from "vitest";
import { WorldBossEngine } from "../../src/combat/world-boss-engine.js";
import type { CombatPetState } from "../../src/combat/types.js";

describe("WorldBossEngine Unit Tests", () => {
  function createTestPet(ownerId: string): CombatPetState {
    return {
      petId: `pet_${ownerId}`,
      ownerId,
      name: `Pet of ${ownerId}`,
      element: "FIRE",
      level: 50,
      maxHp: 2000,
      currentHp: 2000,
      atk: 400,
      def: 80,
      spd: 100,
      maxEnergy: 100,
      currentEnergy: 100,
      currentShield: 0,
      skills: [
        { id: "strike", name: "Strike", type: "ATTACK", multiplier: 1.5, energyCost: 10, cooldownTurns: 0 },
        { id: "break_hammer", name: "Break Hammer", type: "BREAK", multiplier: 1.0, breakPower: 10000, energyCost: 20, cooldownTurns: 1 },
        { id: "heal_light", name: "Heal Light", type: "HEAL", multiplier: 1.0, healPower: 1.2, energyCost: 20, cooldownTurns: 1 },
        { id: "shield_wall", name: "Shield Wall", type: "SHIELD", multiplier: 1.0, shieldPower: 1.5, energyCost: 20, cooldownTurns: 1 },
      ],
      skillCooldowns: {},
      statusEffects: {},
    };
  }

  it("transitions from PHASE_1_ARMOR to PHASE_2_WEAK_POINT when armor is broken", () => {
    const engine = new WorldBossEngine({
      maxHp: 100000,
      maxArmor: 15000,
    });

    const pet = createTestPet("player_breaker");
    engine.registerPet(pet);

    expect(engine.bossState.phase).toBe("PHASE_1_ARMOR");

    // Attack 1: Break 10,000 armor (5,000 armor remaining)
    const res1 = engine.executePlayerAction("player_breaker", pet.petId, "break_hammer", "boss");
    expect(res1.success).toBe(true);
    expect(engine.bossState.currentArmor).toBe(5000);
    expect(engine.bossState.phase).toBe("PHASE_1_ARMOR");

    // Reset cooldown for test
    pet.skillCooldowns["break_hammer"] = 0;

    // Attack 2: Break remaining 5,000 armor -> Armor reaches 0
    const res2 = engine.executePlayerAction("player_breaker", pet.petId, "break_hammer", "boss");
    expect(res2.success).toBe(true);
    expect(engine.bossState.currentArmor).toBe(0);
    expect(engine.bossState.phase).toBe("PHASE_2_WEAK_POINT");
    // Defense halved in weak point
    expect(engine.bossState.activeDef).toBe(Math.floor(engine.bossState.baseDef * 0.5));
  });

  it("transitions to PHASE_3_BOSS_ULTIMATE when HP drops below 50% in Weak Point phase", () => {
    const engine = new WorldBossEngine({
      maxHp: 10000,
      maxArmor: 0, // start with broken armor
    });
    engine.bossState.phase = "PHASE_2_WEAK_POINT";

    const pet = createTestPet("player_dps");
    engine.registerPet(pet);

    // Directly drop HP below 50%
    engine.bossState.currentHp = 4500;
    const nextPhase = engine.checkPhaseTransitions();

    expect(nextPhase).toBe("PHASE_3_BOSS_ULTIMATE");
    expect(engine.bossState.telegraphedAttack).toBeDefined();
    expect(engine.bossState.telegraphedAttack?.isAoe).toBe(true);
  });

  it("triggers DEFEATED and settles rewards when boss HP reaches 0", () => {
    const engine = new WorldBossEngine({
      maxHp: 1000,
      maxArmor: 0,
    });
    engine.bossState.phase = "PHASE_2_WEAK_POINT";

    const pet1 = createTestPet("player_hero");
    const pet2 = createTestPet("player_afk");
    engine.registerPet(pet1);
    engine.registerPet(pet2);

    // Player 1 performs 3 actions (qualifies for rewards)
    engine.executePlayerAction("player_hero", pet1.petId, "strike", "boss");
    engine.executePlayerAction("player_hero", pet1.petId, "strike", "boss");
    engine.executePlayerAction("player_hero", pet1.petId, "strike", "boss");

    // Player 2 performs 0 actions (disqualified by Anti-AFK)

    // Boss HP drops to 0
    engine.bossState.currentHp = 0;
    engine.checkPhaseTransitions();

    expect(engine.bossState.phase).toBe("DEFEATED");
    expect(engine.rewardsCommitted).toBe(true);
    expect(engine.rewards.length).toBe(2);

    // Check Player 1 reward (Rank 1, Eligible)
    const rewardHero = engine.rewards.find((r) => r.playerId === "player_hero");
    expect(rewardHero?.isEligible).toBe(true);
    expect(rewardHero?.gold).toBeGreaterThan(500);
    expect(rewardHero?.rank).toBe(1);

    // Check Player 2 reward (Disqualified by Anti-AFK)
    const rewardAfk = engine.rewards.find((r) => r.playerId === "player_afk");
    expect(rewardAfk?.isEligible).toBe(false);
    expect(rewardAfk?.gold).toBe(0);
    expect(rewardAfk?.exp).toBe(0);
  });

  it("calculates composite score rewarding support actions (shields, heals, breaks)", () => {
    const engine = new WorldBossEngine();
    const healer = createTestPet("player_healer");
    engine.registerPet(healer);

    // Damage pet inside engine so it can receive healing
    const registeredPet = engine.pets.get(healer.petId)!;
    registeredPet.currentHp = 1000;

    engine.executePlayerAction("player_healer", healer.petId, "heal_light", "boss");
    engine.executePlayerAction("player_healer", healer.petId, "shield_wall", "boss");

    const contribution = engine.contributions.get("player_healer");
    expect(contribution?.healingDone).toBeGreaterThan(0);
    expect(contribution?.shieldProvided).toBeGreaterThan(0);
    expect(contribution?.supportPoints).toBe(100); // 50 per support action
    expect(contribution?.compositeScore).toBeGreaterThan(0);
  });

  it("recharges energy and decrements cooldowns when advancing turns", () => {
    const engine = new WorldBossEngine();
    const pet = createTestPet("player_test");
    engine.registerPet(pet);

    const registeredPet = engine.pets.get(pet.petId)!;
    registeredPet.currentEnergy = 50;
    registeredPet.skillCooldowns["heal_light"] = 2;

    engine.advanceTurn();

    expect(registeredPet.currentEnergy).toBe(60); // +10 energy per turn
    expect(registeredPet.skillCooldowns["heal_light"]).toBe(1); // 2 -> 1
  });
});
