import { type ComponentType, lazy, StrictMode, Suspense, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { bridge } from "./shared/index.ts";
import { followTongue } from "./shared/tongue.ts";
import { followTextSize, setTextSize, sizeForKey, textSize } from "./shared/text-size.ts";
import "./shared/base.css";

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
 *   src/main/index.tsx        ({ onRestart }) => ...   onRestart shows onboarding again
 *   src/onboarding/index.tsx  ({ onDone }) => ...      onDone after bridge.finishOnboarding()
 */
export interface MainProps { onRestart: () => void }
export interface OnboardingProps { onDone: () => void }

type Page<P> = () => Promise<{ default: ComponentType<P> }>;
const pages = import.meta.glob<{ default: ComponentType<never> }>(["./main/index.tsx", "./onboarding/index.tsx"]);
const page = <P,>(path: string): ComponentType<P> | null => {
  const load = pages[path] as Page<P> | undefined;
  return load ? (lazy(load) as unknown as ComponentType<P>) : null;
};
const Main = page<MainProps>("./main/index.tsx");
const Onboarding = page<OnboardingProps>("./onboarding/index.tsx");

function Window() {
  const [onboarded, setOnboarded] = useState<boolean | null>(null);
  // Without settings the app itself opens: it says what is wrong and offers to try again.
  useEffect(() => void words.then(() => bridge.settings()).then((s) => setOnboarded(s.onboarded), () => setOnboarded(true)), []);
  if (onboarded === null) return null;
  // The words of the tour are not in the files yet, so it stays English and runs from the left.
  if (!onboarded && Onboarding) return <div lang="en" dir="ltr" style={{ display: "contents" }}><Onboarding onDone={() => setOnboarded(true)} /></div>;
  return Main ? <Main onRestart={() => setOnboarded(false)} /> : null;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Suspense fallback={null}>
      <Window />
    </Suspense>
  </StrictMode>,
);
