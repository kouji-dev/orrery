// Draws, then loops for ever: nothing in this copy answers after it.
import { Text } from "nsh";

export default function Spin() {
  setTimeout(() => {
    for (;;);
  }, 200);
  return <Text>Spinning</Text>;
}
