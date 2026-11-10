import type { FastifyPluginAsync } from "fastify";
import { config } from "../config/index.js";
import type { ConnectionManager } from "../websocket/connection-manager.js";

export const healthRoutes: FastifyPluginAsync<{ connectionManager: ConnectionManager }> = async (
  fastify,
  opts
) => {
  const { connectionManager } = opts;

  // Liveness Probe
  fastify.get("/health", async () => {
    return {
      status: "ok",
      timestamp: new Date().toISOString(),
      service: "realtime",
    };
  });

  // Readiness Probe
  fastify.get("/ready", async (_req, reply) => {
    if (connectionManager.getIsDraining()) {
      return reply.status(503).send({
        status: "draining",
        ready: false,
        timestamp: new Date().toISOString(),
      });
    }

    return {
      status: "ready",
      ready: true,
      timestamp: new Date().toISOString(),
      activeConnections: connectionManager.getActiveConnectionCount(),
    };
  });

  // Version Endpoint
  fastify.get("/version", async () => {
    return {
      version: config.version,
      protocolVersion: config.protocolVersion,
      environment: config.nodeEnv,
      timestamp: new Date().toISOString(),
    };
  });

  // Protected Metrics Endpoint
  fastify.get("/metrics", async (req, reply) => {
    const adminKey = req.headers["x-admin-key"] || req.headers["authorization"]?.replace("Bearer ", "");
    if (adminKey !== config.adminApiKey) {
      return reply.status(401).send({ error: "Unauthorized: Invalid admin key" });
    }

    const memoryUsage = process.memoryUsage();
    return {
      uptimeSeconds: Math.floor(process.uptime()),
      activeConnections: connectionManager.getActiveConnectionCount(),
      isDraining: connectionManager.getIsDraining(),
      memory: {
        rssMb: Math.round((memoryUsage.rss / 1024 / 1024) * 100) / 100,
        heapUsedMb: Math.round((memoryUsage.heapUsed / 1024 / 1024) * 100) / 100,
        heapTotalMb: Math.round((memoryUsage.heapTotal / 1024 / 1024) * 100) / 100,
      },
      timestamp: new Date().toISOString(),
    };
  });

  // Admin Drain Toggle Endpoint
  fastify.post<{ Body: { drain: boolean } }>("/admin/drain", async (req, reply) => {
    const adminKey = req.headers["x-admin-key"] || req.headers["authorization"]?.replace("Bearer ", "");
    if (adminKey !== config.adminApiKey) {
      return reply.status(401).send({ error: "Unauthorized: Invalid admin key" });
    }

    const drain = Boolean(req.body?.drain);
    connectionManager.setDraining(drain);
    return {
      success: true,
      isDraining: connectionManager.getIsDraining(),
      activeConnections: connectionManager.getActiveConnectionCount(),
    };
  });
};
