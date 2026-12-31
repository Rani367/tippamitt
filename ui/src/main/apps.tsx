import { memo, useEffect, useMemo, useRef, useState } from "react";
import { OverrideGuide, SwitchGuide } from "../onboarding/guide.tsx";
import { bridge, type AppEntry, type AppRule } from "../shared/index.ts";
import { Button, Dialog, type Option, Segmented, TextField } from "../shared/controls/index.tsx";
import { t } from "../shared/words.ts";
import { AppIcon } from "./app-icon.tsx";
import { useLoaded, usePermissions, useTongue } from "./data.ts";
import { Failed, Heading, Problem, Waiting } from "./parts.tsx";

const rules = (): Option<AppRule>[] => [{ value: "ask", label: t("Ask") }, { value: "never", label: t("Never") }];

const byName = (a: AppEntry, b: AppEntry): number => a.name.localeCompare(b.name);

/** The apps with a rule of their own. Every other app is allowed. */
export const exceptions = (apps: readonly AppEntry[]): AppEntry[] => apps.filter((a) => a.rule !== "allow").sort(byName);

/** Apps whose name has every word that was typed, whatever the accents. */
export const matching = (apps: readonly AppEntry[], text: string): AppEntry[] => {
  const plain = (s: string): string => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const words = plain(text).split(/\s+/).filter(Boolean);
  return apps.filter((a) => words.every((w) => plain(a.name).includes(w))).sort(byName);
};

export const Apps = memo(function Apps() {
  useTongue();
  const { value: apps, slow, failed, reload, set } = useLoaded(() => bridge.apps());
  const permissions = usePermissions();
  const [adding, setAdding] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shown = useMemo(() => exceptions(apps ?? []), [apps]);
  const add = useRef<HTMLButtonElement>(null);
  const control = permissions?.control;
  const inside = apps?.filter((a) => a.allowed_by_macos).length ?? 0;

  // macOS can change what is allowed at any time, also while this page is open. Reading all the apps is work, so only then.
  const known = useRef(control);
  useEffect(() => {
    if (known.current && known.current !== control) reload();
    known.current = control;
  }, [control, reload]);
  // One app more or less is no other state.
  useEffect(() => {
    if (control !== "some_apps") return;
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, [control, reload]);
  // The guide has led there, and the button that opened it is gone.
  useEffect(() => {
    if (control !== "granted" || !opening) return;
    setOpening(false);
    requestAnimationFrame(() => add.current?.focus());
  }, [control, opening]);

  const change = async (app: AppEntry, rule: AppRule): Promise<void> => {
    const put = (r: AppRule): void => set((all) => all.map((a) => (a.bundle_id === app.bundle_id ? { ...a, rule: r } : a)));
    setError(null);
    put(rule);
    try {
      await bridge.setAppRule(app.bundle_id, rule);
    } catch {
      put(app.rule);
      setError(t("{app} is back to how it was, because that could not be saved. Try again.", { app: app.name }));
    }
  };

  return (
    <>
      <Heading title={t("Apps")} aside={apps ? <Button ref={add} onClick={() => setAdding(true)}>{t("Add an app")}</Button> : undefined}>
        <p className="page-lead">{t("Tip works in every app. List the ones where you want it otherwise.")}</p>
      </Heading>
      {control && control !== "granted" && (
        <div className="notice is-row">
          <p>{control === "some_apps" ? inside === 1 ? t("macOS lets Tip into one app so far.") : t("macOS lets Tip into {n} apps so far.", { n: inside }) : t("macOS isn’t letting Tip in yet.")}</p>
          <Button kind="primary" onClick={() => setOpening(true)}>{permissions.per_app_control ? t("Open up the whole Mac") : t("Let Tip in")}</Button>
        </div>
      )}
      <Problem words={error} />
      {failed && !apps ? <Failed title={t("Your apps could not be loaded")} retry={reload} /> : !apps ? <Waiting slow={slow} />
        : shown.length === 0 ? <p className="quiet">{t("No exceptions.")}</p> : (
          <ul className="rows">
            {shown.map((app) => (
              <li key={app.bundle_id} className="app">
                <AppIcon name={app.name} png={app.icon_png_base64} size={36} />
                <div className="app-words"><h2><bdi>{app.name}</bdi></h2><p className="quiet">{app.rule === "never" ? t("Tip stays out") : t("Tip asks before going in")}</p></div>
                <Segmented label={t("Rule for {app}", { app: app.name })} hideLabel value={app.rule} options={rules()} onChange={(rule) => void change(app, rule)} />
                <Button kind="plain" onClick={() => { void change(app, "allow"); add.current?.focus(); }}>{t("Remove")}<span className="sr-only"> {app.name}</span></Button>
              </li>
            ))}
          </ul>
        )}
      <Add open={adding} apps={apps ?? []} onClose={() => setAdding(false)} onPick={(app) => { setAdding(false); void change(app, "never"); }} />
      <OpenUp open={opening} pane={permissions?.control_name ?? "Accessibility"} whole={permissions?.per_app_control ?? false} onClose={() => { setOpening(false); reload(); }} />
    </>
  );
});

/** Picks one app for the list. It starts on Never, and Ask is one click further. */
function Add({ open, apps, onClose, onPick }: { open: boolean; apps: readonly AppEntry[]; onClose: () => void; onPick: (app: AppEntry) => void }) {
  const [search, setSearch] = useState("");
  const free = useMemo(() => matching(apps.filter((a) => a.rule === "allow"), search), [apps, search]);
  useEffect(() => { if (open) setSearch(""); }, [open]);
  return (
    <Dialog open={open} title={t("Add an app")} onClose={onClose} actions={<Button onClick={onClose}>{t("Cancel")}</Button>}>
      <TextField label={t("Search")} type="search" data-safe value={search} autoComplete="off" spellCheck={false} onChange={setSearch} />
      <p className="sr-only" role="status">{search ? free.length === 1 ? t("1 app found") : t("{n} apps found", { n: free.length }) : ""}</p>
      {free.length === 0 ? <p className="quiet">{search ? t("No app called “{name}”", { name: search }) : t("Every app is on the list.")}</p> : (
        <ul className="picks">
          {free.map((app) => <li key={app.bundle_id}><button tabIndex={0} type="button" onClick={() => onPick(app)}><AppIcon name={app.name} png={app.icon_png_base64} size={28} /><bdi>{app.name}</bdi></button></li>)}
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
      <Dialog open={open} title={whole ? t("Open up the whole Mac") : t("Let Tip in")} onClose={onClose} actions={<>
        <Button onClick={onClose}>{t("Close")}</Button>
        <Button kind="primary" data-safe onClick={() => void go()}>{t("Open System Settings")}</Button>
      </>}>
        {open && (whole ? <OverrideGuide whole onOpen={() => void go()} /> : <SwitchGuide pane={t(pane)} onOpen={() => void go()} />)}
        {failed && <p className="problem" role="alert">{t("System Settings did not open. Open it yourself, then follow the steps here.")}</p>}
      </Dialog>
    </div>
  );
}
