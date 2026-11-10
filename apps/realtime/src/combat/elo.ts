import type { PvPRatingChange } from "./pvp-types.js";

export const DEFAULT_ELO_K_FACTOR = 32;
export const DEFAULT_BASE_RATING = 1000;

export class EloCalculator {
  /**
   * Calculates new Elo ratings for Player A and Player B.
   * scoreA: 1 for Win, 0 for Loss, 0.5 for Draw.
   */
  public static calculateRatingChanges(
    playerAId: string,
    ratingA: number,
    playerBId: string,
    ratingB: number,
    scoreA: number,
    kFactor = DEFAULT_ELO_K_FACTOR
  ): { changeA: PvPRatingChange; changeB: PvPRatingChange } {
    // Expected scores
    const expectedA = 1 / (1 + Math.pow(10, (ratingB - ratingA) / 400));
    const expectedB = 1 - expectedA;

    const scoreB = 1 - scoreA;

    const deltaA = Math.round(kFactor * (scoreA - expectedA));
    const deltaB = Math.round(kFactor * (scoreB - expectedB));

    const newRatingA = Math.max(0, ratingA + deltaA);
    const newRatingB = Math.max(0, ratingB + deltaB);

    return {
      changeA: {
        playerId: playerAId,
        previousRating: ratingA,
        newRating: newRatingA,
        delta: deltaA,
      },
      changeB: {
        playerId: playerBId,
        previousRating: ratingB,
        newRating: newRatingB,
        delta: deltaB,
      },
    };
  }

  /**
   * Annulled match calculation: 0 rating adjustment for both players (Confirmed Beta Option B).
   */
  public static calculateAnnulment(
    playerAId: string,
    ratingA: number,
    playerBId: string,
    ratingB: number
  ): { changeA: PvPRatingChange; changeB: PvPRatingChange } {
    return {
      changeA: {
        playerId: playerAId,
        previousRating: ratingA,
        newRating: ratingA,
        delta: 0,
      },
      changeB: {
        playerId: playerBId,
        previousRating: ratingB,
        newRating: ratingB,
        delta: 0,
      },
    };
  }
}
