import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface ThumbnailStrip {
  columns: number;
  rows: number;
  frames: number;
  fps: number;
  data: string[];
}

interface Loop {
  columns: number;
  rows: number;
  fps: number;
  images: ImageData[];
}

// ---------------------------------------------------------------------------
// Fetching
//
// A panel mounts dozens of thumbnails in the same tick. Each one asks for what
// it needs and the requests are coalesced into a single round trip, so opening
// the library costs one render pass in the engine rather than one per button.
// ---------------------------------------------------------------------------

const cache = new Map<string, Loop>();
const waiting = new Map<string, Array<(loop: Loop) => void>>();
let pending: Array<{ key: string; effect: string; params: Record<string, unknown> }> = [];
let flushScheduled = false;

// A spec that links to a look of the show reads the same before and after
// that look is edited, so its key also carries a stamp that moves each time
// a look is saved: every linked thumbnail on screen then draws again.
let linkStamp = 0;
const stampListeners = new Set<() => void>();

/// After a look of the show is saved or deleted: linked thumbnails redraw.
export function linkedLooksChanged() {
  linkStamp += 1;
  for (const key of cache.keys()) if (key.includes("#link")) cache.delete(key);
  stampListeners.forEach((redraw) => redraw());
}

function cacheKey(effect: string, params: Record<string, unknown>): string {
  const text = `${effect}|${JSON.stringify(params)}`;
  return effect === "look" || text.includes('"effect":"look"') ? `${text}#link${linkStamp}` : text;
}

function decode(strip: ThumbnailStrip, encoded: string): Loop {
  const binary = atob(encoded);
  const pixelsPerFrame = strip.columns * strip.rows;
  const images: ImageData[] = [];
  let read = 0;
  for (let f = 0; f < strip.frames; f += 1) {
    const rgba = new Uint8ClampedArray(pixelsPerFrame * 4);
    for (let p = 0; p < pixelsPerFrame; p += 1) {
      // The strip arrives in grid order — column by column, each column bottom
      // to top — while an ImageData runs row by row from the top left. Row 0 is
      // the floor, so it lands on the bottom line of the image.
      const column = Math.floor(p / strip.rows);
      const row = p % strip.rows;
      const target = ((strip.rows - 1 - row) * strip.columns + column) * 4;
      rgba[target] = binary.charCodeAt(read);
      rgba[target + 1] = binary.charCodeAt(read + 1);
      rgba[target + 2] = binary.charCodeAt(read + 2);
      rgba[target + 3] = 255;
      read += 3;
    }
    images.push(new ImageData(rgba, strip.columns, strip.rows));
  }
  return { columns: strip.columns, rows: strip.rows, fps: strip.fps, images };
}

async function flush() {
  const batch = pending;
  pending = [];
  flushScheduled = false;
  if (batch.length === 0) return;

  const strip = await invoke<ThumbnailStrip>("render_effect_thumbnails", {
    specs: batch.map(({ effect, params }) => ({ effect, params })),
  });

  batch.forEach((request, index) => {
    const loop = decode(strip, strip.data[index]);
    cache.set(request.key, loop);
    waiting.get(request.key)?.forEach((resolve) => resolve(loop));
    waiting.delete(request.key);
  });
}

function requestLoop(effect: string, params: Record<string, unknown>, onReady: (loop: Loop) => void): () => void {
  const key = cacheKey(effect, params);
  const cached = cache.get(key);
  if (cached) {
    onReady(cached);
    return () => {};
  }

  let live = true;
  const guarded = (loop: Loop) => {
    if (live) onReady(loop);
  };

  const queue = waiting.get(key);
  if (queue) {
    queue.push(guarded);
  } else {
    waiting.set(key, [guarded]);
    pending.push({ key, effect, params });
  }

  if (!flushScheduled) {
    flushScheduled = true;
    queueMicrotask(flush);
  }

  return () => {
    live = false;
  };
}

// ---------------------------------------------------------------------------
// Playback
//
// One clock drives every thumbnail on screen: a wall of buttons animating in
// step costs a single rAF loop, and they all show the same moment of their own
// loop, which reads as one panel rather than dozens of independent toys.
// ---------------------------------------------------------------------------

type Tick = (elapsedSeconds: number) => void;
const tickers = new Set<Tick>();
let rafHandle: number | null = null;
let startedAt = 0;

function runClock(now: number) {
  const elapsed = (now - startedAt) / 1000;
  tickers.forEach((tick) => tick(elapsed));
  rafHandle = tickers.size > 0 ? requestAnimationFrame(runClock) : null;
}

function subscribe(tick: Tick): () => void {
  tickers.add(tick);
  if (rafHandle === null) {
    startedAt = performance.now();
    rafHandle = requestAnimationFrame(runClock);
  }
  return () => {
    tickers.delete(tick);
    if (tickers.size === 0 && rafHandle !== null) {
      cancelAnimationFrame(rafHandle);
      rafHandle = null;
    }
  };
}

interface Props {
  effect: string;
  params: Record<string, unknown>;
}

/// A looping miniature of what an effect actually looks like, rendered by the
/// engine itself rather than mimicked here — so a button never promises
/// something the rig won't do.
export default function EffectThumbnail({ effect, params }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [loop, setLoop] = useState<Loop | null>(null);
  const [, redraw] = useState(0);
  useEffect(() => {
    const onChange = () => redraw((n) => n + 1);
    stampListeners.add(onChange);
    return () => {
      stampListeners.delete(onChange);
    };
  }, []);

  const key = cacheKey(effect, params);
  useEffect(() => {
    setLoop(cache.get(key) ?? null);
    return requestLoop(effect, params, setLoop);
    // The key covers both the effect and its parameters; re-reading them here
    // would re-fetch on every render, since the params object is rebuilt.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!loop || !canvas) return;

    const context = canvas.getContext("2d");
    if (!context) return;

    // Upscaling goes through a second canvas because putImageData ignores the
    // transform: the frame is laid down at grid size, then stretched, and the
    // browser's smoothing is what turns discrete LEDs into something that reads
    // like light rather than a spreadsheet.
    const source = document.createElement("canvas");
    source.width = loop.columns;
    source.height = loop.rows;
    const sourceContext = source.getContext("2d");
    if (!sourceContext) return;

    let shown = -1;

    // The canvas carries as many real device pixels as it occupies on screen.
    // Left at a fixed size it would be stretched a second time by the browser,
    // and that second stretch is pure blur — it adds no detail, it only softens
    // the one the engine did render.
    const resize = () => {
      const ratio = window.devicePixelRatio || 1;
      const width = Math.round(canvas.clientWidth * ratio);
      const height = Math.round(canvas.clientHeight * ratio);
      if (width === 0 || height === 0) return;
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
        // A resize clears the canvas and resets the context.
        context.imageSmoothingEnabled = true;
        context.imageSmoothingQuality = "high";
        shown = -1;
      }
    };

    const draw = (elapsed: number) => {
      resize();
      const index = Math.floor(elapsed * loop.fps) % loop.images.length;
      if (index === shown) return;
      shown = index;
      sourceContext.putImageData(loop.images[index], 0, 0);
      context.clearRect(0, 0, canvas.width, canvas.height);
      context.drawImage(source, 0, 0, canvas.width, canvas.height);
    };

    draw(0);
    return subscribe(draw);
  }, [loop]);

  return <canvas ref={canvasRef} className="effect-thumb" aria-hidden="true" />;
}
