import pino from "pino";
import { config } from "./config/index.js";

export const logger = pino({
  level: config.logLevel,
  redact: {
    paths: [
      "req.headers.authorization",
      "req.headers['x-admin-key']",
      "req.headers['x-scheduler-secret']",
      "ticket",
      "password",
      "token",
      "secret",
      "*.ticket",
      "*.secret",
      "*.token",
    ],
    remove: true,
  },
  base: {
    service: "realtime",
    version: config.version,
    env: config.nodeEnv,
  },
  timestamp: pino.stdTimeFunctions.isoTime,
});
