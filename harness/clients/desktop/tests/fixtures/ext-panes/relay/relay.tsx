// Not an extension: `tests/ext_panes.rs`'s stand-in for the window between the host and the desktop's shell. The
// host (`Core`) sends the shell its events on `core.shell`; this runs on that channel and hands each one back to the
// test, which sends it on to the shell under test. It posts through `orrery.app`, the one name a view bundle may use.
import { host, Text } from "nsh";

for (const name of ["view.ask", "paneKinds"]) host.on(name, (data: unknown) => host.post("orrery.app", { relay: name, data }));

export default function Relay() {
  return <Text>relay</Text>;
}
