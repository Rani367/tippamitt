import { type ReactNode, useState } from "react";
import { AppIcon } from "../main/app-icon.tsx";
import { MITT_BOX, MITT_SVG } from "./tree.ts";
import "./guide.css";

/** Good first apps: useful, already on every Mac, and easy to undo mistakes in. */
export const STARTERS = ["Finder", "Calendar", "Notes", "Safari"] as const;

export function MittMark({ className }: { className?: string }) {
  return <svg className={`mitt ${className ?? ""}`} viewBox={MITT_BOX} aria-hidden="true" dangerouslySetInnerHTML={{ __html: MITT_SVG }} />;
}

/** Marks what to press: an outline, and the mitt on it. */
function Target({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <span className={`mac-target ${className}`}>{children}<MittMark className="mac-mitt" /></span>;
}

function OurIcon({ size = 22 }: { size?: number }) {
  return (
    <svg className="mac-ours" width={size} height={size} viewBox="0 0 40 40" aria-hidden="true">
      <rect width="40" height="40" rx="9" />
      <g transform="translate(18 31) scale(0.56)" dangerouslySetInnerHTML={{ __html: MITT_SVG }} />
    </svg>
  );
}

function Pane({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mac" aria-hidden="true">
      <div className="mac-bar"><span className="mac-back" />{title}</div>
      <div className="mac-body">{children}</div>
    </div>
  );
}

const PlusMinus = ({ children }: { children: ReactNode }) => <div className="mac-foot">{children}<span className="mac-minus">−</span></div>;

const Row = ({ icon, name, end }: { icon: ReactNode; name: string; end?: ReactNode }) => <div className="mac-row">{icon}<span>{name}</span><span className="mac-end">{end}</span></div>;

interface Step { words: ReactNode; screen: ReactNode }

// The words in these drawings are the ones in System Settings on macOS 27.3 (26C62).
const PANE = "System & App Protection Override";

const add: Step = {
  words: <>Press <b>+</b>, then choose <b>Tippamitt</b> under Recently Requested.</>,
  screen: (
    <Pane title={PANE}>
      <div className="mac-list"><p className="mac-note">Apps that can override system and app protections will appear here.</p><PlusMinus><Target className="is-plus">+</Target></PlusMinus></div>
      <div className="mac-menu is-add"><p>Recently Requested</p><span className="is-hot"><OurIcon size={18} />Tippamitt</span><i /><span>Choose App…</span></div>
    </Pane>
  ),
};

const sheet = (whole: boolean): ReactNode => {
  const wide = <span className="mac-button">Override System Protections</span>;
  const some = <span className="mac-button">Choose Apps</span>;
  return (
    <Pane title={PANE}>
      <div className="mac-sheet">
        <OurIcon size={36} />
        <p>Your Mac will not be able to keep your data private and secure if you allow this app to override system protections.</p>
        <p>You can choose specific apps for this app to control instead.</p>
        <div className="mac-stack">{whole ? <><Target>{wide}</Target>{some}</> : <>{wide}<Target>{some}</Target></>}</div>
      </div>
    </Pane>
  );
};

const CHOSEN: Step[] = [
  add,
  { words: <>Press <b>Choose Apps</b>.</>, screen: sheet(false) },
  {
    words: <>Pick the apps I may use. {STARTERS.slice(0, -1).join(", ")} and {STARTERS.at(-1)} are a good start.</>,
    screen: (
      <Pane title="Choose Apps for “Tippamitt” to Control">
        <div className="mac-grid">
          {[...STARTERS, "Mail", "Photos"].map((name, i) => <span key={name} className={i < STARTERS.length ? "is-picked" : undefined}><AppIcon name={name} png={null} size={34} />{name}</span>)}
        </div>
        <MittMark className="mac-mitt is-grid" />
      </Pane>
    ),
  },
  {
    words: <>For each app, choose <b>Ask First</b> or <b>Always</b>. With Ask First, macOS checks with you each time.</>,
    screen: (
      <Pane title="Tippamitt">
        <p className="mac-note is-left">Choose when this app can control each app that appears here as you would.</p>
        <div className="mac-list">
          {STARTERS.slice(0, 3).map((name, i) => <Row key={name} icon={<AppIcon name={name} png={null} size={22} />} name={name} end={i === 0 ? <Target><span className="mac-popup">Always</span></Target> : <span className="mac-popup">Ask First</span>} />)}
        </div>
        <div className="mac-menu is-rule"><span>Ask First</span><span className="is-hot">Always</span></div>
      </Pane>
    ),
  },
];

const WHOLE: Step[] = [
  add,
  { words: <>Press <b>Override System Protections</b>.</>, screen: sheet(true) },
  {
    words: <>Read what macOS says, then allow it. It shows several strong warnings, and they are true: I could then use every app.</>,
    screen: (
      <Pane title={PANE}>
        <div className="mac-list">
          <Row icon={<OurIcon />} name="Tippamitt" end={<span className="mac-dim">Control your entire Mac and all apps</span>} />
          <PlusMinus><span className="mac-plus">+</span></PlusMinus>
        </div>
      </Pane>
    ),
  },
];

/** Tippamitt is in the list already, and one more app has to join it. */
const more = (app: string): Step[] => [
  {
    words: <>Open <b>Tippamitt</b> in the list.</>,
    screen: (
      <Pane title={PANE}>
        <div className="mac-list">
          <Target className="is-row"><Row icon={<OurIcon />} name="Tippamitt" end={<span className="mac-dim">4 apps</span>} /></Target>
          <PlusMinus><span className="mac-plus">+</span></PlusMinus>
        </div>
      </Pane>
    ),
  },
  {
    words: <>Press <b>+</b> and choose <b>{app}</b>.</>,
    screen: (
      <Pane title="Tippamitt">
        <p className="mac-note is-left">Choose when this app can control each app that appears here as you would.</p>
        <div className="mac-list">
          {STARTERS.slice(0, 2).map((name) => <Row key={name} icon={<AppIcon name={name} png={null} size={22} />} name={name} end={<span className="mac-popup">Always</span>} />)}
          <PlusMinus><Target className="is-plus">+</Target></PlusMinus>
        </div>
      </Pane>
    ),
  },
  {
    words: <>For {app}, choose <b>Ask First</b> or <b>Always</b>.</>,
    screen: (
      <Pane title="Tippamitt">
        <p className="mac-note is-left">Choose when this app can control each app that appears here as you would.</p>
        <div className="mac-list">
          <Row icon={<AppIcon name={app} png={null} size={22} />} name={app} end={<Target><span className="mac-popup">Ask First</span></Target>} />
          <Row icon={<AppIcon name="Finder" png={null} size={22} />} name="Finder" end={<span className="mac-popup">Always</span>} />
        </div>
      </Pane>
    ),
  },
];

/** The exact path through System Settings on macOS 27.3 and later, one drawing for each step. */
export function OverrideGuide({ whole, add: app }: { whole: boolean; add?: string }) {
  const steps = app ? more(app) : whole ? WHOLE : CHOSEN;
  const [at, setAt] = useState(0);
  const now = Math.min(at, steps.length - 1);
  return (
    <div className="guide">
      <div className="guide-stage">{steps[now]!.screen}</div>
      <ol className="guide-steps">
        {steps.map((step, i) => (
          <li key={i}>
            <button tabIndex={0} type="button" aria-current={i === now ? "step" : undefined} onClick={() => setAt(i)}>
              <span className="guide-number">{i === now ? <MittMark /> : `${i + 1}.`}</span>
              <span>{step.words}</span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** One switch to turn on: microphone, screen recording, and Accessibility before macOS 27.3. */
export function SwitchGuide({ pane }: { pane: string }) {
  return (
    <div className="guide">
      <div className="guide-stage is-short">
        <Pane title={pane}>
          <div className="mac-list"><Row icon={<OurIcon />} name="Tippamitt" end={<Target><span className="mac-switch" /></Target>} /></div>
        </Pane>
      </div>
      <p className="guide-one">In System Settings, open Privacy &amp; Security, then {pane}, and turn on <b>Tippamitt</b>.</p>
    </div>
  );
}
