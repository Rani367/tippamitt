import { useEffect, useMemo, useState } from "react";
import { OverrideGuide, SwitchGuide } from "../onboarding/guide.tsx";
import { bridge, type AppEntry, type AppRule } from "../shared/index.ts";
import { Button, Dialog, type Option, Segmented, TextField } from "../shared/controls/index.tsx";
import { AppIcon } from "./app-icon.tsx";
import { useLoaded, usePermissions } from "./data.ts";
import { Failed, Heading, Waiting } from "./parts.tsx";

const RULES: readonly Option<AppRule>[] = [{ value: "ask", label: "Ask" }, { value: "allow", label: "Allow" }, { value: "never", label: "Never" }];

export const matching = (apps: readonly AppEntry[], text: string): AppEntry[] => {
  const plain = (s: string): string => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const words = plain(text).split(/\s+/).filter(Boolean);
  return apps.filter((a) => words.every((w) => plain(a.name).includes(w))).sort((a, b) => a.name.localeCompare(b.name));
};

export function Apps() {
  const { value: apps, slow, failed, reload, set } = useLoaded(() => bridge.apps());
  const permissions = usePermissions();
  const [search, setSearch] = useState("");
  const [fixing, setFixing] = useState<Held | null>(null);
  const [error, setError] = useState<string | null>(null);
  const shown = useMemo(() => matching(apps ?? [], search), [apps, search]);
  const off = permissions?.control === "denied" || permissions?.control === "unknown";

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
      setError(`The rule for ${app.name} could not be saved. It is still “${RULES.find((r) => r.value === app.rule)!.label}”.`);
    }
  };
  const ready = apps?.filter((a) => a.rule !== "never" && a.allowed_by_macos).length ?? 0;

  return (
    <>
      <Heading title="Apps">
        {apps && !off && <p className="page-lead">Tip can use {ready} of these {apps.length} apps right now.</p>}
      </Heading>
      {off && (
        <div className="notice is-row">
          <p><b>macOS does not let Tip use any app yet.</b> Until it does, the rules below have no effect.</p>
          <Button kind="primary" onClick={() => setFixing("all")}>Show me how</Button>
        </div>
      )}
      {error && <p className="problem" role="alert">{error}</p>}
      {failed && !apps ? <Failed what="Your apps" retry={reload} /> : !apps ? <Waiting slow={slow} what="your apps" /> : apps.length === 0 ? (
        <div className="empty"><h2>No apps found</h2><p>Tippamitt looks in your Applications folders. Try again after you install one.</p><Button onClick={reload}>Look again</Button></div>
      ) : (
        <>
          <dl className="rules">
            <div><dt>Ask</dt><dd>Tip asks once in each task before it uses the app, unless you named the app yourself.</dd></div>
            <div><dt>Allow</dt><dd>Tip gets on with it, but still asks before anything that leaves the Mac or can’t be undone.</dd></div>
            <div><dt>Never</dt><dd>Tip never reads it or touches it.</dd></div>
          </dl>
          <div className="search"><TextField label="Search apps" type="search" value={search} autoComplete="off" spellCheck={false} onChange={setSearch} /></div>
          <p className="sr-only" role="status">{search ? `${shown.length} apps found` : ""}</p>
          {shown.length === 0 ? (
            <div className="empty"><h2>No app called “{search}”</h2><Button onClick={() => setSearch("")}>Show all apps</Button></div>
          ) : (
            <ul className="rows">
              {shown.map((app) => (
                <li key={app.bundle_id} className="app">
                  <AppIcon name={app.name} png={app.icon_png_base64} size={36} />
                  <div className="app-words">
                    <h2>{app.name}</h2>
                    {!off && !app.allowed_by_macos && app.rule !== "never" && <p>macOS has not allowed this one. <button tabIndex={0} type="button" className="as-link" onClick={() => setFixing(app)}>Fix this<span className="sr-only"> for {app.name}</span></button></p>}
                    {app.rule === "never" && <p className="quiet">Off limits</p>}
                  </div>
                  <Segmented label={`Rule for ${app.name}`} hideLabel value={app.rule} options={RULES} onChange={(rule) => void change(app, rule)} />
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      <Fix held={fixing} pane={permissions?.control_name ?? "Accessibility"} perApp={permissions?.per_app_control ?? false} onClose={() => { setFixing(null); reload(); }} />
    </>
  );
}

/** What macOS holds back: one app, or every app. */
type Held = AppEntry | "all";

/** How to let Tip use an app that macOS holds back. */
function Fix({ held, pane, perApp, onClose }: { held: Held | null; pane: string; perApp: boolean; onClose: () => void }) {
  const [failed, setFailed] = useState(false);
  const app = held === null || held === "all" ? null : held;
  const open = async (): Promise<void> => {
    setFailed(false);
    try {
      if (app) await bridge.allowApp(app.bundle_id);
      else await bridge.requestPermission("control");
      await bridge.openPermissionSettings("control");
    } catch {
      setFailed(true);
    }
  };
  return (
    <div className="fix">
      <Dialog open={held !== null} title={app ? `Let Tip use ${app.name}` : "Let Tip use your apps"} onClose={onClose} actions={<>
        <Button onClick={onClose}>Close</Button>
        <Button kind="primary" data-safe onClick={() => void open()}>Open System Settings</Button>
      </>}>
        {held !== null && (perApp ? <>
          <p>In System Settings, open Privacy &amp; Security, then {pane}.</p>
          <OverrideGuide whole={false} add={app?.name} />
        </> : <SwitchGuide pane={pane} />)}
        {failed && <p className="problem" role="alert">System Settings did not open. Open it yourself and follow the steps here.</p>}
      </Dialog>
    </div>
  );
}
