import logo from "./assets/kiwi_light.svg";
import { Engine } from "./useEngine";

export type Page = "play" | "create" | "setup";

const PAGES: { id: Page; label: string; title: string }[] = [
  { id: "play", label: "Play", title: "Fire cues and sequences during the show" },
  { id: "create", label: "Create", title: "Build looks and sequences with nodes" },
  { id: "setup", label: "Setup", title: "Place the bars, patch, calibrate, connect OBS" },
];

interface Props {
  engine: Engine;
  page: Page;
  onPage: (page: Page) => void;
  onFiles: () => void;
  onSettings: () => void;
}

/// Always on screen, whatever the page: where you are, what is playing, and
/// the two controls an operator must never have to look for — the master and
/// the blackout.
export default function TopBar({ engine, page, onPage, onFiles, onSettings }: Props) {
  const { version, mode, sequence, cues, currentCue, master, blackout } = engine;
  const playing = sequence?.name
    ? `${sequence.name}${sequence.step != null ? ` · ${sequence.step + 1}/${sequence.steps}` : ""}${sequence.waiting_for_go ? " · waiting for GO" : ""}`
    : (cues[currentCue] ?? "—");

  return (
    <header className="topbar">
      <span className="topbar-brand">
        <img src={logo} alt="" className="titlebar-logo" />
        KIWI LIGHT
        {version && (
          <span className="titlebar-version" title={`Built ${version.built_at} UTC from ${version.commit}`}>
            v{version.version}
          </span>
        )}
      </span>

      <nav className="topbar-pages">
        {PAGES.map((p) => (
          <button key={p.id} className={page === p.id ? "topbar-page on" : "topbar-page"} onClick={() => onPage(p.id)} title={p.title}>
            {p.label}
          </button>
        ))}
      </nav>

      <div className="topbar-playing" title="What the bars are playing">
        <span className={sequence?.name ? "topbar-dot live" : "topbar-dot"} />
        <span className="topbar-playing-name">{playing}</span>
      </div>

      <div className="topbar-right">
        <label className="topbar-master" title="Master intensity">
          <span>Master</span>
          <input type="range" min={0} max={1} step={0.01} value={master} onChange={(e) => engine.setMaster(Number(e.currentTarget.value))} />
          <span className="topbar-value">{Math.round(master * 100)}%</span>
        </label>
        <button className={blackout ? "btn btn-danger active" : "btn btn-danger"} onClick={engine.toggleBlackout}>
          ■ BLACKOUT
        </button>
        <button
          className={`status-chip mode-${mode}`}
          onClick={() => onPage("setup")}
          title={mode === "simulation" ? "Only the simulator: arm the output in Setup" : "Sending to the bars"}
        >
          {mode === "simulation" ? "SIMULATION" : mode.toUpperCase()}
        </button>
        <button className="btn" onClick={onFiles} title="Open, save, import and export shows">
          File
        </button>
        <button className="icon-btn" title="Settings" onClick={onSettings}>
          ⚙
        </button>
      </div>
    </header>
  );
}
