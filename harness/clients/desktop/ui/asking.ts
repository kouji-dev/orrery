// Questions one after another (the confirm dialog shows one): a question asked while another shows waits its turn,
// so neither caller is left without an answer. No import: `asking.test.ts` runs it under node; `lifecycle.ts` binds it.

export interface Asked {
  /** `ticked`: the dialog's tick, passed on as answered. */
  act: (ticked: boolean) => void;
  no?: () => void;
  /** An agent or an extension asks: it can show under a press the person had begun for something else. */
  caller?: boolean;
  /** When it showed, Unix ms: set here where it can take a press not meant for it. A yes within half a second of it does not count (`Confirm`). */
  since?: number;
}

/**
 * Answers `ask(q)`: shown at once when nothing is, else after the shown one is answered (yes or no). Stamped as they
 * show: a caller's, and one that waited (it takes the place of the one just answered, under a click that may be a
 * double one). A question the person's own press opened takes their yes at once.
 */
export function queueOf<Q extends Asked>(shown: () => Q | null, put: (q: Q) => void): (q: Q) => void {
  const waiting: Q[] = [];
  const stamped = (q: Q): Q => ({ ...q, since: Date.now() });
  const next = () => {
    const n = waiting.shift();
    if (n) put(stamped(n));
  };
  // The next one first: a question its answer asks comes after the ones already waiting.
  return (q) => {
    const wrapped = { ...q, act: (ticked: boolean) => (next(), q.act(ticked)), no: () => (next(), q.no?.()) };
    if (shown()) waiting.push(wrapped);
    else put(q.caller ? stamped(wrapped) : wrapped);
  };
}
