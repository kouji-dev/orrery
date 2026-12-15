// Welcome's "Views that need your OK": the shipped views the host lists as `offered` (extensions.rs `offered`), each as
// the Row Add-ons' Consent takes. Pure, with only a type import: `node --test` runs it as it is (welcome-offer.test.ts).
import type { Row } from "app/extensions.js";

/** What `offered` holds for one extension: `describe`'s fields, `requires` as the consent reads it. */
interface Offered {
  id: string;
  title?: string;
  description?: string;
  version?: string;
  kinds?: { workspace?: boolean; agent?: boolean };
  requires?: { aspect: string; scope: unknown }[];
  runtime?: string;
  dir?: string;
}

/**
 * The offered rows, minus `starters` (a view already listed under "Views to add" is shown there alone). A reply with no
 * `offered` list gives none.
 */
export function offeredRows(reply: unknown, starters: readonly string[]): Row[] {
  const list = (reply as { offered?: unknown } | null | undefined)?.offered;
  if (!Array.isArray(list)) return [];
  return (list as Offered[])
    .filter((o) => o && typeof o.id === "string" && !starters.includes(o.id))
    .map((o) => ({
      id: o.id,
      title: o.title || o.id,
      description: o.description ?? "",
      version: o.version ?? "",
      workspace: !!o.kinds?.workspace,
      agent: !!o.kinds?.agent,
      installed: false,
      update: false,
      dev: false,
      adds: "view",
      requires: o.requires ?? [],
      current: o.version ?? "",
      kinds: [],
      keywords: [],
      author: "",
      updated: "",
      added: "",
      loaded: null,
      builtin: false,
      dir: o.dir ?? "",
      runtime: o.runtime ?? "",
      source: "",
      npm: "",
      capabilities: [],
    }));
}
