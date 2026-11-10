import { describe, it, expect, vi } from "vitest";
import { SchedulerManager } from "../../src/scheduler/scheduler-manager.js";
import { WakeManager } from "../../src/scheduler/wake-manager.js";
import type { EventSchedule } from "../../src/scheduler/types.js";

describe("SchedulerManager Unit Tests", () => {
  const wakeManager = new WakeManager();
  const testSchedule: EventSchedule = {
    id: "world_boss_test",
    name: "Test World Boss Raid",
    eventType: "WORLD_BOSS",
    startsAt: "2026-11-03T19:00:00.000+07:00",
    endsAt: "2026-11-03T20:00:00.000+07:00",
    timezone: "Asia/Ho_Chi_Minh",
    enabled: true,
  };

  it("creates its example schedule using the configured local calendar date", () => {
    const scheduler = new SchedulerManager(wakeManager);
    const schedule = scheduler.getSchedules()[0];
    const timezone = "Asia/Ho_Chi_Minh";
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      hourCycle: "h23",
    }).formatToParts(new Date(schedule.startsAt));
    const values = Object.fromEntries(parts.map(({ type, value }) => [type, value]));

    expect(values.hour).toBe("19");
    expect(schedule.timezone).toBe(timezone);
  });

  it("correctly identifies wake lead window (startsAt - 5 mins)", () => {
    const scheduler = new SchedulerManager(wakeManager);
    scheduler.addSchedule(testSchedule);

    // 18:55:00 UTC+7 (exactly 5 mins before 19:00)
    const leadTime = new Date("2026-11-03T18:55:00.000+07:00");
    const evalLead = scheduler.evaluateEventWindow(testSchedule, leadTime);

    expect(evalLead.isWakeLead).toBe(true);
    expect(evalLead.isActiveEvent).toBe(false);
    expect(evalLead.isEligibleForKeepalive).toBe(true);
  });

  it("correctly identifies active event window (19:00 - 20:00)", () => {
    const scheduler = new SchedulerManager(wakeManager);
    scheduler.addSchedule(testSchedule);

    // 19:30:00 UTC+7 (mid-event)
    const midTime = new Date("2026-11-03T19:30:00.000+07:00");
    const evalMid = scheduler.evaluateEventWindow(testSchedule, midTime);

    expect(evalMid.isWakeLead).toBe(false);
    expect(evalMid.isActiveEvent).toBe(true);
    expect(evalMid.isEligibleForKeepalive).toBe(true);
  });

  it("correctly identifies off-schedule window (no keepalive outside event window)", () => {
    const scheduler = new SchedulerManager(wakeManager);
    scheduler.addSchedule(testSchedule);

    // 14:00:00 UTC+7 (afternoon, hours before event)
    const offTime = new Date("2026-11-03T14:00:00.000+07:00");
    const evalOff = scheduler.evaluateEventWindow(testSchedule, offTime);

    expect(evalOff.isWakeLead).toBe(false);
    expect(evalOff.isActiveEvent).toBe(false);
    expect(evalOff.isEligibleForKeepalive).toBe(false);
  });

  it("returns OFF_SCHEDULE when scheduler triggers outside event window under ON_DEMAND mode", async () => {
    const scheduler = new SchedulerManager(wakeManager);
    scheduler.addSchedule(testSchedule);

    const probeSpy = vi.spyOn(wakeManager, "probeHealth").mockResolvedValue(true);

    // 14:00:00 UTC+7
    const offTime = new Date("2026-11-03T14:00:00.000+07:00");
    const res = await scheduler.handleSchedulerTrigger(offTime);

    expect(res.status).toBe("OFF_SCHEDULE");
    // Verified: No keep-alive probe sent when off-schedule
    expect(probeSpy).not.toHaveBeenCalled();
  });

  it("deduplicates triggers if called twice within keep-alive interval", async () => {
    const scheduler = new SchedulerManager(wakeManager);
    scheduler.addSchedule(testSchedule);

    vi.spyOn(wakeManager, "probeHealth").mockResolvedValue(true);

    // First trigger at 18:55 UTC+7
    const t1 = new Date("2026-11-03T18:55:00.000+07:00");
    const res1 = await scheduler.handleSchedulerTrigger(t1);
    expect(res1.status).toBe("SUCCESS");

    // Second trigger 2 minutes later at 18:57 UTC+7 (less than 10-min interval)
    const t2 = new Date("2026-11-03T18:57:00.000+07:00");
    const res2 = await scheduler.handleSchedulerTrigger(t2);
    expect(res2.status).toBe("SKIPPED_DUPLICATE");
  });
});
