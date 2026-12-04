import { ReactNode, useEffect, useRef, useState } from "react";

const MIN_WIDTH = 300;
const MAX_WIDTH = 760;

interface Props {
  /// Where the width is remembered between launches.
  storageKey: string;
  defaultWidth: number;
  /// Tabs across the top, if the sidebar has several.
  tabs?: { id: string; label: string }[];
  tab?: string;
  onTab?: (id: string) => void;
  children: ReactNode;
}

/// A page's left column, followed by a splitter that resizes it.
export default function Sidebar({ storageKey, defaultWidth, tabs, tab, onTab, children }: Props) {
  const [width, setWidth] = useState(() => {
    const saved = Number(localStorage.getItem(storageKey));
    return Number.isFinite(saved) && saved > 0 ? Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, saved)) : defaultWidth;
  });
  const resizing = useRef(false);

  useEffect(() => {
    function onMove(event: MouseEvent) {
      if (!resizing.current) return;
      setWidth(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, event.clientX)));
    }
    function onUp() {
      if (!resizing.current) return;
      resizing.current = false;
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
    }
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, []);

  useEffect(() => localStorage.setItem(storageKey, String(width)), [storageKey, width]);

  return (
    <>
      <div className="sidebar" style={{ width }}>
        {tabs && (
          <nav className="tabstrip">
            {tabs.map((t) => (
              <button key={t.id} className={t.id === tab ? "tab active" : "tab"} onClick={() => onTab?.(t.id)}>
                {t.label}
              </button>
            ))}
          </nav>
        )}
        <div className="tab-panel">{children}</div>
      </div>
      <div
        className="sidebar-resizer"
        onMouseDown={(event) => {
          event.preventDefault();
          resizing.current = true;
          document.body.style.cursor = "col-resize";
          document.body.style.userSelect = "none";
        }}
      />
    </>
  );
}
