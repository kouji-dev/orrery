// One rule for every post an effect makes on each change it reads (the views' `blocks`, the `focus`): a value the
// host has already been sent is not sent again. Pure, no import: `changed.test.ts` runs it under node.

/** `send` wrapped so it sends only a value whose JSON differs from the last one it sent. */
export function onChange<T>(send: (value: T) => void): (value: T) => void {
  let last: string | undefined;
  return (value) => {
    const json = JSON.stringify(value);
    if (json === last) return;
    last = json;
    send(value);
  };
}
