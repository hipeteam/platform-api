import type { FastifyPluginAsync } from "fastify";
import { WakeManager, defaultWakeManager } from "../scheduler/wake-manager.js";

export const wakeRoutes: FastifyPluginAsync<{ wakeManager?: WakeManager }> = async (
  fastify,
  opts
) => {
  const wakeManager = opts.wakeManager || defaultWakeManager;

  // Client / Control Plane Wake Endpoint
  fastify.post("/api/realtime/wake", async (req, reply) => {
    const result = await wakeManager.handleWakeRequest(req.ip);

    if (result.status === "READY") {
      return reply.status(200).send(result);
    }

    if (result.status === "WAKING_UP") {
      return reply.status(202).send(result);
    }

    if (result.status === "RATE_LIMITED") {
      return reply.status(429).send(result);
    }

    // UNAVAILABLE or UNKNOWN
    return reply.status(503).send(result);
  });
};
