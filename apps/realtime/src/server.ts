import fastify, { FastifyInstance } from "fastify";
import fastifyWebsocket from "@fastify/websocket";
import crypto from "crypto";
import { logger } from "./logger.js";
import { config } from "./config/index.js";
import { ConnectionManager } from "./websocket/connection-manager.js";
import { RoomManager, defaultRoomManager } from "./rooms/room-manager.js";
import { healthRoutes } from "./routes/health.js";
import { wakeRoutes } from "./routes/wake.js";
import { schedulerRoutes } from "./routes/scheduler.js";
import { factionSurvivalRoutes } from "./routes/faction-survival.js";
import {
  defaultFactionSurvivalRoomManager,
  FactionSurvivalRoomManager,
} from "./rooms/faction-survival/faction-survival-room-manager.js";

export interface ServerInstance {
  app: FastifyInstance;
  connectionManager: ConnectionManager;
  roomManager: RoomManager;
  factionSurvivalRoomManager: FactionSurvivalRoomManager;
  start: () => Promise<string>;
  stop: () => Promise<void>;
}

export function buildServer(
  customConnectionManager?: ConnectionManager,
  customRoomManager?: RoomManager,
  customFactionSurvivalRoomManager?: FactionSurvivalRoomManager
): ServerInstance {
  const roomManager = customRoomManager || defaultRoomManager;
  const connectionManager =
    customConnectionManager || new ConnectionManager(undefined, roomManager);
  const factionSurvivalRoomManager =
    customFactionSurvivalRoomManager || defaultFactionSurvivalRoomManager;

  const app = fastify({
    logger: false, // We use custom pino instance for unified formatting and redaction
    disableRequestLogging: config.nodeEnv === "test",
  });

  // Register WebSocket plugin
  app.register(fastifyWebsocket, {
    options: {
      maxPayload: config.maxPayloadBytes,
    },
  });

  // Register HTTP Routes
  app.register(healthRoutes, { connectionManager });
  app.register(wakeRoutes);
  app.register(schedulerRoutes);
  app.register(factionSurvivalRoutes, { roomManager: factionSurvivalRoomManager });

  // Register WebSocket Endpoint: /ws
  app.register(async function (fastifyInstance) {
    fastifyInstance.get("/ws", { websocket: true }, (rawSocketOrConn: any, req) => {
      const socket: any = rawSocketOrConn.socket || rawSocketOrConn;
      const connectionId = crypto.randomUUID();

      const client = connectionManager.registerConnection(connectionId, socket);

      socket.on("message", (data: Buffer) => {
        try {
          connectionManager.handleInboundData(connectionId, data);
        } catch (err) {
          logger.error({ err, connectionId }, "Unhandled error processing websocket message");
        }
      });

      socket.on("close", (code: number, reason: Buffer) => {
        logger.debug(
          { connectionId, code, reason: reason.toString() },
          "WebSocket connection closed"
        );
        connectionManager.unregisterConnection(connectionId);
      });

      socket.on("error", (err: Error) => {
        logger.error({ err, connectionId }, "WebSocket error occurred");
        connectionManager.unregisterConnection(connectionId);
      });
    });
  });

  const start = async (): Promise<string> => {
    try {
      await roomManager.performStartupRecovery();
      const address = await app.listen({
        port: config.port,
        host: config.host,
      });
      logger.info(
        { address, port: config.port, host: config.host, env: config.nodeEnv },
        "Realtime server listening"
      );
      return address;
    } catch (err) {
      logger.fatal({ err }, "Failed to start server");
      throw err;
    }
  };

  const stop = async (): Promise<void> => {
    logger.info("Graceful shutdown initiated: draining connections...");
    connectionManager.setDraining(true);
    connectionManager.shutdown();
    factionSurvivalRoomManager.shutdown();
    roomManager.shutdown();
    await app.close();
    logger.info("Realtime server closed cleanly");
  };

  return {
    app,
    connectionManager,
    roomManager,
    factionSurvivalRoomManager,
    start,
    stop,
  };
}
