import { bridge } from "../shared/index.ts";
import { Layer } from "./layer.ts";

const layer = await Layer.open(document.body, (state) => void bridge.flightIs(state).catch(() => {}));
if (layer) {
  bridge.onFlight((news) => {
    if (news.type === "off") layer.start(news.leap, news.way);
    if (news.type === "cut") layer.cut();
  });
  await bridge.flightIs("ready");
}
