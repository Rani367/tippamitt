// Runs in the companion page while its movement is measured. Every frame it notes what the frame before it has drawn.
(() => {
  const all = (window.motion = { frames: [], events: [], pixels: __PIXELS__ });
  const wall = (t) => performance.timeOrigin + t;
  const note = (what) => all.events.push({ t: wall(performance.now()), what });
  document.addEventListener("visibilitychange", () => note(document.hidden ? "hidden" : "visible"));
  addEventListener("resize", () => note(`resize ${innerWidth}x${innerHeight}`));
  document.fonts.addEventListener("loadingdone", (e) => note(`fonts ${e.fontfaces?.length ?? ""}`));
  const small = document.createElement("canvas");
  small.width = small.height = 48;
  const ink = small.getContext("2d", { willReadFrequently: true });
  const opacity = (el, end) => {
    let all = 1;
    for (; el && el !== end; el = el.parentElement) all *= +getComputedStyle(el).opacity;
    return all;
  };
  const frame = (t) => {
    requestAnimationFrame(frame);
    const from = performance.now();
    const root = document.querySelector(".companion"), seat = root?.querySelector(".seat"), tip = seat?.querySelector("[aria-hidden]");
    if (!tip) return;
    const middle = innerWidth / 2;
    const hole = root.querySelector(".hollow-dark").getBBox();
    const box = tip.getBoundingClientRect();
    const canvas = tip.querySelector("canvas"), still = tip.querySelector("img");
    const live = !canvas.hidden;
    // Tip can be cut off at a rim: that part of him is not there to be seen.
    const rim = getComputedStyle(seat).clipPath, place = seat.getBoundingClientRect();
    const cut = /inset\(([^)]*)\)/.exec(rim)?.[1].split(" "), curve = rim.startsWith("path") ? rim.match(/-?[\d.]+/g) : null;
    const low = cut ? place.bottom - (cut[2] ?? cut[0]).replace("px", "") : curve ? place.top + Math.max(...curve.filter((_, i) => i % 2)) : Infinity;
    const share = Math.max(0, Math.min(box.bottom, low) - Math.max(0, box.top)) / Math.max(1, box.height);
    const words = root.querySelector(".view:not([inert])");
    const lines = words?.getBoundingClientRect();
    // Where the middle of the ink is, in the page. The box alone does not say where Tip is in it.
    let drawn = null, spot = null;
    if (all.pixels) {
      ink.clearRect(0, 0, 48, 48);
      ink.drawImage(live ? canvas : still, 0, 0, 48, 48);
      const { data } = ink.getImageData(0, 0, 48, 48);
      let sum = 0, across = 0, down = 0;
      for (let i = 3, n = 0; i < data.length; i += 4, n++) {
        sum += data[i];
        across += data[i] * (n % 48);
        down += data[i] * Math.floor(n / 48);
      }
      drawn = sum / (255 * 2304);
      const area = (live ? canvas : still).getBoundingClientRect();
      if (sum) spot = [area.x + (across / sum / 48) * area.width - middle, area.y + (down / sum / 48) * area.height];
    }
    const cropped = (el) => el !== null && el !== root && (getComputedStyle(el).clipPath !== "none" || cropped(el.parentElement));
    all.frames.push({
      t: wall(t), view: root.dataset.view, page: [innerWidth, innerHeight], hollow: [hole.width, hole.y + hole.height],
      tip: spot ?? [box.x + box.width / 2 - middle, box.bottom], share, opacity: opacity(tip, root), live, picture: live ? canvas.width > 0 : still.complete && still.naturalWidth > 0, drawn,
      words: lines ? opacity(words, root) : 0, wide: lines && !cropped(words) ? [lines.width, lines.bottom] : [0, 0], cost: 0,
    });
    all.frames.at(-1).cost = performance.now() - from;
  };
  requestAnimationFrame(frame);
  return performance.timeOrigin + performance.now();
})()
