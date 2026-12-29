import "./app-icon.css";

/** The membrane: a soft square whose sides curve in a little. */
export const MEMBRANE = "M6 2.5Q20 6 34 2.5Q38 2 37.5 6Q34 20 37.5 34Q38 38 34 37.5Q20 34 6 37.5Q2 38 2.5 34Q6 20 2.5 6Q2 2 6 2.5Z";

/** The app's own icon, or its first letter on the membrane when there is none. */
export function AppIcon({ name, png, size = 32 }: { name: string; png: string | null; size?: number }) {
  if (png) return <img className="app-icon" src={`data:image/png;base64,${png}`} width={size} height={size} alt="" />;
  return (
    <svg className="app-icon" width={size} height={size} viewBox="0 0 40 40" aria-hidden="true">
      <path d={MEMBRANE} />
      <text x="20" y="27" textAnchor="middle">{[...name][0]?.toUpperCase()}</text>
    </svg>
  );
}
