/**
 * Looking at the window in a plain browser. Loaded in development only.
 *   ?frames=timer  drives animation from a timer, for a window that is not on screen
 *   ?reduce=1      pretends that Reduce Motion is on, for everything that asks from a script
 *   ?text=150      larger text
 *   ?stop=5        opens the tour at that stop
 */
export const query = new URLSearchParams(location.search);

if (query.get("frames") === "timer") {
  window.requestAnimationFrame = (callback) => window.setTimeout(() => callback(performance.now()), 8);
  window.cancelAnimationFrame = (id) => clearTimeout(id);
}
if (query.get("reduce") === "1") {
  const real = window.matchMedia.bind(window);
  window.matchMedia = (q) => (q.includes("prefers-reduced-motion") ? Object.assign(new EventTarget(), { matches: q.includes("reduce"), media: q, onchange: null, addListener: () => {}, removeListener: () => {} }) as MediaQueryList : real(q));
}
if (query.has("text")) document.documentElement.style.fontSize = `${query.get("text")}%`;
