import { bridge, type Notch } from "../shared/index.ts";
import "./desktop.css";

// ?frames=timer drives animation from a timer, for looking at the page in a window that is not on screen.
const query = new URLSearchParams(location.search);
if (query.get("frames") === "timer") {
  window.requestAnimationFrame = (callback) => window.setTimeout(() => callback(performance.now()), 8);
  window.cancelAnimationFrame = (id) => clearTimeout(id);
}

// ?text=150 shows the panel with larger text.
if (query.has("text")) document.documentElement.style.fontSize = `${query.get("text")}%`;

/** Draws a menu bar and a notch behind the companion in a plain browser. Never loaded in the app. */
export function pretendDesktop(notch: Notch | null): void {
  const desktop = document.createElement("div");
  desktop.className = "desktop";
  desktop.innerHTML = `<div class="desktop-bar"></div><p class="desktop-note"><button class="btn is-primary" type="button">Start listening</button></p>`;
  if (notch) {
    const shape = document.createElement("div");
    shape.className = "desktop-notch";
    shape.style.cssText = `width:${notch.width}px;height:${notch.height}px`;
    desktop.append(shape);
  }
  desktop.querySelector("button")!.addEventListener("click", () => void bridge.send({ type: "start_listening" }));
  document.body.prepend(desktop);
}
