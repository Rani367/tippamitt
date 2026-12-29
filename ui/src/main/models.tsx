import { useState } from "react";
import { bridge, type EngineStatus, type Hardware, type Model } from "../shared/index.ts";
import { Button, Dialog } from "../shared/controls/index.tsx";
import { useKeepFocus } from "../shared/controls/keep-focus.ts";
import { useEngine, useLoaded, useModels, type Models as Handle } from "./data.ts";
import { downloadWords, gigabytes, share, size } from "./format.ts";
import { Failed, Heading, Mark, Waiting } from "./parts.tsx";

const ORDER: Record<Model["state"], number> = { failed: 1, downloading: 1, checking: 1, queued: 1, paused: 1, ready: 2, available: 3 };

/** The one in use, then what is on its way, then what is here, then what could be. */
export const sorted = (models: readonly Model[]): Model[] =>
  [...models].sort((a, b) => Number(b.active) - Number(a.active) || Number(b.fits) - Number(a.fits) || ORDER[a.state] - ORDER[b.state] || Number(b.recommended) - Number(a.recommended) || a.download_bytes - b.download_bytes);

function inUse(engine: EngineStatus | null, active: Model | undefined, coming: Model | undefined): string {
  if (!active && coming) return `Tip can start work as soon as ${coming.name} is here.`;
  if (!active) return "No model is in use, so Tip can’t work yet. Download one, or add your own file.";
  switch (engine?.state) {
    case "starting": return `${active.name} is starting.`;
    case "ready": return `${active.name} is running on this Mac.`;
    case "failed": return `${active.name} did not start.${engine.detail ? ` ${engine.detail}` : ""}`;
    default: return `${active.name} is chosen, and starts when Tip needs it.`;
  }
}

export function Models() {
  const handle = useModels();
  const { models, slow, failed, reload, error, run } = handle;
  const { value: mac } = useLoaded(() => bridge.hardware());
  const engine = useEngine();
  const [removing, setRemoving] = useState<Model | null>(null);
  const all = sorted(models?.filter((m) => m.kind === "agent") ?? []);
  const voice = models?.filter((m) => m.kind === "voice" && m.fits) ?? [];
  const active = all.find((m) => m.active);
  const fits = all.filter((m) => m.fits);
  const big = all.filter((m) => !m.fits);
  const row = (m: Model) => <Row key={m.id} model={m} handle={handle} mac={mac} onRemove={() => setRemoving(m)} />;

  return (
    <>
      <Heading title="Models" aside={models ? <Button onClick={() => void run(() => bridge.addLocalModel(), "That file could not be added. It has to be a GGUF model.")}>Add your own file</Button> : undefined}>
        {models && <p className="page-lead" role="status">{inUse(engine, active, all.find((m) => ["queued", "downloading", "checking"].includes(m.state)))}</p>}
        {mac && <p className="quiet">This Mac: {mac.chip}, {mac.memory_gb} GB of memory, {mac.free_disk_gb} GB free on the disk</p>}
      </Heading>
      {engine?.state === "failed" && active && <Button kind="primary" onClick={() => void run(() => bridge.activateModel(active.id), "It did not start this time either. Try another model.")}>Start it again</Button>}
      {mac && !mac.supported && <p className="notice">{mac.expectation}</p>}
      {error && <p className="problem" role="alert">{error}</p>}
      {failed && !models ? <Failed what="The models" retry={reload} /> : !models ? <Waiting slow={slow} what="the models" /> : (
        <>
          {fits.length > 0 && <ul className="rows">{fits.map(row)}</ul>}
          {voice.length > 0 && <section className="too-big"><h2>For listening</h2><p className="quiet">Tip understands speech without any of these.</p><ul className="rows">{voice.map(row)}</ul></section>}
          {big.length > 0 && <section className="too-big"><h2>Too big for this Mac</h2><ul className="rows">{big.map(row)}</ul></section>}
        </>
      )}
      <Dialog open={removing !== null} title={`Remove ${removing?.name ?? ""}?`} onClose={() => setRemoving(null)} actions={<>
        <Button data-safe onClick={() => setRemoving(null)}>Keep it</Button>
        <Button kind="primary" onClick={() => { const m = removing; setRemoving(null); if (m) void run(() => bridge.removeModel(m.id), `${m.name} could not be removed. Try again.`); }}>Remove</Button>
      </>}>
        <p>{removing?.active && removing.kind === "agent" && "This is the model Tip is using. Without one, Tip can’t work. "}{removing && `It frees ${size(removing.download_bytes)}. To use it again, you would have to ${removing.source.includes("/") ? "download it" : "add the file"} again.`}</p>
      </Dialog>
    </>
  );
}

function Row({ model, handle, mac, onRemove }: { model: Model; handle: Handle; mac: Hardware | null; onRemove: () => void }) {
  const { run, progress } = handle;
  const row = useKeepFocus();
  const now = progress.get(model.id);
  const busy = ["queued", "downloading", "paused", "checking", "failed"].includes(model.state);
  const short = mac !== null && model.state === "available" && model.download_bytes / 1e9 > mac.free_disk_gb;
  const fetch = (): void => void run(() => bridge.downloadModel(model.id), `The download of ${model.name} could not start. Try again.`);
  const cancel = (): void => void run(() => bridge.cancelDownload(model.id), "The download could not be cancelled. Try again.");
  const named = <span className="sr-only"> {model.name}</span>;
  return (
    <li className="model">
      <div className="model-words">
        <h3>{model.name}{model.active && <span className="tag"><Mark kind="ok" />In use</span>}{model.recommended && !model.active && <span className="tag is-quiet">Best for this Mac</span>}</h3>
        <p>{model.note}</p>
        <p className="quiet">{size(model.download_bytes)}, uses {gigabytes(model.memory_gb)} of memory. Licence: {model.license}. From {model.source}.</p>
        {busy && (
          <div className="model-progress">
            <div className="bar" role="progressbar" aria-label={`Download of ${model.name}`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((now ? share(now) : 0) * 100)}><i style={{ transform: `scaleX(${model.state === "checking" ? 1 : now ? share(now) : 0})` }} /></div>
            <p className={model.state === "failed" ? "problem" : undefined} role={model.state === "failed" ? "alert" : undefined}>{downloadWords(model, now)}</p>
          </div>
        )}
        {short && model.fits && <p className="problem">There is not enough room. This needs {size(model.download_bytes)} and the disk has {mac.free_disk_gb} GB free.</p>}
      </div>
      <div className="model-actions" ref={row}>
        {model.state === "available" && model.fits && !short && <Button onClick={fetch}>Download{named}</Button>}
        {model.state === "downloading" && <Button onClick={() => void run(() => bridge.pauseDownload(model.id), "The download could not be paused. Try again.")}>Pause{named}</Button>}
        {(model.state === "paused" || model.state === "failed") && <Button onClick={fetch}>Carry on{named}</Button>}
        {["downloading", "paused", "failed", "queued"].includes(model.state) && <Button kind="plain" onClick={cancel}>Cancel{named}</Button>}
        {model.state === "ready" && !model.active && model.kind === "agent" && <Button onClick={() => void run(() => bridge.activateModel(model.id), `${model.name} did not start. The model from before is still in use.`)}>Use this{named}</Button>}
        {model.state === "ready" && <Button kind="plain" onClick={onRemove}>Remove{named}</Button>}
      </div>
    </li>
  );
}
