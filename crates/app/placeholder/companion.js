import { call, stream } from "./bridge.js";

const line = document.querySelector("p");
const actions = document.querySelector("div");
const button = (text, command) => {
  const node = document.createElement("button");
  node.textContent = text;
  node.onclick = () => call("send", { command });
  return node;
};

stream("on_event", (event) => {
  if (event.type === "phase") {
    document.body.dataset.phase = event.phase;
    line.textContent = event.phase;
    actions.replaceChildren(...(["thinking", "driving"].includes(event.phase) ? [button("Stop", { type: "stop" })] : []));
    const open = event.phase !== "resting";
    call("resize_companion", { width: open ? 420 : 0, height: open ? 132 : 0 });
  } else if (event.type === "transcript") line.textContent = `${event.committed} ${event.tentative}`;
  else if (event.type === "aim" || event.type === "question") line.textContent = event.label ?? event.text;
  else if (event.type === "finished") line.textContent = event.summary;
  else if (event.type === "problem") line.textContent = `${event.title}. ${event.fix}`;
  else if (event.type === "approval_needed") {
    const { id, verb, target } = event.approval;
    line.textContent = `${verb}: ${target}?`;
    actions.replaceChildren(button(`Don't ${verb.toLowerCase()}`, { type: "decline", id }), button(verb, { type: "approve", id }));
  }
});

// The newest signal, for whoever wants to look. Nothing is drawn from it here.
stream("on_signal", (buffer) => { window.lastSignal = new Float32Array(buffer); });
