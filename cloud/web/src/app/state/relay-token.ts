import { Injectable, InjectionToken, inject } from "@angular/core";

import { CloudApi, errorText } from "../api/cloud-api";

/** Where the web chat used to keep an account-wide client token, per account (before relay tickets). */
export const LEGACY_TOKEN_KEY = "orrery.cloud.relay-token";

/** A ticket is not handed out in its last seconds: the socket must open before it runs out. */
export const TICKET_MARGIN_MS = 10_000;

/** The clock, swappable in specs. */
export const RELAY_CLOCK = new InjectionToken<() => number>("RELAY_CLOCK", {
  providedIn: "root",
  factory: () => () => Date.now(),
});

/**
 * The tickets this browser's chat presents to the relay.
 *
 * The web session is an HttpOnly cookie the page cannot read, and a browser
 * cannot put a header on a WebSocket, so the chat presents a token in its
 * `Hello` (harness decision 0045 §5). That token is a **relay ticket**
 * (`POST /relay/ticket {machine_id, session_id}`): a client token for one
 * machine and one session that opens a socket for 60 seconds and reaches no
 * API route. One per attach, held in memory only (never `localStorage` or
 * `sessionStorage`), reused only while it has more than
 * {@link TICKET_MARGIN_MS} left.
 *
 * Before tickets the chat paired the browser as an account-wide client and
 * kept that token in `localStorage` (security review M2). {@link migrate}
 * drops any such token and revokes it on the server; sign-out also revokes
 * them server-side (`POST /auth/logout`).
 */
@Injectable({ providedIn: "root" })
export class RelayToken {
  private readonly api = inject(CloudApi);
  private readonly clock = inject(RELAY_CLOCK);
  private readonly held = new Map<string, { ticket: string; until: number }>();
  private readonly pending = new Map<string, Promise<string>>();

  /** A ticket for `machine/session`: the held one while it is fresh, else a new one. */
  get(machine: string, session: string): Promise<string> {
    const key = `${machine}/${session}`;
    const h = this.held.get(key);
    if (h && h.until > this.clock()) return Promise.resolve(h.ticket);
    let p = this.pending.get(key);
    if (!p) {
      p = this.mint(machine, session, key).finally(() => this.pending.delete(key));
      this.pending.set(key, p);
    }
    return p;
  }

  /** The relay refused it: drop the held ticket(s) so the next `get` asks for a new one. */
  forget(machine?: string, session?: string): void {
    if (machine === undefined) this.held.clear();
    else this.held.delete(`${machine}/${session ?? ""}`);
  }

  /** Signed out (or the session ended): drop every ticket and any legacy token. */
  async clear(): Promise<void> {
    this.held.clear();
    this.pending.clear();
    await this.migrate();
  }

  /**
   * Drop the account-wide client tokens older versions kept in
   * `localStorage`, revoking each on the server first (best effort: a token
   * already revoked or expired is simply dropped). Returns how many it found.
   */
  async migrate(): Promise<number> {
    const found: [string, string][] = [];
    try {
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k && (k === LEGACY_TOKEN_KEY || k.startsWith(`${LEGACY_TOKEN_KEY}.`))) found.push([k, localStorage.getItem(k) ?? ""]);
      }
      for (const [k] of found) localStorage.removeItem(k);
    } catch {
      return 0;
    }
    await Promise.all(
      found.map(([, token]) =>
        token
          ? this.api.revokeHeldToken(token).catch(() => {
              /* already revoked or expired */
            })
          : Promise.resolve(),
      ),
    );
    return found.length;
  }

  private async mint(machine: string, session: string, key: string): Promise<string> {
    try {
      const t = await this.api.relayTicket(machine, session);
      this.held.set(key, { ticket: t.ticket, until: this.clock() + t.expires_in * 1000 - TICKET_MARGIN_MS });
      return t.ticket;
    } catch (e) {
      throw new Error(`No relay ticket for this session: ${errorText(e)}`, { cause: e });
    }
  }
}
