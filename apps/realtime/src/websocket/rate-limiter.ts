import { config } from "../config/index.js";

export class ConnectionRateLimiter {
  private messageTimestamps: number[] = [];
  private readonly maxRequests: number;
  private readonly windowMs: number;

  constructor(maxRequests = config.maxMessagesPerMinute, windowMs = 60000) {
    this.maxRequests = maxRequests;
    this.windowMs = windowMs;
  }

  /**
   * Returns true if within allowed rate, false if exceeded.
   */
  public checkLimit(): boolean {
    const now = Date.now();
    const windowStart = now - this.windowMs;

    this.messageTimestamps = this.messageTimestamps.filter((ts) => ts > windowStart);

    if (this.messageTimestamps.length >= this.maxRequests) {
      return false;
    }

    this.messageTimestamps.push(now);
    return true;
  }
}
