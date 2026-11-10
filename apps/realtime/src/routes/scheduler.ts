import type { FastifyPluginAsync } from "fastify";
import { config } from "../config/index.js";
import { SchedulerManager, defaultSchedulerManager } from "../scheduler/scheduler-manager.js";
import { WakeManager, defaultWakeManager } from "../scheduler/wake-manager.js";

export const schedulerRoutes: FastifyPluginAsync<{
  schedulerManager?: SchedulerManager;
  wakeManager?: WakeManager;
}> = async (fastify, opts) => {
  const schedulerManager = opts.schedulerManager || defaultSchedulerManager;
  const wakeManager = opts.wakeManager || defaultWakeManager;

  // External Scheduler Webhook (GitHub Actions / External cron)
  // Protected via SCHEDULER_SECRET
  fastify.post("/api/scheduler/event-wake", async (req, reply) => {
    const authHeader = req.headers["authorization"];
    const secretHeader = req.headers["x-scheduler-secret"];
    const token = authHeader?.startsWith("Bearer ") ? authHeader.slice(7) : secretHeader;

    if (token !== config.schedulerSecret) {
      return reply.status(401).send({
        error: "Unauthorized: Invalid scheduler secret",
      });
    }

    const result = await schedulerManager.handleSchedulerTrigger();

    return reply.status(200).send({
      success: true,
      result,
    });
  });

  // Admin Manual Wake Trigger
  // Protected via ADMIN_API_KEY
  fastify.post("/api/admin/wake", async (req, reply) => {
    const adminKey =
      req.headers["x-admin-key"] || req.headers["authorization"]?.replace("Bearer ", "");

    if (adminKey !== config.adminApiKey) {
      return reply.status(401).send({
        error: "Unauthorized: Invalid admin key",
      });
    }

    const result = await wakeManager.adminWake();
    return reply.status(200).send(result);
  });

  // Public / Admin inspection of active schedules and run history
  fastify.get("/api/scheduler/status", async () => {
    const activeOrUpcoming = schedulerManager.getActiveOrUpcomingEvent();
    return {
      mode: config.realtimeMode,
      timezone: config.appTimezone,
      activeEvent: activeOrUpcoming.schedule ? {
        id: activeOrUpcoming.schedule.id,
        name: activeOrUpcoming.schedule.name,
        startsAt: activeOrUpcoming.schedule.startsAt,
        endsAt: activeOrUpcoming.schedule.endsAt,
        status: activeOrUpcoming.status,
      } : null,
      schedules: schedulerManager.getSchedules(),
      recentRuns: schedulerManager.getRunHistory().slice(0, 10),
    };
  });
};
