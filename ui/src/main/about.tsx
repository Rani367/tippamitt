import { bridge, type EngineStatus, type Hardware, type Model } from "../shared/index.ts";
import { Button, Dialog } from "../shared/controls/index.tsx";
import { t } from "../shared/words.ts";
import { useEngine, useLoaded } from "./data.ts";
import { gigabytes, size } from "./format.ts";

/** What is part of every copy of the app. The full texts lie in its `licences` folder. */
const PARTS: readonly [string, string][] = [
  ["Splash", "Apache-2.0"], ["llama.cpp", "MIT"], ["Silero VAD", "MIT"], ["Smart Turn", "BSD-2-Clause"], ["ptts", "MIT / Apache-2.0"],
  ["Tauri", "MIT / Apache-2.0"], ["React", "MIT"], ["three.js", "MIT"],
  ["Anybody", "OFL-1.1"], ["Atkinson Hyperlegible Next", "OFL-1.1"],
];

/** The one place for credits and licences. `details` is for support, and opens with the Option key held. */
export function About({ open, details, onClose }: { open: boolean; details: boolean; onClose: () => void }) {
  return (
    <Dialog open={open} title={t("About Tippamitt")} onClose={onClose} actions={<Button data-safe onClick={onClose}>{t("Close")}</Button>}>
      {open && <Inside details={details} />}
    </Dialog>
  );
}

function Inside({ details }: { details: boolean }) {
  const { value: models } = useLoaded(() => bridge.models());
  const { value: mac } = useLoaded(() => bridge.hardware());
  const { value: version } = useLoaded(() => bridge.version());
  const engine = useEngine();
  const here = models?.filter((m) => m.state === "ready") ?? [];
  return (
    <>
      <p>{t("Tip lives on this Mac. What you tell him and what is on your screen stay here.")}</p>
      {version && <p className="quiet">{t("Version {version}", { version })}</p>}
      {details && <Details here={here} mac={mac} engine={engine} />}
      <h3>{t("With thanks to")}</h3>
      <dl className="credits" dir="ltr">
        {[...here.map((m): [string, string] => [m.name, m.license]), ...PARTS].map(([name, licence]) => <div key={name}><dt>{name}</dt><dd>{licence}</dd></div>)}
      </dl>
    </>
  );
}

/** Read out to support, so it stays in English in every language. */
function Details({ here, mac, engine }: { here: readonly Model[]; mac: Hardware | null; engine: EngineStatus | null }) {
  const rows: [string, string][] = [
    ...(mac ? [["Mac", `${mac.chip}, ${mac.memory_gb} GB, macOS ${mac.macos}, ${mac.free_disk_gb} GB free`] as [string, string]] : []),
    ...(engine ? [["Engine", [engine.name, engine.state, engine.detail].filter(Boolean).join(", ")] as [string, string]] : []),
    ...here.map((m): [string, string] => [m.active ? "In use" : "On disk", `${m.name}, ${size(m.download_bytes)}, ${gigabytes(m.memory_gb)} in memory, from ${m.source}`]),
  ];
  return <dl className="credits is-wide" dir="ltr">{rows.map(([name, value]) => <div key={name + value}><dt>{name}</dt><dd>{value}</dd></div>)}</dl>;
}
