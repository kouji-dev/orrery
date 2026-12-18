// The local machine's id and how a machine is named on screen (audit A16). Imports nothing, so `node --test` loads it.

/**
 * The local machine's id: a tab's `machine`, the node's wire, `machines()` of the host (`machines.rs` `LOCAL`).
 * Persisted and compared, never shown as is: text goes through `machineLabel`.
 */
export const LOCAL = "this computer";

/** A machine as a person reads it: the local one as `this computer`, another by its name. */
export const machineLabel = (id: string): string => (id === LOCAL ? "this computer" : id);
