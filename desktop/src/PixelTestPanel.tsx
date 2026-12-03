import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Panel from "./Panel";

type TestColor = "white" | "red" | "green" | "blue" | "w";

const COLORS: { value: TestColor; label: string }[] = [
  { value: "white", label: "All (RGB + W)" },
  { value: "red", label: "Red" },
  { value: "green", label: "Green" },
  { value: "blue", label: "Blue" },
  { value: "w", label: "White LED (W)" },
];

/// How long each LED stays lit while chasing: slow enough to count along the
/// bar by eye.
const CHASE_MS = 400;

type Props = {
  barCount: number;
  pixelsPerBar: number;
  /// The bar under test, which is also the bar selected in the outliner and views.
  bar: number;
  onSelectBar: (bar: number) => void;
  reversed: boolean;
  onReversedChange: (bar: number, reversed: boolean) => void;
};

/// Lights one LED of one bar at a time in place of the show, to check that
/// what the views draw lands on the same LED of the real rig, and which way
/// each bar is fed.
export default function PixelTestPanel({ barCount, pixelsPerBar, bar, onSelectBar, reversed, onReversedChange }: Props) {
  const [active, setActive] = useState(false);
  // Counted from the bar's base; null lights the whole bar.
  const [pixel, setPixel] = useState<number | null>(0);
  const [color, setColor] = useState<TestColor>("white");
  const [chase, setChase] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setPixel((current) => (current !== null && current >= pixelsPerBar ? 0 : current));
  }, [pixelsPerBar]);

  useEffect(() => {
    if (!active) {
      invoke("clear_pixel_test");
      setError(null);
      return;
    }
    invoke("set_pixel_test", { bar, pixel, color }).then(
      () => setError(null),
      (err) => setError(String(err)),
    );
  }, [active, bar, pixel, color]);

  // Leaving the Objects tab hands the rig back to the show.
  useEffect(() => {
    return () => {
      invoke("clear_pixel_test");
    };
  }, []);

  useEffect(() => {
    if (!active || !chase) return;
    const timer = setInterval(() => {
      setPixel((current) => ((current ?? -1) + 1) % pixelsPerBar);
    }, CHASE_MS);
    return () => clearInterval(timer);
  }, [active, chase, pixelsPerBar]);

  function stepPixel(delta: number) {
    setChase(false);
    setPixel((current) => ((current ?? 0) + delta + pixelsPerBar) % pixelsPerBar);
  }

  function stepBar(delta: number) {
    onSelectBar((bar + delta + barCount) % barCount);
  }

  return (
    <Panel id="objects.pixeltest" title="Pixel test">
      <label className="pixel-test-toggle">
        <input type="checkbox" checked={active} onChange={(e) => setActive(e.currentTarget.checked)} />
        Light the LEDs one by one (replaces the show)
      </label>

      {active && (
        <>
          <div className="pixel-test-row">
            <span className="pixel-test-label">Bar</span>
            <button className="btn" onClick={() => stepBar(-1)} title="Previous bar">
              ◀
            </button>
            <span className="pixel-test-value">
              {bar + 1} / {barCount}
            </span>
            <button className="btn" onClick={() => stepBar(1)} title="Next bar">
              ▶
            </button>
          </div>

          <div className="pixel-test-row">
            <span className="pixel-test-label">LED</span>
            <button className="btn" onClick={() => stepPixel(-1)} title="LED below">
              ◀
            </button>
            <span className="pixel-test-value">{pixel === null ? "all" : `${pixel + 1} / ${pixelsPerBar}`}</span>
            <button className="btn" onClick={() => stepPixel(1)} title="LED above">
              ▶
            </button>
            <button
              className={pixel === null ? "btn active" : "btn"}
              onClick={() => {
                setChase(false);
                setPixel(pixel === null ? 0 : null);
              }}
            >
              Whole bar
            </button>
          </div>

          <div className="pixel-test-row">
            <span className="pixel-test-label">Color</span>
            <select value={color} onChange={(e) => setColor(e.currentTarget.value as TestColor)}>
              {COLORS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
            <label className="pixel-test-toggle">
              <input
                type="checkbox"
                checked={chase}
                onChange={(e) => {
                  const on = e.currentTarget.checked;
                  if (on && pixel === null) setPixel(0);
                  setChase(on);
                }}
              />
              Chase up the bar
            </label>
          </div>

          <label className="pixel-test-toggle">
            <input type="checkbox" checked={reversed} onChange={(e) => onReversedChange(bar, e.currentTarget.checked)} />
            Bar {bar + 1} is fed from the top (reversed)
          </label>

          {error && (
            <ul className="preflight-errors">
              <li>{error}</li>
            </ul>
          )}

          <p className="hint">
            LED 1 is the bottom of the bar. If the top LED lights instead, tick “reversed” for that bar. The master fader
            dims the test, and it only reaches the real rig while LIVE.
          </p>
        </>
      )}
    </Panel>
  );
}
