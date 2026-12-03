import { useEffect, useRef, useState } from "react";
import EffectThumbnail from "../EffectThumbnail";
import { Clip, clipEnd, displayName, EffectSpec, GNode, MAX_TRACKS, Timeline as TimelineData } from "./graph";

/// Where the show is, read from the engine: the beat at `at` and the tempo
/// to run it on from there between two reads.
export type PlayheadClock = { beat: number; at: number; bpm: number };

interface Props {
  timeline: TimelineData;
  nodes: GNode[];
  specOf: (nodeId: string) => EffectSpec | null;
  selectedClip: string | null;
  /// The node selected below: its clips are outlined.
  linkedNode: string | null;
  playhead: PlayheadClock | null;
  /// Where a look being dragged would land, drawn as an outline.
  dropHint: { track: number; beat: number; length: number } | null;
  onChange: (timeline: TimelineData) => void;
  onSelectClip: (id: string | null) => void;
}

const MIN_PX = 3;
const MAX_PX = 60;
const TRACK_HEIGHT = 46;
const DRAG_THRESHOLD = 4;

function snap(beats: number, fine: boolean) {
  const step = fine ? 0.25 : 1;
  return Math.round(beats / step) * step;
}

function Playhead({ clock, end, loop, px }: { clock: PlayheadClock; end: number; loop: boolean; px: number }) {
  const [beat, setBeat] = useState(clock.beat);
  useEffect(() => {
    let frame = 0;
    const run = () => {
      let b = clock.beat + ((performance.now() - clock.at) / 1000) * (clock.bpm / 60);
      if (end > 0) b = loop ? b % end : Math.min(b, end);
      setBeat(b);
      frame = requestAnimationFrame(run);
    };
    frame = requestAnimationFrame(run);
    return () => cancelAnimationFrame(frame);
  }, [clock, end, loop]);
  return <div className="tl-playhead" style={{ left: beat * px }} />;
}

/// The show's time: tracks of clips, counted in bars of four beats. Clips
/// are moved and stretched by hand and snap to the beat (Shift for quarter
/// beats); the corner handle sets the fade in.
export default function Timeline({
  timeline,
  nodes,
  specOf,
  selectedClip,
  linkedNode,
  playhead,
  dropHint,
  onChange,
  onSelectClip,
}: Props) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const timelineRef = useRef(timeline);
  timelineRef.current = timeline;
  const px = timeline.pxPerBeat;
  const end = Math.max(0, ...timeline.clips.map(clipEnd));
  const [width, setWidth] = useState(1200);
  const total = Math.max(64, Math.ceil((end + 32) / 4) * 4, Math.ceil(width / px / 4) * 4);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setWidth(el.clientWidth));
    observer.observe(el);
    // Wheel scrolls along the show; Ctrl + wheel zooms it around the pointer.
    function onWheel(event: WheelEvent) {
      event.preventDefault();
      const current = timelineRef.current;
      if (event.ctrlKey) {
        const box = el!.getBoundingClientRect();
        const pointer = event.clientX - box.left + el!.scrollLeft;
        const beat = pointer / current.pxPerBeat;
        const next = Math.min(MAX_PX, Math.max(MIN_PX, current.pxPerBeat * Math.exp(-event.deltaY * 0.002)));
        onChange({ ...current, pxPerBeat: next });
        requestAnimationFrame(() => {
          el!.scrollLeft = beat * next - (event.clientX - box.left);
        });
      } else {
        el!.scrollLeft += event.deltaY + event.deltaX;
      }
    }
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      observer.disconnect();
      el.removeEventListener("wheel", onWheel);
    };
  }, []);

  function update(clip: Clip) {
    const current = timelineRef.current;
    onChange({ ...current, clips: current.clips.map((c) => (c.id === clip.id ? clip : c)) });
  }

  /// One gesture on a clip: moving it, stretching it, or setting its fade.
  function onClipDown(event: React.PointerEvent, clip: Clip, mode: "move" | "resize" | "fade") {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    onSelectClip(clip.id);
    const startX = event.clientX;
    let started = false;

    const move = (e: PointerEvent) => {
      const lane =
        mode === "move"
          ? (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-lane]")
          : null;
      const track = lane ? Number(lane.dataset.lane) : clip.track;
      if (!started && Math.abs(e.clientX - startX) < DRAG_THRESHOLD && track === clip.track) return;
      started = true;
      const delta = (e.clientX - startX) / px;
      if (mode === "move") {
        update({ ...clip, start: Math.max(0, snap(clip.start + delta, e.shiftKey)), track });
      } else if (mode === "resize") {
        const length = Math.max(e.shiftKey ? 0.25 : 1, snap(clip.length + delta, e.shiftKey));
        update({ ...clip, length, fade: Math.min(clip.fade, length) });
      } else {
        update({ ...clip, fade: Math.min(clip.length, Math.max(0, snap(clip.fade + delta, true))) });
      }
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("ne-grabbing");
    };
    document.body.classList.add("ne-grabbing");
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function zoom(factor: number) {
    onChange({ ...timeline, pxPerBeat: Math.min(MAX_PX, Math.max(MIN_PX, timeline.pxPerBeat * factor)) });
  }

  function removeTrack(track: number) {
    if (timeline.tracks <= 1 || timeline.clips.some((c) => c.track === track)) return;
    onChange({
      ...timeline,
      tracks: timeline.tracks - 1,
      clips: timeline.clips.map((c) => (c.track > track ? { ...c, track: c.track - 1 } : c)),
    });
  }

  const barEvery = px * 4 < 26 ? 4 : 1;
  const bars = Array.from({ length: Math.ceil(total / 4) }, (_, i) => i);

  return (
    <div className="tl">
      <div className="tl-bar">
        <span className="ne-section-title">Timeline</span>
        <button
          className={timeline.loop ? "ne-chip on" : "ne-chip"}
          onClick={() => onChange({ ...timeline, loop: !timeline.loop })}
          title="Start again from the top at the end"
        >
          ↺ Loop
        </button>
        <button
          className="ne-chip"
          onClick={() => onChange({ ...timeline, tracks: Math.min(MAX_TRACKS, timeline.tracks + 1) })}
          disabled={timeline.tracks >= MAX_TRACKS}
          title="Clips on several tracks at once play stacked"
        >
          ＋ Track
        </button>
        <span className="tl-length">
          {end > 0 ? `${Math.floor(end / 4)} bars${end % 4 ? ` ${end % 4} beats` : ""}` : "empty"}
        </span>
        <span className="tl-spacer" />
        <span className="ne-hint tl-keys">Drag to move · edge to stretch · corner to fade · Shift for ¼ beats · Ctrl + wheel to zoom</span>
        <button className="ne-chip" onClick={() => zoom(1 / 1.4)} title="Zoom out">
          −
        </button>
        <button className="ne-chip" onClick={() => zoom(1.4)} title="Zoom in">
          ＋
        </button>
      </div>

      <div className="tl-body">
        <div className="tl-heads">
          <div className="tl-head-ruler" />
          {Array.from({ length: timeline.tracks }, (_, track) => (
            <div key={track} className="tl-head" style={{ height: TRACK_HEIGHT }}>
              <span>T{track + 1}</span>
              {timeline.tracks > 1 && !timeline.clips.some((c) => c.track === track) && (
                <button className="tl-head-remove" onClick={() => removeTrack(track)} title="Remove this empty track">
                  ✕
                </button>
              )}
            </div>
          ))}
        </div>

        <div className="tl-scroll" ref={scrollRef} onPointerDown={() => onSelectClip(null)}>
          <div className="tl-content" style={{ width: total * px }}>
            <div className="tl-ruler">
              {bars
                .filter((bar) => bar % barEvery === 0)
                .map((bar) => (
                  <span key={bar} className="tl-bar-mark" style={{ left: bar * 4 * px }}>
                    {bar + 1}
                  </span>
                ))}
            </div>
            <div
              className="tl-lanes"
              style={{
                backgroundSize: `${px}px ${TRACK_HEIGHT}px, ${px * 4}px ${TRACK_HEIGHT}px`,
              }}
            >
              {Array.from({ length: timeline.tracks }, (_, track) => (
                <div key={track} className="tl-lane" data-lane={track} style={{ height: TRACK_HEIGHT }}>
                  {timeline.clips
                    .filter((c) => c.track === track)
                    .map((clip) => {
                      const node = nodes.find((n) => n.id === clip.node);
                      const spec = clip.node ? specOf(clip.node) : null;
                      const classes = [
                        "tl-clip",
                        node ? `ne-kind-${node.data.kind}` : "empty",
                        clip.id === selectedClip ? "selected" : "",
                        linkedNode && clip.node === linkedNode ? "linked" : "",
                      ].join(" ");
                      return (
                        <div
                          key={clip.id}
                          className={classes}
                          data-clip={clip.id}
                          style={{ left: clip.start * px, width: Math.max(4, clip.length * px - 1) }}
                          onPointerDown={(e) => onClipDown(e, clip, "move")}
                          title={`${node ? displayName(node) : "No look attached"} · ${clip.length} beats`}
                        >
                          {spec && <EffectThumbnail effect={spec.effect} params={spec.params} />}
                          <span className="tl-clip-name">{node ? displayName(node) : "drop a look here"}</span>
                          {clip.fade > 0 && (
                            <svg className="tl-fade" style={{ width: clip.fade * px }} viewBox="0 0 10 10" preserveAspectRatio="none">
                              <path d="M0 10 L10 0 L0 0 Z" />
                            </svg>
                          )}
                          <span className="tl-fade-handle" onPointerDown={(e) => onClipDown(e, clip, "fade")} title="Drag to fade in" />
                          <span className="tl-resize" onPointerDown={(e) => onClipDown(e, clip, "resize")} title="Drag to change its length" />
                        </div>
                      );
                    })}
                  {dropHint && dropHint.track === track && (
                    <div className="tl-drop" style={{ left: dropHint.beat * px, width: dropHint.length * px }} />
                  )}
                </div>
              ))}
            </div>
            {playhead && <Playhead clock={playhead} end={end} loop={timeline.loop} px={px} />}
          </div>
        </div>
      </div>
    </div>
  );
}

export { TRACK_HEIGHT };
