import { call, stream } from "./bridge.js";

const list = document.querySelector("dl");
const rows = new Map();
function show(name, value) {
  if (!rows.has(name)) {
    const [term, text] = [document.createElement("dt"), document.createElement("dd")];
    term.textContent = name;
    list.append(term, text);
    rows.set(name, text);
  }
  rows.get(name).textContent = value;
}

stream("on_event", (event) => show("Last event", event.type === "phase" ? event.phase : event.type));
stream("on_permissions", (p) => show("Permissions", `microphone ${p.microphone}, screen ${p.screen}, control ${p.control}`));
stream("on_engine", (e) => show("Model", e.detail));
call("settings").then((s) => show("Shortcut", s.shortcut));
call("notch").then((n) => show("Notch", n ? `${n.width} by ${n.height} points` : "none on this display"));
