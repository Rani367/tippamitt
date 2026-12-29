// Just enough of the bridge for the placeholder pages. The real one is in ui/.
const { invoke, transformCallback } = window.__TAURI_INTERNALS__;

export const call = (name, args) => invoke(name, args);

/** Opens a stream. Messages can overtake each other on the way here, so they are put back in order. */
export async function stream(name, handler) {
  const early = new Map();
  let next = 0;
  const id = transformCallback(({ index, message, end }) => {
    if (end) return;
    early.set(index, message);
    while (early.has(next)) {
      handler(early.get(next));
      early.delete(next++);
    }
  });
  await invoke(name, { channel: `__CHANNEL__:${id}` });
  return () => invoke("off", { channel: id });
}
