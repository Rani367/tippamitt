import { type ReactNode, useState } from "react";
import iconUrl from "../../../assets/tip/export/icon/icon.png?url";
import { AppIcon } from "../main/app-icon.tsx";
import { useLoaded } from "../main/data.ts";
import { Sentence } from "../main/parts.tsx";
import { bridge } from "../shared/index.ts";
import { Mitt } from "../shared/mitt.tsx";
import { t } from "../shared/words.ts";
import "./guide.css";

/** Apps for the drawings: on every Mac. The names are for as long as the real ones are not known. */
const STARTERS: readonly [string, string][] = [["com.apple.finder", "Finder"], ["com.apple.iCal", "Calendar"], ["com.apple.Notes", "Notes"], ["com.apple.Safari", "Safari"], ["com.apple.mail", "Mail"], ["com.apple.Photos", "Photos"]];
/** The first ones are picked in the drawing. */
const PICKED = 4;

/** With the icons and names that they have on this Mac. */
function useStarters(): { id: string; name: string; icon: (size: number) => ReactNode }[] {
  const { value: apps, failed } = useLoaded(() => bridge.apps());
  return STARTERS.map(([id, english]) => {
    const app = apps?.find((a) => a.bundle_id === id);
    // Reading them all takes a moment. Until then the place stays free, so that no letter flashes up.
    return { id, name: app?.name ?? english, icon: (size) => (apps || failed ? <AppIcon name={app?.name ?? english} png={app?.icon_png_base64 ?? null} size={size} /> : <span style={{ width: size, height: size }} />) };
  });
}

/** Marks what to press: an outline, and the mitt on it. */
function Target({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <span className={`mac-target ${className}`}>{children}<Mitt className="mac-mitt" /></span>;
}

const OurIcon = ({ size = 22 }: { size?: number }) => <img className="mac-ours" src={iconUrl} width={size} height={size} alt="" />;

/** A page of System Settings, or without a title one of its sheets. */
function Pane({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <div className="mac" aria-hidden="true">
      {title && <div className="mac-bar"><span className="mac-back" />{title}</div>}
      <div className="mac-body">{children}</div>
    </div>
  );
}

const PlusMinus = ({ children }: { children: ReactNode }) => <div className="mac-foot">{children}<span className="mac-minus">−</span></div>;

const Row = ({ icon, name, end }: { icon: ReactNode; name: string; end?: ReactNode }) => <div className="mac-row">{icon}<span>{name}</span><span className="mac-end">{end}</span></div>;

interface Step { words: ReactNode; screen: ReactNode }

/** Words with what is printed on a button among them. */
const press = (text: string, button: string): ReactNode => <Sentence text={text} button={<b>{button}</b>} />;

// The words in these drawings are the ones in System Settings on macOS 27.3 (26C62).
const pane = (): string => t("System & App Protection Override");

const add = (): Step => ({
  words: <Sentence text={t("In System Settings, press {plus}, then choose {app}.")} plus={<b>+</b>} app={<b>Tippamitt</b>} />,
  screen: (
    <Pane title={pane()}>
      <div className="mac-list"><p className="mac-note">{t("Apps that can override system and app protections will appear here.")}</p><PlusMinus><Target className="is-plus">+</Target></PlusMinus></div>
      <div className="mac-menu is-add"><p>{t("Recently Requested")}</p><span className="is-hot"><OurIcon size={18} />Tippamitt</span><i /><span>{t("Choose App…")}</span></div>
    </Pane>
  ),
});

const sheet = (whole: boolean): ReactNode => {
  const wide = <span className="mac-button">{t("Override System Protections")}</span>;
  const some = <span className="mac-button">{t("Choose Apps")}</span>;
  return (
    <Pane title={pane()}>
      <div className="mac-sheet">
        <OurIcon size={36} />
        <p>{t("Your Mac will not be able to keep your data private and secure if you allow this app to override system protections.")}</p>
        <p>{t("You can choose specific apps for this app to control instead.")}</p>
        <div className="mac-stack">{whole ? <><Target>{wide}</Target>{some}</> : <>{wide}<Target>{some}</Target></>}</div>
      </div>
    </Pane>
  );
};

function Grid() {
  return (
    <Pane title={t("Choose Apps for “{app}” to Control", { app: "Tippamitt" })}>
      <div className="mac-grid">{useStarters().map(({ id, name, icon }, i) => <span key={id} className={i < PICKED ? "is-picked" : undefined}>{icon(34)}{name}</span>)}</div>
      <Mitt className="mac-mitt is-grid" />
    </Pane>
  );
}

function Rules() {
  const popup = <span className="mac-popup">{t("Always")}</span>;
  return (
    <Pane title="Tippamitt">
      <p className="mac-note is-start">{t("Choose when this app can control each app that appears here as you would.")}</p>
      <div className="mac-list">{useStarters().slice(0, 3).map(({ id, name, icon }, i) => <Row key={id} icon={icon(22)} name={name} end={i === 0 ? <Target>{popup}</Target> : popup} />)}</div>
      <div className="mac-menu is-rule"><span>{t("Ask First")}</span><span className="is-hot">{t("Always")}</span></div>
    </Pane>
  );
}

const chosen = (): Step[] => [
  add(),
  { words: press(t("Press {button}."), t("Choose Apps")), screen: sheet(false) },
  { words: t("Pick the apps where I may help."), screen: <Grid /> },
  { words: press(t("Set each one to {button}, so that your Mac doesn’t keep asking."), t("Always")), screen: <Rules /> },
];

/** The five things macOS lists, in its own words. Each has a lock and wants its own OK. */
const review = (): [string, string][] => [
  [t("Control Your Mac, Apps, and Settings"), t("Use your Mac and apps, and change any setting")],
  [t("Read and Monitor Everything"), t("See everything you type, which could reveal passwords, and every window and app, including ones in the background")],
  [t("Read, Change, Delete, and Export All Your Data"), t("Access your emails, your messages, and more, as well as anything added in the future and from other user accounts")],
  [t("View Hidden and Recently Deleted Photos"), t("Access and take action on your hidden photos, as well as any you hide or delete in the future")],
  [t("View History and Browse As You on Websites"), t("Access current and future browsing history, and take action on websites you’re signed in to now and any you sign in to later, including bank and medical accounts")],
];

const Lock = ({ open }: { open: boolean }) => <svg className="mac-lock" viewBox="0 0 16 16" aria-hidden="true"><path d={open ? "M5 7V4.6A3 3 0 0 1 10.8 3.6" : "M5 7V5A3 3 0 0 1 11 5V7"} /><rect x="3" y="7" width="10" height="7" rx="1.6" /></svg>;

const whole = (): Step[] => [
  add(),
  { words: press(t("Press {button}."), t("Override System Protections")), screen: sheet(true) },
  {
    words: <Sentence text={t("Your Mac lists five things I can do then. Press {ok} on each, then {allow}.")} ok={<b>{t("OK")}</b>} allow={<b>{t("Allow")}</b>} />,
    screen: (
      <Pane>
        <div className="mac-review">
          <p><b>{t("Your Mac will not be able to protect your data from “{app}”.", { app: "Tippamitt" })}</b><br />{t("To continue, review what this app will be able to do.")}</p>
          <ul>
            {review().map(([title, detail], i) => (
              <li key={title}>
                <Lock open={i < 2} />
                <span><b>{title}</b><span>{detail}</span></span>
                {i === 2 ? <Target><span className="mac-button">{t("OK")}</span></Target> : <span className={i < 2 ? "mac-button is-undo" : "mac-button"}>{i < 2 ? t("Undo") : t("OK")}</span>}
              </li>
            ))}
          </ul>
          <span className="mac-button">{t("Allow System & App Protection Override")}</span>
        </div>
      </Pane>
    ),
  },
  {
    words: t("Use Touch ID or your password. That’s it, and we go on here."),
    screen: (
      <Pane title={pane()}>
        <div className="mac-list">
          <Row icon={<OurIcon />} name="Tippamitt" end={<span className="mac-dim">{t("Control your entire Mac and all apps")}</span>} />
          <PlusMinus><span className="mac-plus">+</span></PlusMinus>
        </div>
      </Pane>
    ),
  },
];

/** Many people press what the mitt points at in the drawing. That brings the real thing to the front, as the button below does. */
const Stage = ({ short, onOpen, children }: { short?: boolean; onOpen?: () => void; children: ReactNode }) => <div className={short ? "guide-stage is-short" : "guide-stage"} onClick={onOpen}>{children}</div>;

/** The exact path through System Settings on macOS 27.3 and later, one drawing for each step. */
export function OverrideGuide({ whole: everything, onOpen }: { whole: boolean; onOpen?: () => void }) {
  const steps = everything ? whole() : chosen();
  const [at, setAt] = useState(0);
  const now = Math.min(at, steps.length - 1);
  return (
    <div className="guide">
      <Stage onOpen={onOpen}>{steps[now]!.screen}</Stage>
      <ol className="guide-steps">
        {steps.map((step, i) => (
          <li key={i}>
            <button tabIndex={0} type="button" aria-current={i === now ? "step" : undefined} aria-description={t("Shows a picture of this step")} onClick={() => setAt(i)}>
              <span className="guide-number">{i === now ? <Mitt /> : `${i + 1}.`}</span>
              <span>{step.words}</span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** One switch to turn on: microphone, screen recording, and Accessibility before macOS 27.3. */
export function SwitchGuide({ pane: title, onOpen }: { pane: string; onOpen?: () => void }) {
  return (
    <div className="guide">
      <Stage short onOpen={onOpen}>
        <Pane title={title}>
          <div className="mac-list"><Row icon={<OurIcon />} name="Tippamitt" end={<Target><span className="mac-switch" /></Target>} /></div>
        </Pane>
      </Stage>
      <p className="guide-one"><Sentence text={t("Press {button}, and turn on {app} in the list.")} button={<b>{t("Open System Settings")}</b>} app={<b>Tippamitt</b>} /></p>
    </div>
  );
}
