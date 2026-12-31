// The local machine's id and how a machine is named on screen (audit A16). Imports nothing, so `node --test` loads it.

/**
 * The local machine's id: a tab's `machine`, the node's wire, `machines()` of the host (`machines.rs` `LOCAL`).
 * Persisted and compared, never shown as is: text goes through `machineLabel`.
 */
export const LOCAL = "this computer";

/** A machine as a person reads it: the local one as `this computer`, another by its name. */
export const machineLabel = (id: string): string => (id === LOCAL ? "this computer" : id);

/**
 * Whether a tab's terminal is the one a machine's list names. An older node numbers its terminals from 1 at each start,
 * so the id alone can be another agent's: when it started has to match too, and not known is no.
 */
export const sameTerminal = (tab: { terminal: string; started?: number }, row: { terminal: string; started?: number }): boolean =>
  tab.terminal === row.terminal && tab.started !== undefined && tab.started === row.started;

/** The sessions whose terminals are gone when `machine` is back: `alpha and beta stopped while devbox was away…`. */
export function stoppedAway(machine: string, names: string[]): string {
  const who = names.length > 3 ? `${names.length} sessions` : names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}` : names[0];
  return `${who} stopped while ${machine} was away: press Start to open ${names.length > 1 ? "them" : "it"} again.`;
}
