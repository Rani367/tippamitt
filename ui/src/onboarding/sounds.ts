import { bridge } from "../shared/index.ts";
import { type Moment, onMoment } from "./moments.ts";

/** The camera sets off a moment after the button that sent it. Then the page is heard and the button is not. */
const HOLD_MS = 25;
/** Nobody wants music from a window that they have put away. A glance at System Settings is shorter than this. */
const AWAY_MS = 20_000;

/** Passes everything that can be heard in the tour on to Rust, for as long as the tour is open. */
export function playTour(): () => void {
  const play = (moment: Moment): void => void bridge.moment(moment).catch(() => {});
  let button: ReturnType<typeof setTimeout> | undefined, away: ReturnType<typeof setTimeout> | undefined;
  let place: Moment | null = null, isAway = false, isOpen = false;

  const off = onMoment((moment) => {
    if (moment.type === "stop") place = moment;
    if (moment.type === "climb") place = { type: "stop", stop: moment.to };
    if (moment.type === "over" || moment.type === "leap") place = null;
    if (moment.type === "climb" || moment.type === "leap") clearTimeout(button);
    if (moment.type === "stop" || moment.type === "climb") isOpen = true;
    if (moment.type === "over") isOpen = false;
    if (moment.type === "button") {
      clearTimeout(button);
      button = setTimeout(() => play(moment), HOLD_MS);
      return;
    }
    // Where the tour is matters again as soon as somebody looks.
    if (isAway && (moment.type === "stop" || moment.type === "climb")) return;
    play(moment);
  });
  const look = (): void => {
    clearTimeout(away);
    if (document.hidden) {
      away = setTimeout(() => {
        isAway = true;
        play({ type: "over" });
      }, AWAY_MS);
    } else if (isAway) {
      isAway = false;
      if (place) play(place);
    }
  };
  document.addEventListener("visibilitychange", look);
  return () => {
    off();
    document.removeEventListener("visibilitychange", look);
    clearTimeout(button);
    clearTimeout(away);
    // Whoever closes the tour may close this first.
    if (isOpen) play({ type: "over" });
  };
}
