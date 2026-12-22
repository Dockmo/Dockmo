// Reconnect delays: 0.5 s, 1 s, 2 s, 4 s ... capped at 15 s, with +-20 % jitter
// so several phones don't all retry at the same instant.

export const BACKOFF_MIN_MS = 500;
export const BACKOFF_MAX_MS = 15_000;

export function backoffDelay(attempt: number, random: () => number = Math.random): number {
  const base = Math.min(BACKOFF_MAX_MS, BACKOFF_MIN_MS * 2 ** Math.max(0, attempt));
  const jitter = 1 + (random() * 0.4 - 0.2);
  return Math.round(Math.min(BACKOFF_MAX_MS, base * jitter));
}
