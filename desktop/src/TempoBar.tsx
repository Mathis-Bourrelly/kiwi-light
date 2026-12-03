import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Tempo = { bpm: number; beat: number };
type Clock = Tempo & { at: number };

/// How often the count is read back from the engine. Between two reads the
/// window runs it on by itself, so the lights on screen stay smooth.
const RESYNC_MS = 1000;

/// The show's tempo: BPM, TAP, halve/double, and four lights blinking on the
/// beat, beat one of the bar in a colour of its own. T taps from anywhere in
/// the window that is not a text field.
export default function TempoBar({ compact = false }: { compact?: boolean }) {
  const [clock, setClock] = useState<Clock>({ bpm: 120, beat: 0, at: performance.now() });
  const [beat, setBeat] = useState(0);
  const [typed, setTyped] = useState<string | null>(null);
  const clockRef = useRef(clock);
  clockRef.current = clock;

  function adopt(tempo: Tempo) {
    setClock({ ...tempo, at: performance.now() });
  }

  async function read() {
    adopt(await invoke<Tempo>("get_tempo"));
  }

  async function tap() {
    adopt(await invoke<Tempo>("tap_tempo"));
  }

  async function setBpm(bpm: number) {
    if (!Number.isFinite(bpm)) return;
    adopt(await invoke<Tempo>("set_bpm", { bpm }));
  }

  async function resync() {
    adopt(await invoke<Tempo>("resync_beat"));
  }

  useEffect(() => {
    read();
    const timer = window.setInterval(read, RESYNC_MS);
    let frame = 0;
    const run = () => {
      const c = clockRef.current;
      setBeat(c.beat + ((performance.now() - c.at) / 1000) * (c.bpm / 60));
      frame = requestAnimationFrame(run);
    };
    frame = requestAnimationFrame(run);
    return () => {
      window.clearInterval(timer);
      cancelAnimationFrame(frame);
    };
  }, []);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      if (event.code === "KeyT" && !event.ctrlKey && !event.metaKey && !event.repeat) {
        event.preventDefault();
        tap();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const inBar = ((Math.floor(beat) % 4) + 4) % 4;
  const glow = 1 - (beat - Math.floor(beat));

  function commit() {
    if (typed !== null) setBpm(Number(typed.replace(",", ".")));
    setTyped(null);
  }

  return (
    <div className={compact ? "tempo-bar compact" : "tempo-bar"}>
      <div className="tempo-lights" onClick={resync} title="Click on the first beat of a bar to put the count back on it">
        {[0, 1, 2, 3].map((i) => (
          <span
            key={i}
            className={`tempo-light${i === 0 ? " one" : ""}`}
            style={{ opacity: i === inBar ? 0.35 + 0.65 * glow : 0.18 }}
          />
        ))}
      </div>
      <input
        className="tempo-bpm"
        value={typed ?? clock.bpm.toFixed(1)}
        onChange={(e) => setTyped(e.currentTarget.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setTyped(null);
            e.currentTarget.blur();
          }
        }}
        title="Beats per minute: type a value"
      />
      <span className="tempo-unit">BPM</span>
      {!compact && (
        <>
          <button className="tempo-small" onClick={() => setBpm(clock.bpm / 2)} title="Half time">
            ½×
          </button>
          <button className="tempo-small" onClick={() => setBpm(clock.bpm * 2)} title="Double time">
            2×
          </button>
        </>
      )}
      <button className="tempo-tap" onClick={tap} title="Tap along to the beat (or press T)">
        TAP
      </button>
    </div>
  );
}
