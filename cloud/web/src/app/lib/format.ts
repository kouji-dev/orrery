/** Money, time and plural formatting. Pure. */

import type { DisplayMoney } from "../api/types";

/** The server's symbols (cloud/server/src/currency.rs). */
const SYMBOL: Record<string, string> = { EUR: "€", USD: "$", GBP: "£", CHF: "CHF ", CAD: "CA$", JPY: "¥" };

/** `835, "EUR"` → `€8.35`; whole amounts drop the cents (`900` → `€9`). JPY has no minor unit. */
export function money(cents: number, currency = "EUR"): string {
  const code = currency.toUpperCase();
  const sym = SYMBOL[code] ?? `${code} `;
  if (code === "JPY") return `${sym}${Math.round(cents)}`;
  const whole = cents % 100 === 0;
  const n = (cents / 100).toFixed(whole ? 0 : 2);
  return `${sym}${n}`;
}

/** `€8.35/mo`. */
export function monthly(cents: number, currency = "EUR"): string {
  return `${money(cents, currency)}/mo`;
}

/**
 * A price as the server shows it in the person's currency: `$9.02`, with `≈`
 * when converted (billing stays in EUR). Falls back to the stored EUR amount.
 */
export function shown(d: DisplayMoney | null | undefined, eurCents: number, eurCurrency = "EUR"): string {
  if (!d) return money(eurCents, eurCurrency);
  return `${d.approximate ? "≈" : ""}${money(d.cents, d.currency)}`;
}

/** `shown(…)/mo`. */
export function shownMonthly(d: DisplayMoney | null | undefined, eurCents: number, eurCurrency = "EUR"): string {
  return `${shown(d, eurCents, eurCurrency)}/mo`;
}

/** `3h 12m`, `2d 4h`, for uptime. */
export function duration(s: number | null | undefined): string {
  if (s == null) return "—";
  if (s < 60) return `${Math.floor(s)}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
  return `${Math.floor(s / 86400)}d ${Math.floor((s % 86400) / 3600)}h`;
}

/** Seconds since `at` (epoch seconds) as the prototype writes it: `now`, `40s`, `18m`, `3h`, `2d`. */
export function ago(at: number | null | undefined, now: number = Date.now() / 1000): string {
  if (at == null) return "—";
  const s = Math.max(0, Math.floor(now - at));
  if (s < 10) return "now";
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

/** `1 instance`, `2 instances`. */
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** `2026-11-01` → `Nov 1`. */
export function shortDate(iso: string): string {
  const d = new Date(`${iso}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });
}
