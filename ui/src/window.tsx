import { type ComponentType, lazy, StrictMode, Suspense, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { bridge } from "./shared/index.ts";
import { followTongue } from "./shared/tongue.ts";
import { followTextSize, setTextSize, sizeForKey, textSize } from "./shared/text-size.ts";
import "./shared/base.css";
import "./window.css";

void followTextSize();
const words = followTongue();
addEventListener("keydown", (e) => {
  const size = sizeForKey(e, textSize());
  if (!size) return;
  e.preventDefault();
  // If it cannot be saved the text goes back to its old size, which says enough.
  void setTextSize(size).catch(() => {});
});

/**
 * The main window. It shows onboarding until that is finished, then the app.
 * Each side is a folder with an index.tsx whose default export is a component:
 *   src/main/index.tsx        ({ greets, behind, onRestart }) => ...   behind is true while the tour lies over it, onRestart shows onboarding again, and greets when he is about to look out of the notch for the first time
 *   src/onboarding/index.tsx  ({ onLeave, onHome, onDone }) => ...  onLeave after bridge.finishOnboarding(), onHome when Tip has left the window, onDone when he has waved
 */
export interface MainProps { greets: boolean; behind?: boolean; onRestart: () => void }
export interface OnboardingProps { onLeave: () => void; onHome: () => void; onDone: () => void }

type Page<P> = () => Promise<{ default: ComponentType<P> }>;
const pages = import.meta.glob<{ default: ComponentType<never> }>(["./main/index.tsx", "./onboarding/index.tsx"]);
const page = <P,>(path: string): ComponentType<P> | null => {
  const load = pages[path] as Page<P> | undefined;
  return load ? (lazy(load) as unknown as ComponentType<P>) : null;
};
const Main = page<MainProps>("./main/index.tsx");
const Onboarding = page<OnboardingProps>("./onboarding/index.tsx");

/** What there is to see: the tour, the tour with the app ready behind it, or on its way out, and the app. */
type Stage = "tour" | "home" | "done" | "fades" | "app";
/** The app has its lists by then, and so long the tour takes to fade, as `.window-tour` does. In milliseconds. */
const LOADS = 120, FADES = 600;

function Window() {
  const [stage, setStage] = useState<Stage | null>(null);
  const [greets, setGreets] = useState(false);
  // Without settings the app itself opens: it says what is wrong and offers to try again.
  useEffect(() => void words.then(() => bridge.settings()).then((s) => setStage(s.onboarded || !Onboarding ? "app" : "tour"), () => setStage("app")), []);
  useEffect(() => {
    if (stage !== "done" && stage !== "fades") return;
    const timer = stage === "done" ? setTimeout(() => setStage("fades"), LOADS) : setTimeout(() => setStage("app"), FADES);
    return () => clearTimeout(timer);
  }, [stage]);
  if (stage === null) return null;
  return (
    <>
      {Main && stage !== "tour" && <div key="app" inert={stage === "home" || stage === "done"}><Suspense fallback={null}><Main greets={greets} behind={stage !== "app"} onRestart={() => { setGreets(false); setStage("tour"); }} /></Suspense></div>}
      {Onboarding && stage !== "app" && (
        <div key="tour" className="window-tour" data-fades={stage === "fades" || undefined}>
          {/* The app is loaded while he flies, and built once he is in. */}
          <Onboarding onLeave={() => void pages["./main/index.tsx"]?.()} onHome={() => { setGreets(true); setStage("home"); }} onDone={() => setStage((now) => (now === "home" ? "done" : "app"))} />
        </div>
      )}
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Suspense fallback={null}>
      <Window />
    </Suspense>
  </StrictMode>,
);
