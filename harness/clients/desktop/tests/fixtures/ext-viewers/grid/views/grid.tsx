// The viewer: the file it was given (`props().file`) and what its pane says, as text a test finds.
import { Text, View } from "nsh";
import { desk, props, type ViewedFile } from "@getorrery/app";

export default function Grid() {
  const file = () => props().file as ViewedFile | undefined;
  return (
    <View>
      <Text>{`Grid of ${file()?.path ?? "nothing"} line ${file()?.line ?? "none"}`}</Text>
      <Text>{desk.pane()?.shown ? "shown" : "hidden"}</Text>
    </View>
  );
}
