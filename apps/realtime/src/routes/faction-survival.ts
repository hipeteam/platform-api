import type { FastifyPluginAsync } from "fastify";
import type { WebSocket } from "ws";
import {
  defaultFactionSurvivalRoomManager,
  FactionSurvivalRoomManager,
} from "../rooms/faction-survival/faction-survival-room-manager.js";
import { logger } from "../logger.js";

export const factionSurvivalRoutes: FastifyPluginAsync<{
  roomManager?: FactionSurvivalRoomManager;
}> = async (fastify, opts) => {
  const roomManager = opts.roomManager ?? defaultFactionSurvivalRoomManager;

  fastify.get(
    "/api/realtime/games/faction-survival/ws",
    { websocket: true },
    (rawSocketOrStream: any, request) => {
      const socket: WebSocket = rawSocketOrStream.socket ?? rawSocketOrStream;
      roomManager.registerConnection(socket);

      socket.on("message", (data: Buffer) => {
        try {
          roomManager.handleMessage(socket, data);
        } catch (error) {
          logger.error({ err: error, ip: request.ip }, "Faction Survival message handler failed");
          socket.close(1011, "Internal server error");
        }
      });

      socket.on("close", () => roomManager.handleDisconnect(socket));
      socket.on("error", (error: Error) => {
        logger.warn({ err: error, ip: request.ip }, "Faction Survival WebSocket error");
        roomManager.handleDisconnect(socket);
      });
    }
  );
};
