import CueEditor from "../CueEditor";
import Panel from "../Panel";
import RigView from "../RigView";
import { formatKeyCode, Keymap, ShortcutEnabledMap } from "../keymap";
import { Engine } from "../useEngine";
import Sidebar from "./Sidebar";

interface Props {
  engine: Engine;
  keymap: Keymap;
  shortcutEnabled: ShortcutEnabledMap;
}

/// During the show: the cues to fire, and the rig as it lights up.
export default function PlayPage({ engine, keymap, shortcutEnabled }: Props) {
  const { cues, currentCue } = engine;
  const keys = [
    shortcutEnabled.nextCue && `${formatKeyCode(keymap.nextCue)} = next cue`,
    shortcutEnabled.cueJumpDigits && "1-9 = jump to cue",
    shortcutEnabled.toggleBlackout && `${formatKeyCode(keymap.toggleBlackout)} = blackout`,
  ].filter(Boolean);

  return (
    <div className="workspace">
      <Sidebar storageKey="kiwi-light.sidebarWidth" defaultWidth={420}>
        <Panel id="cues.list" title="Cues" badge={`${cues.length}`}>
          <div className="effect-picker">
            {cues.map((name, index) => (
              <button key={`${name}-${index}`} className={index === currentCue ? "active" : ""} onClick={() => engine.goToCue(index)}>
                {name}
              </button>
            ))}
          </div>
          <p className="hint">{keys.join(" · ") || "Keyboard shortcuts are disabled (Settings)"}</p>
        </Panel>
        <CueEditor effects={engine.effects} onChanged={engine.refreshCues} />
      </Sidebar>
      <RigView engine={engine} keymap={keymap} shortcutEnabled={shortcutEnabled} editable={false} />
    </div>
  );
}
