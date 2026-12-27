import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode, type RefObject } from "react";
import { call } from "./api";
import { clock, limited, peaksOf, wordOf, type Media } from "./media";
import { Button, type Glyph, Icon, useUI } from "./ui";

/** idle: ready or paused. warming: waiting for data. live: playing. blocked: it cannot play. */
export type PlayState = "idle" | "warming" | "live" | "blocked";
const STEP = 5;
const SPEEDS = [1, 1.5, 2, 0.5];
export const nextSpeed = (rate: number) => SPEEDS[(SPEEDS.indexOf(rate) + 1) % SPEEDS.length];

/** Lengths that were read once, so that a row can tell them before it loads again. */
export const lengths = new Map<string, number>();

/** Where an element stands, told by its own events. */
export function usePlayback(el: RefObject<HTMLMediaElement | null>, address: string, turn: number) {
  const [state, setState] = useState<PlayState>("warming");
  const [length, setLength] = useState(lengths.get(address) ?? 0);
  useLayoutEffect(() => {
    const it = el.current;
    if (!it) return;
    setState("warming");
    setLength(lengths.get(address) ?? 0);
    const rest = () => setState((now) => (now === "blocked" ? now : it.paused ? "idle" : it.readyState > 2 ? "live" : "warming"));
    const events: Record<string, () => void> = {
      emptied: () => setState("warming"),
      waiting: () => setState("warming"),
      playing: () => setState("live"),
      pause: rest,
      ended: rest,
      canplay: rest,
      seeked: rest,
      error: () => setState("blocked"),
      durationchange: () => {
        if (!Number.isFinite(it.duration)) return;
        lengths.set(address, it.duration);
        setLength(it.duration);
      },
    };
    for (const [name, act] of Object.entries(events)) it.addEventListener(name, act);
    return () => {
      for (const [name, act] of Object.entries(events)) it.removeEventListener(name, act);
    };
  }, [turn]);
  return { state, length };
}

/** Calls `paint` with the position whenever it changes, on every frame while it plays. */
function usePosition(el: RefObject<HTMLMediaElement | null> | undefined, turn: number | undefined, paint: (at: number) => void) {
  const latest = useRef(paint);
  latest.current = paint;
  useLayoutEffect(() => {
    const it = el?.current;
    if (!it) return latest.current(0);
    let frame = 0;
    const tick = () => {
      latest.current(it.currentTime);
      cancelAnimationFrame(frame);
      if (!it.paused) frame = requestAnimationFrame(tick);
    };
    tick();
    const events = ["play", "pause", "seeking", "seeked", "timeupdate", "emptied"];
    for (const name of events) it.addEventListener(name, tick);
    return () => {
      cancelAnimationFrame(frame);
      for (const name of events) it.removeEventListener(name, tick);
    };
  }, [el, turn]);
}

/* ---------- Signs and buttons ---------- */

/** The play sign is the mark of the app on its side. Its two strokes turn into the pause bars. */
export const Sign = ({ size }: { size: number }) => (
  <svg className="sign" style={{ width: `${size / 16}rem`, height: `${size / 16}rem` }} viewBox="0 0 24 24" aria-hidden="true">
    <path className="one" d="M7.5 5.2L17 12" />
    <path className="two" d="M17 12L7.5 18.8" />
  </svg>
);

export function BarButton({ id, cmp, icon, label, act, disabled, on, text }: { id: string; cmp: string; icon?: Glyph; label: string; act: () => void; disabled?: boolean; on?: boolean; text?: ReactNode }) {
  return (
    <Button className={text ? "icon-button wordy" : "icon-button"} data-ui={id} data-cmp={cmp} data-tip={label} aria-label={label} aria-pressed={on} disabled={disabled} onClick={act}>
      {icon ? <Icon name={icon} /> : text}
    </Button>
  );
}

/* ---------- The line ---------- */

interface LineProps {
  /** What plays. Without it the line stands at the start. */
  el?: RefObject<HTMLMediaElement | null>;
  turn?: number;
  length: number;
  seek: (at: number) => void;
  label: string;
  cmp: string;
  disabled?: boolean;
  /** The address frames may be read from while somebody points at the line. */
  frames?: string;
}

const steps: Record<string, number> = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 };
/** The position a key asks for, or nothing. */
export function keyed(key: string, at: number, length: number, step = STEP): number | undefined {
  if (key === "Home") return 0;
  if (key === "End") return length;
  return steps[key] ? limited(at + steps[key] * step, 0, length) : undefined;
}

const share = (e: PointerEvent<HTMLElement>) => {
  const box = e.currentTarget.getBoundingClientRect();
  return limited((e.clientX - box.left) / box.width, 0, 1);
};
const told = (at: number, length: number) => (length ? `${clock(at)} of ${clock(length)}` : clock(at));

export function Line({ el, turn, length, seek, label, cmp, disabled, frames }: LineProps) {
  const box = useRef<HTMLSpanElement>(null);
  const done = useRef<HTMLElement>(null);
  const knob = useRef<HTMLElement>(null);
  const [drag, setDrag] = useState(false);
  const [point, setPoint] = useState<number>();
  const put = (share: number) => (done.current!.style.width = knob.current!.style.left = `${limited(share, 0, 1) * 100}%`);
  usePosition(el, turn, (at) => {
    put(length ? at / length : 0);
    box.current!.setAttribute("aria-valuenow", at.toFixed(1));
    box.current!.setAttribute("aria-valuetext", told(at, length));
  });
  // The length may come after the position was painted.
  useLayoutEffect(() => void put(length ? (el?.current?.currentTime ?? 0) / length : 0), [length]);
  const usable = !disabled && length > 0;
  // What does not play yet begins where the pointer lets go, since the line of the player takes the place of this one.
  const move = (at: number) => (el ? seek(at * length) : put(at));
  const end = () => setDrag(false);
  return (
    <span
      ref={box} className={drag ? "timeline drag" : "timeline"} data-ui="player-line" data-cmp={cmp} role="slider" tabIndex={disabled ? -1 : 0} aria-label={label} aria-valuemin={0} aria-valuemax={Math.round(length * 10) / 10} aria-disabled={!usable}
      onPointerDown={(e) => {
        if (!usable || e.button) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag(true);
        move(share(e));
      }}
      onPointerMove={(e) => {
        if (!usable) return;
        setPoint(share(e));
        if (drag) move(share(e));
      }}
      onPointerUp={(e) => {
        end();
        if (drag && !el) seek(share(e) * length);
      }} onPointerCancel={end} onPointerLeave={() => setPoint(undefined)}
    >
      <i />
      <i ref={done} className="done" />
      <b ref={knob} />
      {frames && point !== undefined && <Peek address={frames} at={point * length} share={point} />}
    </span>
  );
}

/** A frame of the video at the place somebody points at. It is read by a video of its own that ends with the pointing. */
function Peek({ address, at, share }: { address: string; at: number; share: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const wanted = useRef(at);
  const ask = useRef<() => void>(undefined);
  const [drawn, setDrawn] = useState(false);
  wanted.current = at;
  useEffect(() => {
    const video = document.createElement("video");
    let live = true;
    let asked = -1;
    const next = () => {
      if (!live || video.readyState < 1 || video.seeking || Math.abs(asked - wanted.current) < 0.05) return;
      asked = wanted.current;
      video.currentTime = asked;
    };
    ask.current = next;
    video.muted = true;
    video.preload = "auto";
    video.onloadedmetadata = next;
    video.onseeked = () => {
      const it = canvas.current;
      if (!live || !it) return;
      it.width = 272;
      it.height = Math.round((272 * video.videoHeight) / (video.videoWidth || 1)) || 152;
      it.getContext("2d")?.drawImage(video, 0, 0, it.width, it.height);
      setDrawn(true);
      next();
    };
    video.onerror = () => live && setDrawn(false);
    video.src = address;
    return () => {
      live = false;
      video.removeAttribute("src");
      video.load();
    };
  }, [address]);
  useEffect(() => ask.current?.(), [at]);
  return (
    <span className="peek" style={{ left: `clamp(3rem, ${share * 100}%, calc(100% - 3rem))` }} aria-hidden="true">
      <canvas ref={canvas} hidden={!drawn} />
      <span className="time">{clock(at)}</span>
    </span>
  );
}

/** The time beside a line. */
export function Time({ el, turn, length }: { el?: RefObject<HTMLMediaElement | null>; turn?: number; length: number }) {
  const at = useRef<HTMLSpanElement>(null);
  usePosition(el, turn, (now) => {
    const text = clock(now);
    if (at.current!.textContent !== text) at.current!.textContent = text;
  });
  return <span className="time" data-cmp="cmp-time" data-field=""><span ref={at}>0:00</span>{length > 0 && ` / ${clock(length)}`}</span>;
}

/* ---------- The shape of a sound ---------- */

const BARS = 110;
const shapes = new Map<string, Promise<number[] | undefined>>();
const known = new Map<string, number[]>();

/** Reads the sound once and measures it. Nothing comes back when the bytes cannot be had. */
function shapeOf(address: string): Promise<number[] | undefined> {
  let shape = shapes.get(address);
  if (!shape) {
    shape = (async () => {
      const { data } = await call("media.sound", { url: address });
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
      const sound = await new OfflineAudioContext(1, 1, 22_050).decodeAudioData(bytes.buffer);
      const peaks = peaksOf(Array.from({ length: sound.numberOfChannels }, (_, i) => sound.getChannelData(i)), BARS);
      if (peaks) known.set(address, peaks);
      return peaks;
    })().catch(() => {
      shapes.delete(address);
      return undefined;
    });
    shapes.set(address, shape);
  }
  return shape;
}

/** The shape once it is measured. `wanted` starts the measuring, which waits for the first press of play. */
function useShape(address: string, wanted: boolean) {
  const [shape, setShape] = useState(known.get(address));
  useEffect(() => {
    if (!wanted || shape) return;
    let live = true;
    void shapeOf(address).then((it) => live && setShape(it));
    return () => void (live = false);
  }, [address, wanted]);
  return shape;
}

const HEIGHT = 36;
function Wave({ shape, el, turn, length, seek, label, cmp }: LineProps & { shape: number[] }) {
  const { settings } = useUI();
  const box = useRef<HTMLCanvasElement>(null);
  const at = useRef(0);
  const [drag, setDrag] = useState(false);
  const draw = (point?: number) => {
    const it = box.current!;
    const width = it.clientWidth;
    const g = it.getContext("2d");
    if (!width || !g) return;
    const dense = devicePixelRatio || 1;
    const tall = it.clientHeight;
    if (it.width !== Math.round(width * dense)) it.width = Math.round(width * dense);
    if (it.height !== Math.round(tall * dense)) it.height = Math.round(tall * dense);
    const style = getComputedStyle(it);
    const [past, rest] = [style.getPropertyValue("--accent"), style.getPropertyValue("--track")];
    // Narrow rows join neighbors, so that every bar stays wide enough to see.
    const count = Math.min(shape.length, Math.max(12, Math.floor(width / 4)));
    const each = width / count;
    const share = length ? at.current / length : 0;
    g.setTransform(dense, 0, 0, dense, 0, 0);
    g.clearRect(0, 0, width, tall);
    for (let i = 0; i < count; i++) {
      const peak = Math.max(...shape.slice(Math.floor((i * shape.length) / count), Math.max(Math.floor(((i + 1) * shape.length) / count), Math.floor((i * shape.length) / count) + 1)));
      const high = Math.max(3, (peak * tall * 28) / HEIGHT);
      const middle = (i + 0.5) / count;
      g.fillStyle = middle <= share || (point !== undefined && middle <= point) ? past : rest;
      g.beginPath();
      g.roundRect(i * each + each * 0.18, (tall - high) / 2, Math.max(1.5, each * 0.64), high, 1.5);
      g.fill();
    }
    it.setAttribute("aria-valuenow", at.current.toFixed(1));
    it.setAttribute("aria-valuetext", told(at.current, length));
  };
  const latest = useRef(draw);
  latest.current = draw;
  usePosition(el, turn, (now) => {
    at.current = now;
    draw();
  });
  useLayoutEffect(() => {
    draw();
    const watch = new ResizeObserver(() => latest.current());
    watch.observe(box.current!);
    return () => watch.disconnect();
  }, [settings.theme, length, shape]);
  return (
    <canvas
      ref={box} className="wave" data-ui="player-line" data-cmp={cmp} role="slider" tabIndex={0} aria-label={label} aria-valuemin={0} aria-valuemax={Math.round(length * 10) / 10}
      onPointerDown={(e) => {
        if (e.button) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag(true);
        if (el) seek(share(e) * length);
      }}
      onPointerMove={(e) => (drag && el ? seek(share(e) * length) : draw(share(e)))}
      onPointerUp={(e) => {
        setDrag(false);
        if (drag && !el) seek(share(e) * length);
      }} onPointerCancel={() => setDrag(false)} onPointerLeave={() => draw()}
    />
  );
}

/* ---------- Faces ---------- */

export interface Acts {
  toggle: () => void;
  seek: (at: number) => void;
  retry: () => void;
  outside: () => void;
}

/** What stands over a picture that cannot be shown. It is solid, so it can be read on any picture. */
export const Notice = ({ text, retry, outside }: { text: string; retry: () => void; outside: () => void }) => (
  <span className="notice" data-cmp="cmp-problem" role="alert">
    <span data-field="">{text}</span>
    <span className="actions">
      <button type="button" className="button" data-ui="media-retry" data-cmp="cmp-retry" onClick={retry}>Try again</button>
      <button type="button" className="button quiet" data-ui="media-outside" data-cmp="cmp-outside" onClick={outside}>Open in browser</button>
    </span>
  </span>
);

interface VideoProps extends Acts {
  name: string;
  state: PlayState;
  el?: RefObject<HTMLMediaElement | null>;
  turn?: number;
  length: number;
  rate: number;
  speed: () => void;
  /** Reading single frames is allowed. */
  frames?: string;
  mini?: boolean;
  full?: boolean;
  small: () => void;
  fill: () => void;
  /** The buttons of the small window. */
  corner?: ReactNode;
  children: ReactNode;
}

/** The picture on top and a solid bar under it. Built from spans, since it may stand inside a paragraph. */
export function VideoFace(p: VideoProps) {
  const [flash, setFlash] = useState({ text: "", n: 0 });
  const [quiet, setQuiet] = useState(false);
  const timer = useRef(0);
  const bar = useRef<HTMLSpanElement>(null);
  const blocked = p.state === "blocked";
  // Only a full screen hides its bar, and never while the keyboard is on it.
  const wake = () => {
    setQuiet(false);
    clearTimeout(timer.current);
    if (p.full && p.state === "live") timer.current = window.setTimeout(() => setQuiet(!bar.current?.querySelector(":focus-visible")), 2200);
  };
  useEffect(() => {
    wake();
    return () => clearTimeout(timer.current);
  }, [p.full, p.state]);
  const keys = (e: KeyboardEvent) => {
    if (blocked || e.ctrlKey || e.altKey || e.metaKey) return;
    const at = keyed(e.key, p.el?.current?.currentTime ?? 0, p.length);
    if (at !== undefined && p.length) {
      p.seek(at);
      if (steps[e.key]) setFlash((f) => ({ text: `${steps[e.key] > 0 ? "+" : "-"}${STEP} s`, n: f.n + 1 }));
    } else if ((e.key === " " && (e.target as Element).matches("[role=slider]")) || e.key === "k") p.toggle();
    else if (e.key === "f" && !p.mini) p.fill();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const word = p.state === "live" || p.state === "warming" ? (p.el ? "Pause" : "Play") : "Play";
  return (
    <span className={p.el ? "video-face started" : "video-face"} onKeyDown={keys} onPointerMove={p.full ? wake : undefined} onFocus={wake}>
      <span className="screen" data-picture="">
        {p.children}
        {!p.el && !blocked && <button type="button" className="starter" data-ui="media-play" data-cmp="cmp-start" aria-label={`Play ${p.name}`} onClick={p.toggle}><Sign size={44} /></button>}
        {flash.n > 0 && <span key={`flash ${flash.n}`} className="notice flash" aria-hidden="true">{flash.text}</span>}
        {blocked && <Notice text="This video can't play right now" retry={p.retry} outside={p.outside} />}
      </span>
      <span ref={bar} className={word === "Pause" ? "bar on" : "bar"} data-icons="" hidden={quiet}>
        <button type="button" className="icon-button" data-ui="player-play" data-cmp="cmp-play" aria-label={word} disabled={blocked} onClick={p.toggle}><Sign size={20} /></button>
        {!p.mini && <Time el={p.el} turn={p.turn} length={p.length} />}
        <Line el={p.el} turn={p.turn} length={p.length} seek={p.seek} label="Position" cmp="cmp-timeline" disabled={blocked} frames={p.mini ? undefined : p.frames} />
        {!p.mini && (
          <>
            <BarButton id="player-speed" cmp="cmp-speed" label={`Speed ${p.rate}x`} text={`${p.rate}x`} disabled={blocked} act={p.speed} />
            <BarButton id="player-small" cmp="cmp-small" icon="small" label="Small window" disabled={blocked} act={p.small} />
            <BarButton id="player-full" cmp="cmp-full" icon="full" label={p.full ? "Leave full screen" : "Full screen"} disabled={blocked} act={p.fill} />
          </>
        )}
        {p.corner}
      </span>
    </span>
  );
}

interface SoundProps extends Acts {
  media: Media;
  name: string;
  state: PlayState;
  el?: RefObject<HTMLMediaElement | null>;
  turn?: number;
  length: number;
  loop: boolean;
  setLoop: () => void;
  mini?: boolean;
  corner?: ReactNode;
}

export function SoundFace(p: SoundProps) {
  const shape = useShape(p.media.address, !!p.el);
  const on = p.state === "live" || (p.state === "warming" && !!p.el);
  const line = { el: p.el, turn: p.turn, length: p.length, seek: p.seek, label: `Position in ${p.name}`, cmp: "cmp-shape" };
  const keys = (e: KeyboardEvent) => {
    if (!(e.target as Element).matches("[role=slider]")) return;
    const at = keyed(e.key, p.el?.current?.currentTime ?? 0, p.length, 0.5);
    if (at !== undefined && p.length) p.seek(at);
    else if (e.key === " ") p.toggle();
    else return;
    e.preventDefault();
  };
  return (
    <span className={`${on ? "sound on" : "sound"}${p.mini ? " narrow" : ""}`} onKeyDown={keys}>
      <button type="button" className="sound-play" data-ui={p.el ? "player-play" : "media-play"} data-cmp="cmp-play" aria-label={`${on ? "Pause" : "Play"} ${p.name}`} disabled={p.state === "blocked"} onClick={p.toggle}><Sign size={24} /></button>
      {p.state === "blocked" ? (
        <span className="sound-stop" role="alert" data-cmp="cmp-problem">
          <span>This sound can't play right now</span>
          <button type="button" className="button" data-ui="media-retry" data-cmp="cmp-retry" onClick={p.retry}>Try again</button>
          <button type="button" className="button quiet" data-ui="media-outside" data-cmp="cmp-outside" onClick={p.outside}>Open in browser</button>
        </span>
      ) : (
        <span className="sound-body">
          <span className="sound-head">
            {!p.mini && <b data-cmp="cmp-name" data-field="" data-label="">{p.media.beside ? wordOf(p.media) : p.name}</b>}
            <Time el={p.el} turn={p.turn} length={p.length} />
          </span>
          {shape && p.length ? <Wave {...line} shape={shape} /> : <Line {...line} />}
        </span>
      )}
      <span className="sound-tools" data-icons="">
        {!p.mini && <BarButton id="player-loop" cmp="cmp-loop" icon="loop" label={`Loop ${p.name}`} on={p.loop} act={p.setLoop} />}
        {p.corner}
      </span>
    </span>
  );
}
