// The stand-in for Files' own copy: the file it holds and who draws it, as text a test finds.
import { Text, View } from "nsh";
import { desk } from "@getorrery/app";

export default function Editor() {
  const me = () => desk.pane();
  return (
    <View>
      <Text>{`Text of ${me()?.item ?? "none"}`}</Text>
      <Text>{`${me()?.shown ? "shown" : "hidden"} · drawn by ${me()?.drawnBy ?? "me"}`}</Text>
    </View>
  );
}
