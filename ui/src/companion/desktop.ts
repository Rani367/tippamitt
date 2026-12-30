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

const MENUS = ["Safari", "File", "Edit", "View", "History", "Bookmarks", "Window", "Help"];
const TABS = ["Week 52 report", "Garden centre", "Design review", "Trains to Haifa", "Inbox (3)"];
const LINES = [92, 97, 88, 95, 61, 0, 94, 90, 96, 87, 93, 40];

const each = (items: readonly (string | number)[], draw: (item: string | number, index: number) => string): string => items.map(draw).join("");

/** A menu bar and a browser that fills the display: what the panel lies on in real life. */
const SCREEN = `
  <div class="desktop-bar"><i class="desktop-mark"></i>${each(MENUS, (name, i) => (i ? `<span>${name}</span>` : `<b>${name}</b>`))}
    <span class="desktop-status"><i></i><i></i><i></i><i></i>Wed 30 Dec  20:44</span></div>
  <div class="desktop-window">
    <div class="desktop-tools"><span class="desktop-lights"><i></i><i></i><i></i></span><span class="desktop-arrows">‹ ›</span><span class="desktop-address">garden-centre.example/spring</span><span class="desktop-arrows">+</span></div>
    <div class="desktop-tabs">${each(TABS, (name, i) => `<span${i === 2 ? " data-open" : ""}>${name}</span>`)}</div>
    <div class="desktop-page"><h2>Everything for a small balcony</h2><p>Free delivery from 40, and a person who answers the telephone.</p>
      <div class="desktop-shelf">${each(["Herbs", "Pots", "Soil", "Lamps"], (name) => `<div><i></i><b>${name}</b><span>from 4.50</span></div>`)}</div>
      ${each(LINES, (wide) => `<i class="desktop-line" style="width:${wide}%"></i>`)}</div>
  </div>`;

/** Draws the top of a desktop and a notch behind the companion in a plain browser. Never loaded in the app. */
export function pretendDesktop(notch: Notch | null): void {
  const desktop = document.createElement("div");
  desktop.className = "desktop";
  desktop.setAttribute("aria-hidden", "true");
  desktop.innerHTML = SCREEN;
  if (!notch) desktop.classList.add("is-flat");
  // The real one is a hole in the display, so nothing is ever seen in front of it.
  const hole = document.createElement("div");
  hole.className = "desktop-notch";
  hole.hidden = !notch;
  hole.style.cssText = `width:${notch?.width}px;height:${notch?.height}px`;
  const start = document.createElement("p");
  start.className = "desktop-note";
  start.innerHTML = `<button class="btn is-primary" type="button">Start listening</button>`;
  start.addEventListener("click", () => void bridge.send({ type: "start_listening" }));
  document.body.prepend(desktop, hole, start);
}
