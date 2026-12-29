import { type ReactNode, useState } from "react";
import { AppIcon } from "../main/app-icon.tsx";
import { SHAPES } from "../shared/tip/geometry.ts";
import "./guide.css";

/** Apps for the drawings: on every Mac. */
const STARTERS = ["Finder", "Calendar", "Notes", "Safari"] as const;

/** Tip's mitt with its cuff, for the drawings: it marks what to press. The cuff keeps it from reading as a heart. */
const MITT_SVG = `<path class="mitt-hand" d="${SHAPES.mitt}"/><path class="mitt-cuff" d="${SHAPES.cuff}"/>`;

export function MittMark({ className }: { className?: string }) {
  return <svg className={`mitt ${className ?? ""}`} viewBox="-24 -47 56 58" aria-hidden="true" dangerouslySetInnerHTML={{ __html: MITT_SVG }} />;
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

// The words in these drawings are the ones in System Settings on macOS 27.3 (26C62).
const PANE = "System & App Protection Override";

const add: Step = {
  words: <>In System Settings, press <b>+</b>, then choose <b>Tippamitt</b>.</>,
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
    words: <>Pick the apps where I may help.</>,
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
    words: <>Set each one to <b>Always</b>, so that your Mac doesn’t keep asking.</>,
    screen: (
      <Pane title="Tippamitt">
        <p className="mac-note is-left">Choose when this app can control each app that appears here as you would.</p>
        <div className="mac-list">
          {STARTERS.slice(0, 3).map((name, i) => <Row key={name} icon={<AppIcon name={name} png={null} size={22} />} name={name} end={i === 0 ? <Target><span className="mac-popup">Always</span></Target> : <span className="mac-popup">Always</span>} />)}
        </div>
        <div className="mac-menu is-rule"><span>Ask First</span><span className="is-hot">Always</span></div>
      </Pane>
    ),
  },
];

/** The five things macOS lists, in its own words. Each has a lock and wants its own OK. */
const REVIEW: readonly [string, string][] = [
  ["Control Your Mac, Apps, and Settings", "Use your Mac and apps, and change any setting"],
  ["Read and Monitor Everything", "See everything you type, which could reveal passwords, and every window and app, including ones in the background"],
  ["Read, Change, Delete, and Export All Your Data", "Access your emails, your messages, and more, as well as anything added in the future and from other user accounts"],
  ["View Hidden and Recently Deleted Photos", "Access and take action on your hidden photos, as well as any you hide or delete in the future"],
  ["View History and Browse As You on Websites", "Access current and future browsing history, and take action on websites you’re signed in to now and any you sign in to later, including bank and medical accounts"],
];

const Lock = ({ open }: { open: boolean }) => <svg className="mac-lock" viewBox="0 0 16 16" aria-hidden="true"><path d={open ? "M5 7V4.6A3 3 0 0 1 10.8 3.6" : "M5 7V5A3 3 0 0 1 11 5V7"} /><rect x="3" y="7" width="10" height="7" rx="1.6" /></svg>;

const WHOLE: Step[] = [
  add,
  { words: <>Press <b>Override System Protections</b>.</>, screen: sheet(true) },
  {
    words: <>Your Mac lists five things I can do then. Press <b>OK</b> on each, then <b>Allow</b>.</>,
    screen: (
      <Pane>
        <div className="mac-review">
          <p><b>Your Mac will not be able to protect your data from “Tippamitt”.</b><br />To continue, review what this app will be able to do.</p>
          <ul>
            {REVIEW.map(([title, detail], i) => (
              <li key={title}>
                <Lock open={i < 2} />
                <span><b>{title}</b><span>{detail}</span></span>
                {i === 2 ? <Target><span className="mac-button">OK</span></Target> : <span className={i < 2 ? "mac-button is-undo" : "mac-button"}>{i < 2 ? "Undo" : "OK"}</span>}
              </li>
            ))}
          </ul>
          <span className="mac-button">Allow System &amp; App Protection Override</span>
        </div>
      </Pane>
    ),
  },
  {
    words: <>Use Touch ID or your password. That’s it, and we go on here.</>,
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

/** Many people press what the mitt points at in the drawing. That brings the real thing to the front, as the button below does. */
const Stage = ({ short, onOpen, children }: { short?: boolean; onOpen?: () => void; children: ReactNode }) => <div className={short ? "guide-stage is-short" : "guide-stage"} onClick={onOpen}>{children}</div>;

/** The exact path through System Settings on macOS 27.3 and later, one drawing for each step. */
export function OverrideGuide({ whole, onOpen }: { whole: boolean; onOpen?: () => void }) {
  const steps = whole ? WHOLE : CHOSEN;
  const [at, setAt] = useState(0);
  const now = Math.min(at, steps.length - 1);
  return (
    <div className="guide">
      <Stage onOpen={onOpen}>{steps[now]!.screen}</Stage>
      <ol className="guide-steps">
        {steps.map((step, i) => (
          <li key={i}>
            <button tabIndex={0} type="button" aria-current={i === now ? "step" : undefined} aria-description="Shows a picture of this step" onClick={() => setAt(i)}>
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
export function SwitchGuide({ pane, onOpen }: { pane: string; onOpen?: () => void }) {
  return (
    <div className="guide">
      <Stage short onOpen={onOpen}>
        <Pane title={pane}>
          <div className="mac-list"><Row icon={<OurIcon />} name="Tippamitt" end={<Target><span className="mac-switch" /></Target>} /></div>
        </Pane>
      </Stage>
      <p className="guide-one">Press <b>Open System Settings</b>, and turn on <b>Tippamitt</b> in the list.</p>
    </div>
  );
}
