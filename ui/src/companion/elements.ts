type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Record<string, string | boolean | EventListener>, ...children: Child[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  // WebKit skips buttons with the Tab key unless they ask for it. See the note in controls/index.tsx.
  if (tag === "button" || tag === "textarea") el.tabIndex = 0;
  for (const [name, value] of Object.entries(props)) {
    if (typeof value === "function") el.addEventListener(name, value);
    else if (value === true) el.setAttribute(name, "");
    else if (value !== false) el.setAttribute(name, value);
  }
  el.append(...children.filter((c): c is Node | string => c !== null && c !== undefined && c !== false));
  return el;
}
