import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Panel from "./Panel";

type Calibration = { gamma: number; red: number; green: number; blue: number; white: number; white_mix: number };

const NEUTRAL: Calibration = { gamma: 1, red: 1, green: 1, blue: 1, white: 1, white_mix: 0 };
/// A usual starting point for LEDs: they then follow a screen's mid tones.
const LED_GAMMA = 2.2;

const CHANNELS: { key: "red" | "green" | "blue" | "white"; label: string }[] = [
  { key: "red", label: "Red" },
  { key: "green", label: "Green" },
  { key: "blue", label: "Blue" },
  { key: "white", label: "White (W)" },
];

/// Corrects what the real lights receive so they look like the views: a gamma
/// curve for the mid tones, and a level per channel to balance the white.
/// Changes apply at once, LIVE included, so it can be tuned by eye.
export default function CalibrationPanel() {
  const [calibration, setCalibration] = useState<Calibration | null>(null);

  useEffect(() => {
    invoke<Calibration>("get_calibration").then(setCalibration);
  }, []);

  async function update(changes: Partial<Calibration>) {
    if (!calibration) return;
    const next = { ...calibration, ...changes };
    setCalibration(next);
    setCalibration(await invoke<Calibration>("set_calibration", { calibration: next }));
  }

  if (!calibration) return null;

  return (
    <Panel id="network.calibration" title="Calibration">
      <div className="calibration-grid">
        <label>Gamma</label>
        <input
          type="range"
          min={1}
          max={3}
          step={0.1}
          value={calibration.gamma}
          onChange={(e) => update({ gamma: Number(e.currentTarget.value) })}
        />
        <span className="calibration-value">{calibration.gamma.toFixed(1)}</span>

        {CHANNELS.map(({ key, label }) => (
          <div className="calibration-row" key={key}>
            <label>{label}</label>
            <input
              type="range"
              min={0}
              max={100}
              step={1}
              value={Math.round(calibration[key] * 100)}
              onChange={(e) => update({ [key]: Number(e.currentTarget.value) / 100 })}
            />
            <span className="calibration-value">{Math.round(calibration[key] * 100)} %</span>
          </div>
        ))}

        <label title="Pastels and whites use the white LED">White mix</label>
        <input
          type="range"
          min={0}
          max={100}
          step={1}
          value={Math.round(calibration.white_mix * 100)}
          onChange={(e) => update({ white_mix: Number(e.currentTarget.value) / 100 })}
        />
        <span className="calibration-value">{Math.round(calibration.white_mix * 100)} %</span>
      </div>

      <div className="outliner-actions">
        <button className="btn" onClick={() => update({ gamma: LED_GAMMA })}>
          LED gamma ({LED_GAMMA})
        </button>
        <button className="btn" onClick={() => update(NEUTRAL)}>
          Reset
        </button>
      </div>

      <p className="hint">
        Only the real lights are corrected; the views show the show as designed. Without gamma, LEDs make mid tones far too
        bright: start at {LED_GAMMA}, raise it if the gradients still look washed out. Lower a channel to balance the
        white, e.g. Blue or White if it looks too cold. White mix lights pastels and whites with the white LED instead
        of mixing R, G and B: a pink becomes red plus white. At 100 % every grey goes to W.
      </p>
    </Panel>
  );
}
