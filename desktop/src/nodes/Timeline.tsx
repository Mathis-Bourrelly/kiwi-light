import { useEffect, useRef, useState } from "react";
import EffectThumbnail from "../EffectThumbnail";
import { Clip, clipEnd, displayName, EffectSpec, GNode, MAX_TRACKS, secondsLabel, Timeline as TimelineData } from "./graph";

/// Where the sequence is, read from the engine: the second it was at `at`,
/// run on from there between two reads.
export type PlayheadClock = { time: number; at: number };

interface Props {
  timeline: TimelineData;
  nodes: GNode[];
  specOf: (nodeId: string) => EffectSpec | null;
  selectedClip: string | null;
  /// The node selected below: its clips are outlined.
  linkedNode: string | null;
  playhead: PlayheadClock | null;
  /// Where a look being dragged would land, drawn as an outline.
  dropHint: { track: number; time: number; length: number } | null;
  onChange: (timeline: TimelineData) => void;
  onSelectClip: (id: string | null) => void;
}

const MIN_PX = 6;
const MAX_PX = 120;
const TRACK_HEIGHT = 46;
const DRAG_THRESHOLD = 4;

/// Clips snap to half seconds, or to tenths with Shift.
export function snap(seconds: number, fine: boolean) {
  const step = fine ? 0.1 : 0.5;
  return Math.round(Math.round(seconds / step) * step * 100) / 100;
}

function Playhead({ clock, end, loop, px }: { clock: PlayheadClock; end: number; loop: boolean; px: number }) {
  const [time, setTime] = useState(clock.time);
  useEffect(() => {
    let frame = 0;
    const run = () => {
      let t = clock.time + (performance.now() - clock.at) / 1000;
      if (end > 0) t = loop ? t % end : Math.min(t, end);
      setTime(t);
      frame = requestAnimationFrame(run);
    };
    frame = requestAnimationFrame(run);
    return () => cancelAnimationFrame(frame);
  }, [clock, end, loop]);
  return <div className="tl-playhead" style={{ left: time * px }} />;
}

/// A sequence's time: tracks of clips, counted in seconds. Clips are moved
/// and stretched by hand and snap to half seconds (Shift for tenths); the
/// corner handle sets the fade in.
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
  const px = timeline.pxPerSecond;
  const end = Math.max(0, ...timeline.clips.map(clipEnd));
  const [width, setWidth] = useState(1200);
  const total = Math.max(30, Math.ceil(end + 15), Math.ceil(width / px));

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
        const time = pointer / current.pxPerSecond;
        const next = Math.min(MAX_PX, Math.max(MIN_PX, current.pxPerSecond * Math.exp(-event.deltaY * 0.002)));
        onChange({ ...current, pxPerSecond: next });
        requestAnimationFrame(() => {
          el!.scrollLeft = time * next - (event.clientX - box.left);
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
        const length = Math.max(e.shiftKey ? 0.1 : 0.5, snap(clip.length + delta, e.shiftKey));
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
    onChange({ ...timeline, pxPerSecond: Math.min(MAX_PX, Math.max(MIN_PX, timeline.pxPerSecond * factor)) });
  }

  function removeTrack(track: number) {
    if (timeline.tracks <= 1 || timeline.clips.some((c) => c.track === track)) return;
    onChange({
      ...timeline,
      tracks: timeline.tracks - 1,
      clips: timeline.clips.map((c) => (c.track > track ? { ...c, track: c.track - 1 } : c)),
    });
  }

  // A mark every second, labelled as often as they fit.
  const labelEvery = [1, 2, 5, 10, 30].find((n) => n * px >= 30) ?? 60;
  const seconds = Array.from({ length: total + 1 }, (_, i) => i);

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
          {end > 0 ? secondsLabel(end) : "empty"}
        </span>
        <span className="tl-spacer" />
        <span className="ne-hint tl-keys">Drag to move · edge to stretch · corner to fade · Shift for tenths · Ctrl + wheel to zoom</span>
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
              {seconds
                .filter((s) => s % labelEvery === 0)
                .map((s) => (
                  <span key={s} className="tl-bar-mark" style={{ left: s * px }}>
                    {s < 60 ? `${s}s` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`}
                  </span>
                ))}
            </div>
            <div
              className="tl-lanes"
              style={{
                backgroundSize: `${px / 2}px ${TRACK_HEIGHT}px, ${px * labelEvery}px ${TRACK_HEIGHT}px`,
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
                          title={`${node ? displayName(node) : "No look attached"} · ${secondsLabel(clip.length)}`}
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
                    <div className="tl-drop" style={{ left: dropHint.time * px, width: dropHint.length * px }} />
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
