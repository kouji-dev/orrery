// The canary of tests/term_probe.rs: a bare nsh Terminal, focused, that reports what it is typed.
import { host, View } from "nsh";
import { Terminal } from "nsh/base";

export default function Probe() {
  return (
    <View style={{ flexGrow: 1 }}>
      <Terminal
        ref={(r: any) => {
          r.write("ready> ");
          for (const ms of [0, 50, 200]) setTimeout(() => r.focus(), ms);
        }}
        onData={({ data }: { data: string }) => host.post("orrery.view", { text: data })}
        style={{ flexGrow: 1 }}
      />
    </View>
  );
}
