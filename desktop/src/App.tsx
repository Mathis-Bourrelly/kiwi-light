import { useEffect, useState } from "react";
import NodeEditor from "./nodes/NodeEditor";
import PlayPage from "./pages/PlayPage";
import SetupPage from "./pages/SetupPage";
import SettingsModal from "./SettingsModal";
import ShowFiles from "./ShowFiles";
import TopBar, { Page } from "./TopBar";
import { useEngine } from "./useEngine";
import { Keymap, loadKeymap, loadShortcutEnabled, saveKeymap, saveShortcutEnabled, ShortcutEnabledMap } from "./keymap";
import "./App.css";

const PAGE_KEY = "kiwi-light.page";

/// One window: a bar along the top, and the page below it — Play during the
/// show, Create to build looks and sequences, Setup to arrange and connect
/// the rig.
function App() {
  const engine = useEngine();
  const [page, setPageState] = useState<Page>(() => {
    const saved = localStorage.getItem(PAGE_KEY);
    return saved === "create" || saved === "setup" ? saved : "play";
  });
  const [keymap, setKeymapState] = useState<Keymap>(loadKeymap);
  const [shortcutEnabled, setShortcutEnabledState] = useState<ShortcutEnabledMap>(loadShortcutEnabled);
  const [showSettings, setShowSettings] = useState(false);
  const [showFiles, setShowFiles] = useState(false);

  function setPage(next: Page) {
    setPageState(next);
    localStorage.setItem(PAGE_KEY, next);
  }

  function setKeymap(next: Keymap) {
    setKeymapState(next);
    saveKeymap(next);
  }

  function setShortcutEnabled(next: ShortcutEnabledMap) {
    setShortcutEnabledState(next);
    saveShortcutEnabled(next);
  }

  function openInCreate(item: string) {
    localStorage.setItem("kiwi.create.open", item);
    setPage("create");
  }

  // Show keys: the blackout works on every page; cue keys, GO and 1-9 only
  // off the Create page, where keys edit the graph. Never while typing, nor
  // while a dialog is open (one may be listening for a key to bind).
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) return;
      if (showSettings || showFiles || document.querySelector(".modal-overlay")) return;

      if (shortcutEnabled.toggleBlackout && event.code === keymap.toggleBlackout) {
        event.preventDefault();
        engine.toggleBlackout();
        return;
      }
      if (page === "create") return;
      const own = engine.cueList.findIndex((cue) => cue.key === event.code);
      if (own >= 0) {
        event.preventDefault();
        engine.goToCue(own);
        return;
      }
      // Cues fire on their own (button, key, OBS): this key only moves on a
      // sequence step that waits for it.
      if (shortcutEnabled.nextCue && event.code === keymap.nextCue && engine.sequence?.waiting_for_go) {
        event.preventDefault();
        engine.nextCue();
        return;
      }
      if (!shortcutEnabled.cueJumpDigits) return;
      const digit = Number(event.key);
      if (Number.isInteger(digit) && digit >= 1 && digit <= 9 && digit <= engine.cues.length) {
        engine.goToCue(digit - 1);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  return (
    <main className="app-shell">
      <TopBar engine={engine} page={page} onPage={setPage} onFiles={() => setShowFiles(true)} onSettings={() => setShowSettings(true)} />

      {page === "play" && <PlayPage engine={engine} keymap={keymap} shortcutEnabled={shortcutEnabled} onOpenInCreate={openInCreate} />}
      {page === "create" && (
        <div className="page-create">
          <NodeEditor engine={engine} />
        </div>
      )}
      {page === "setup" && <SetupPage engine={engine} keymap={keymap} shortcutEnabled={shortcutEnabled} />}

      {showFiles && (
        <div className="modal-overlay" onMouseDown={() => setShowFiles(false)}>
          <div className="modal modal-wide" onMouseDown={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span>FILE</span>
              <button className="modal-close" onClick={() => setShowFiles(false)} title="Close">
                ✕
              </button>
            </div>
            <div className="modal-body">
              <ShowFiles presetsVersion={engine.libraryVersion} onChanged={engine.reloadEverything} />
            </div>
          </div>
        </div>
      )}

      {showSettings && (
        <SettingsModal
          version={engine.version}
          keymap={keymap}
          onChangeKeymap={setKeymap}
          shortcutEnabled={shortcutEnabled}
          onChangeShortcutEnabled={setShortcutEnabled}
          onClose={() => setShowSettings(false)}
        />
      )}
    </main>
  );
}

export default App;
