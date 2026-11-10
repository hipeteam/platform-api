import { buildServer } from "./server.js";
import { logger } from "./logger.js";

async function main() {
  const server = buildServer();

  // Signal traps for graceful shutdown (SIGTERM for Render Free, SIGINT for local dev)
  const shutdown = async (signal: string) => {
    logger.info({ signal }, "Received shutdown signal");
    try {
      await server.stop();
      process.exit(0);
    } catch (err) {
      logger.error({ err }, "Error during graceful shutdown");
      process.exit(1);
    }
  };

  process.on("SIGTERM", () => shutdown("SIGTERM"));
  process.on("SIGINT", () => shutdown("SIGINT"));

  process.on("unhandledRejection", (reason) => {
    logger.error({ reason }, "Unhandled Promise rejection in realtime process");
  });

  process.on("uncaughtException", (err) => {
    logger.fatal({ err }, "Uncaught Exception in realtime process");
    process.exit(1);
  });

  await server.start();
}

main().catch((err) => {
  logger.fatal({ err }, "Fatal startup error");
  process.exit(1);
});
