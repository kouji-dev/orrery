// Draws, then throws at run time, after it loaded.
import { Text } from "nsh";

export default function Crash() {
  setTimeout(() => {
    throw new Error("the crash fixture threw");
  }, 200);
  return <Text>About to crash</Text>;
}
