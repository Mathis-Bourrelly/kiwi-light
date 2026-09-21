import { ReactNode, useState } from "react";

const STORAGE_PREFIX = "kiwi.panel.";

function readOpen(id: string, fallback: boolean): boolean {
  try {
    const stored = localStorage.getItem(STORAGE_PREFIX + id);
    return stored === null ? fallback : stored === "open";
  } catch {
    // Private windows and locked-down profiles throw on storage access. A
    // panel that cannot remember its state is still a working panel.
    return fallback;
  }
}

interface Props {
  /// Stable key the open/closed state is remembered under.
  id: string;
  title: string;
  /// A short count or status shown next to the title, e.g. "39 effects".
  badge?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}

/// A collapsible section of the sidebar.
///
/// The panel is one tab's worth of tools stacked in a column, and it has grown
/// past what fits on a screen: the effect wall, the presets, the editor and its
/// parameters all at once. Folding a section away is what keeps the one you are
/// working in reachable without scrolling past the ones you are not — and the
/// choice sticks, so a console set up the way an operator likes stays that way.
export default function Panel({ id, title, badge, defaultOpen = true, children }: Props) {
  const [open, setOpen] = useState(() => readOpen(id, defaultOpen));

  function toggle() {
    const next = !open;
    setOpen(next);
    try {
      localStorage.setItem(STORAGE_PREFIX + id, next ? "open" : "closed");
    } catch {
      // Not being able to remember it is not a reason to refuse to fold it.
    }
  }

  return (
    <section className={open ? "panel" : "panel panel-closed"}>
      <h2 className="panel-header" onClick={toggle} title={open ? "Collapse" : "Expand"}>
        <span className="panel-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="panel-title">{title}</span>
        {badge !== undefined && <span className="panel-badge">{badge}</span>}
      </h2>
      {open && <div className="panel-body">{children}</div>}
    </section>
  );
}
