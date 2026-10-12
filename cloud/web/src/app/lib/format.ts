/** Money, time and plural formatting. Pure. */

const SYMBOL: Record<string, string> = { EUR: "€", USD: "$", GBP: "£" };

/** `835, "EUR"` → `€8.35`; whole amounts drop the cents (`900` → `€9`). */
export function money(cents: number, currency = "EUR"): string {
  const sym = SYMBOL[currency.toUpperCase()] ?? `${currency.toUpperCase()} `;
  const whole = cents % 100 === 0;
  const n = (cents / 100).toFixed(whole ? 0 : 2);
  return `${sym}${n}`;
}

/** `€8.35/mo`. */
export function monthly(cents: number, currency = "EUR"): string {
  return `${money(cents, currency)}/mo`;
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
