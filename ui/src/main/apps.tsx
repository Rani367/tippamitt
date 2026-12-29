import { useEffect, useMemo, useRef, useState } from "react";
import { OverrideGuide, SwitchGuide } from "../onboarding/guide.tsx";
import { bridge, type AppEntry, type AppRule } from "../shared/index.ts";
import { Button, Dialog, type Option, Segmented, TextField } from "../shared/controls/index.tsx";
import { AppIcon } from "./app-icon.tsx";
import { useLoaded, usePermissions } from "./data.ts";
import { Failed, Heading, Waiting } from "./parts.tsx";

const RULES: readonly Option<AppRule>[] = [{ value: "ask", label: "Ask" }, { value: "never", label: "Never" }];

const byName = (a: AppEntry, b: AppEntry): number => a.name.localeCompare(b.name);

/** The apps with a rule of their own. Every other app is allowed. */
export const exceptions = (apps: readonly AppEntry[]): AppEntry[] => apps.filter((a) => a.rule !== "allow").sort(byName);

/** Apps whose name has every word that was typed, whatever the accents. */
export const matching = (apps: readonly AppEntry[], text: string): AppEntry[] => {
  const plain = (s: string): string => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const words = plain(text).split(/\s+/).filter(Boolean);
  return apps.filter((a) => words.every((w) => plain(a.name).includes(w))).sort(byName);
};

export function Apps() {
  const { value: apps, slow, failed, reload, set } = useLoaded(() => bridge.apps());
  const permissions = usePermissions();
  const [adding, setAdding] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shown = useMemo(() => exceptions(apps ?? []), [apps]);
  const add = useRef<HTMLButtonElement>(null);
  const control = permissions?.control;
  const inside = apps?.filter((a) => a.allowed_by_macos).length ?? 0;

  // macOS can change what is allowed at any time, also while this page is open.
  useEffect(() => { reload(); }, [permissions, reload]);

  const change = async (app: AppEntry, rule: AppRule): Promise<void> => {
    const put = (r: AppRule): void => set((all) => all.map((a) => (a.bundle_id === app.bundle_id ? { ...a, rule: r } : a)));
    setError(null);
    put(rule);
    try {
      await bridge.setAppRule(app.bundle_id, rule);
    } catch {
      put(app.rule);
      setError(`${app.name} is back to how it was, because that could not be saved. Try again.`);
    }
  };

  return (
    <>
      <Heading title="Apps" aside={apps ? <Button ref={add} onClick={() => setAdding(true)}>Add an app</Button> : undefined}>
        <p className="page-lead">Tip works in every app. List the ones where you want it otherwise.</p>
      </Heading>
      {control && control !== "granted" && (
        <div className="notice is-row">
          <p>{control === "some_apps" ? `macOS lets Tip into ${inside === 1 ? "one app" : `${inside} apps`} so far.` : "macOS isn’t letting Tip in yet."}</p>
          <Button kind="primary" onClick={() => setOpening(true)}>{permissions.per_app_control ? "Open up the whole Mac" : "Let Tip in"}</Button>
        </div>
      )}
      {error && <p className="problem" role="alert">{error}</p>}
      {failed && !apps ? <Failed what="Your apps" retry={reload} /> : !apps ? <Waiting slow={slow} what="your apps" />
        : shown.length === 0 ? <p className="quiet">No exceptions.</p> : (
          <ul className="rows">
            {shown.map((app) => (
              <li key={app.bundle_id} className="app">
                <AppIcon name={app.name} png={app.icon_png_base64} size={36} />
                <div className="app-words"><h2>{app.name}</h2><p className="quiet">{app.rule === "never" ? "Tip stays out" : "Tip asks before going in"}</p></div>
                <Segmented label={`Rule for ${app.name}`} hideLabel value={app.rule} options={RULES} onChange={(rule) => void change(app, rule)} />
                <Button kind="plain" onClick={() => { void change(app, "allow"); add.current?.focus(); }}>Remove<span className="sr-only"> {app.name}</span></Button>
              </li>
            ))}
          </ul>
        )}
      <Add open={adding} apps={apps ?? []} onClose={() => setAdding(false)} onPick={(app) => { setAdding(false); void change(app, "never"); }} />
      <OpenUp open={opening} pane={permissions?.control_name ?? "Accessibility"} whole={permissions?.per_app_control ?? false} onClose={() => { setOpening(false); reload(); }} />
    </>
  );
}

/** Picks one app for the list. It starts on Never, and Ask is one click further. */
function Add({ open, apps, onClose, onPick }: { open: boolean; apps: readonly AppEntry[]; onClose: () => void; onPick: (app: AppEntry) => void }) {
  const [search, setSearch] = useState("");
  const free = useMemo(() => matching(apps.filter((a) => a.rule === "allow"), search), [apps, search]);
  useEffect(() => { if (open) setSearch(""); }, [open]);
  return (
    <Dialog open={open} title="Add an app" onClose={onClose} actions={<Button onClick={onClose}>Cancel</Button>}>
      <TextField label="Search" type="search" data-safe value={search} autoComplete="off" spellCheck={false} onChange={setSearch} />
      <p className="sr-only" role="status">{search ? `${free.length} apps found` : ""}</p>
      {free.length === 0 ? <p className="quiet">{search ? `No app called “${search}”` : "Every app is on the list."}</p> : (
        <ul className="picks">
          {free.map((app) => <li key={app.bundle_id}><button tabIndex={0} type="button" onClick={() => onPick(app)}><AppIcon name={app.name} png={app.icon_png_base64} size={28} />{app.name}</button></li>)}
        </ul>
      )}
    </Dialog>
  );
}

/** The way through System Settings to everything on this Mac. */
function OpenUp({ open, pane, whole, onClose }: { open: boolean; pane: string; whole: boolean; onClose: () => void }) {
  const [failed, setFailed] = useState(false);
  const go = async (): Promise<void> => {
    setFailed(false);
    try {
      await bridge.requestPermission("control");
      await bridge.openPermissionSettings("control");
    } catch {
      setFailed(true);
    }
  };
  return (
    <div className="fix">
      <Dialog open={open} title={whole ? "Open up the whole Mac" : "Let Tip in"} onClose={onClose} actions={<>
        <Button onClick={onClose}>Close</Button>
        <Button kind="primary" data-safe onClick={() => void go()}>Open System Settings</Button>
      </>}>
        {open && (whole ? <OverrideGuide whole /> : <SwitchGuide pane={pane} />)}
        {failed && <p className="problem" role="alert">System Settings did not open. Open it yourself, then follow the steps here.</p>}
      </Dialog>
    </div>
  );
}
