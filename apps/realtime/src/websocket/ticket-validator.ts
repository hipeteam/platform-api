import crypto from "crypto";
import { config } from "../config/index.js";
import { ErrorCode } from "../protocol/errors.js";

export interface ConnectionTicketPayload {
  ticketId: string;
  playerId: string;
  roomId: string;
  expiresAt: number; // unix timestamp ms
  nonce: string;
  gameId?: string;
  protocolVersion?: number;
}

export interface TicketValidationResult {
  valid: boolean;
  errorCode?: ErrorCode;
  errorMessage?: string;
  payload?: ConnectionTicketPayload;
}

export class TicketValidator {
  private usedNonces = new Set<string>();
  private secret: string;

  constructor(secret = config.ticketSecret) {
    this.secret = secret;
    // Periodically clean up old nonces (every 5 minutes)
    setInterval(() => {
      this.usedNonces.clear();
    }, 5 * 60 * 1000).unref();
  }

  /**
   * Helper to generate a signed ticket (used by control plane and integration tests).
   * Format: base64(json).hmac
   */
  public generateTicket(payload: Omit<ConnectionTicketPayload, "nonce"> & { nonce?: string }): string {
    const fullPayload: ConnectionTicketPayload = {
      ...payload,
      nonce: payload.nonce || crypto.randomUUID(),
    };
    const encodedPayload = Buffer.from(JSON.stringify(fullPayload)).toString("base64url");
    const signature = crypto
      .createHmac("sha256", this.secret)
      .update(encodedPayload)
      .digest("base64url");
    return `${encodedPayload}.${signature}`;
  }

  /**
   * Validates a signed ticket string.
   */
  public validateTicket(token: string, expectedRoomId?: string, expectedGameId?: string): TicketValidationResult {
    const parts = token.split(".");
    if (parts.length !== 2) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_INVALID,
        errorMessage: "Malformed ticket structure",
      };
    }

    const [encodedPayload, signature] = parts;

    // Verify HMAC signature with timing-safe comparison
    const expectedSignature = crypto
      .createHmac("sha256", this.secret)
      .update(encodedPayload)
      .digest("base64url");

    const sigBuffer = Buffer.from(signature);
    const expectedBuffer = Buffer.from(expectedSignature);

    if (
      sigBuffer.length !== expectedBuffer.length ||
      !crypto.timingSafeEqual(sigBuffer, expectedBuffer)
    ) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_INVALID,
        errorMessage: "Invalid ticket signature",
      };
    }

    let payload: ConnectionTicketPayload;
    try {
      payload = JSON.parse(Buffer.from(encodedPayload, "base64url").toString("utf8"));
    } catch {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_INVALID,
        errorMessage: "Invalid ticket payload encoding",
      };
    }

    // Check expiration
    if (Date.now() > payload.expiresAt) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_EXPIRED,
        errorMessage: "Ticket has expired",
      };
    }

    // Check single-use nonce replay
    if (this.usedNonces.has(payload.nonce)) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_ALREADY_USED,
        errorMessage: "Ticket has already been consumed",
      };
    }

    // Check room scoping if requested
    if (expectedRoomId && payload.roomId !== expectedRoomId) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_INVALID,
        errorMessage: `Ticket room mismatch: scoped for ${payload.roomId}, attempted ${expectedRoomId}`,
      };
    }

    // Check game scoping if requested
    if (expectedGameId && payload.gameId !== expectedGameId) {
      return {
        valid: false,
        errorCode: ErrorCode.TICKET_INVALID,
        errorMessage: `Ticket game mismatch: scoped for ${payload.gameId || "unspecified"}, attempted ${expectedGameId}`,
      };
    }

    // Mark nonce as consumed
    this.usedNonces.add(payload.nonce);

    return {
      valid: true,
      payload,
    };
  }
}

export const defaultTicketValidator = new TicketValidator();
