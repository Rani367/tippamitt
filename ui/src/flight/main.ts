import { bridge } from "../shared/index.ts";
import { Layer } from "./layer.ts";

const layer = await Layer.open(document.body, (state) => void bridge.flightIs(state).catch(() => {})).catch((cause: unknown) => {
  console.warn(cause);
  return null;
});
if (layer) {
  bridge.onFlight((news) => {
    if (news.type === "off") layer.start(news.leap, news.way);
    if (news.type === "cut") layer.cut();
  });
  await bridge.flightIs("ready");
} else {
  // Or he would wait in his tree for a layer that never comes.
  await bridge.flightIs("over").catch(() => {});
}
