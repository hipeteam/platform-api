import crypto from "crypto";
import { logger } from "../logger.js";
import { config } from "../config/index.js";
import { WakeManager, defaultWakeManager } from "./wake-manager.js";
import type { EventSchedule, SchedulerRunRecord } from "./types.js";

export class SchedulerManager {
  private wakeManager: WakeManager;
  private schedules: EventSchedule[] = [];
  private runHistory: SchedulerRunRecord[] = [];
  private lastExecutionBySchedule = new Map<string, number>();

  constructor(wakeManager = defaultWakeManager) {
    this.wakeManager = wakeManager;
    this.seedDefaultSchedules();
  }

  /**
   * Seed development or configured schedules.
   */
  private seedDefaultSchedules(): void {
    // Example: Daily World Boss at 19:00 - 20:00 in the configured timezone.
    const now = new Date();
    const todayParts = new Intl.DateTimeFormat("en-US", {
      timeZone: config.appTimezone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    }).formatToParts(now);
    const part = (type: Intl.DateTimeFormatPartTypes) =>
      todayParts.find((item) => item.type === type)?.value;
    const year = Number(part("year"));
    const month = Number(part("month"));
    const day = Number(part("day"));
    const startsAt = zonedLocalTimeToUtc(year, month, day, 19, config.appTimezone);
    const endsAt = zonedLocalTimeToUtc(year, month, day, 20, config.appTimezone);
    this.schedules.push({
      id: "world_boss_daily_evening",
      name: "Daily Evening World Boss Raid",
      eventType: "WORLD_BOSS",
      startsAt: startsAt.toISOString(),
      endsAt: endsAt.toISOString(),
      timezone: config.appTimezone,
      enabled: true,
    });
  }

  public getSchedules(): EventSchedule[] {
    return [...this.schedules];
  }

  public addSchedule(schedule: EventSchedule): void {
    this.schedules = this.schedules.filter((s) => s.id !== schedule.id);
    this.schedules.push(schedule);
    logger.info({ scheduleId: schedule.id, name: schedule.name }, "Event schedule added/updated");
  }

  /**
   * Check if a given date/time falls within the wake window or active event window.
   */
  public evaluateEventWindow(
    schedule: EventSchedule,
    currentDate = new Date()
  ): { isWakeLead: boolean; isActiveEvent: boolean; isEligibleForKeepalive: boolean } {
    if (!schedule.enabled) {
      return { isWakeLead: false, isActiveEvent: false, isEligibleForKeepalive: false };
    }

    const nowMs = currentDate.getTime();
    const startsAtMs = new Date(schedule.startsAt).getTime();
    const endsAtMs = new Date(schedule.endsAt).getTime();

    const wakeLeadMs = config.worldBossWakeLeadSeconds * 1000; // 300s = 5 mins
    const graceMs = config.worldBossGracePeriodSeconds * 1000;   // 300s = 5 mins

    // Wake lead window: [startsAt - 5m, startsAt]
    const isWakeLead = nowMs >= startsAtMs - wakeLeadMs && nowMs < startsAtMs;

    // Active event window: [startsAt, endsAt]
    const isActiveEvent = nowMs >= startsAtMs && nowMs <= endsAtMs;

    // Total keep-alive window: [startsAt - 5m, endsAt + 5m]
    const isEligibleForKeepalive = nowMs >= startsAtMs - wakeLeadMs && nowMs <= endsAtMs + graceMs;

    return {
      isWakeLead,
      isActiveEvent,
      isEligibleForKeepalive,
    };
  }

  /**
   * Find any currently active or upcoming (within wake lead) World Boss schedule.
   */
  public getActiveOrUpcomingEvent(currentDate = new Date()): {
    schedule?: EventSchedule;
    status: "WAKE_LEAD" | "ACTIVE_EVENT" | "NONE";
  } {
    for (const schedule of this.schedules) {
      const evaluation = this.evaluateEventWindow(schedule, currentDate);
      if (evaluation.isActiveEvent) {
        return { schedule, status: "ACTIVE_EVENT" };
      }
      if (evaluation.isWakeLead) {
        return { schedule, status: "WAKE_LEAD" };
      }
    }
    return { status: "NONE" };
  }

  /**
   * Triggered by the external scheduler (e.g. GitHub Actions webhook).
   * Verifies timing, deduplicates executions, and executes health probe to wake Render.
   */
  public async handleSchedulerTrigger(
    currentDate = new Date(),
    overrideScheduleId?: string
  ): Promise<SchedulerRunRecord> {
    const runId = crypto.randomUUID();
    const nowMs = currentDate.getTime();

    // 1. Determine active/relevant schedule
    let targetSchedule: EventSchedule | undefined;
    if (overrideScheduleId) {
      targetSchedule = this.schedules.find((s) => s.id === overrideScheduleId);
    } else {
      const result = this.getActiveOrUpcomingEvent(currentDate);
      targetSchedule = result.schedule;
    }

    // 2. If no event is eligible and mode is not ALWAYS_ON, skip
    if (!targetSchedule) {
      if (config.realtimeMode === "ALWAYS_ON") {
        logger.info({ runId }, "ALWAYS_ON mode: executing keep-alive ping");
        await this.wakeManager.probeHealth();
        return this.recordRun({
          runId,
          triggeredAt: currentDate.toISOString(),
          status: "SUCCESS",
          details: { mode: "ALWAYS_ON" },
        });
      }

      logger.info({ runId }, "Scheduler trigger received outside event window: no keep-alive sent (ON_DEMAND)");
      return this.recordRun({
        runId,
        triggeredAt: currentDate.toISOString(),
        status: "OFF_SCHEDULE",
        details: { message: "No active World Boss event window; sleeping naturally" },
      });
    }

    // 3. Deduplication check: Has a run executed for this schedule within the keep-alive interval?
    const lastRunMs = this.lastExecutionBySchedule.get(targetSchedule.id) || 0;
    const intervalMs = config.worldBossKeepaliveIntervalSeconds * 1000; // e.g. 600s = 10 mins

    // Allow runs if more than intervalMs elapsed or if first run in window
    if (nowMs - lastRunMs < intervalMs && nowMs - lastRunMs > 30000) {
      logger.info(
        { runId, scheduleId: targetSchedule.id, lastRunAgoSec: Math.floor((nowMs - lastRunMs) / 1000) },
        "Deduplication: Scheduler execution skipped (already ran within interval)"
      );
      return this.recordRun({
        runId,
        scheduleId: targetSchedule.id,
        triggeredAt: currentDate.toISOString(),
        status: "SKIPPED_DUPLICATE",
        details: { lastRunAgoSeconds: Math.floor((nowMs - lastRunMs) / 1000) },
      });
    }

    // 4. Execute wake probe
    logger.info(
      { runId, scheduleId: targetSchedule.id, scheduleName: targetSchedule.name },
      "Executing scheduled keep-alive / wake probe for World Boss"
    );
    const isSuccess = await this.wakeManager.probeHealth();

    this.lastExecutionBySchedule.set(targetSchedule.id, nowMs);

    return this.recordRun({
      runId,
      scheduleId: targetSchedule.id,
      triggeredAt: currentDate.toISOString(),
      status: isSuccess ? "SUCCESS" : "FAILED",
      details: {
        isTargetHealthy: isSuccess,
        eventStatus: this.evaluateEventWindow(targetSchedule, currentDate),
      },
    });
  }

  private recordRun(record: SchedulerRunRecord): SchedulerRunRecord {
    this.runHistory.unshift(record);
    if (this.runHistory.length > 100) {
      this.runHistory.pop();
    }
    return record;
  }

  public getRunHistory(): SchedulerRunRecord[] {
    return [...this.runHistory];
  }
}

export const defaultSchedulerManager = new SchedulerManager();

function zonedLocalTimeToUtc(
  year: number,
  month: number,
  day: number,
  hour: number,
  timeZone: string
): Date {
  const localAsUtc = Date.UTC(year, month - 1, day, hour);
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  }).formatToParts(new Date(localAsUtc));
  const value = (type: Intl.DateTimeFormatPartTypes) =>
    Number(parts.find((item) => item.type === type)?.value);
  const zonedAsUtc = Date.UTC(
    value("year"),
    value("month") - 1,
    value("day"),
    value("hour"),
    value("minute"),
    value("second")
  );
  return new Date(localAsUtc - (zonedAsUtc - localAsUtc));
}
