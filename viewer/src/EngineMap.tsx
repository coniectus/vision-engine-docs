import { useEffect, useMemo, useRef, type KeyboardEvent } from "react";
import { kinds } from "./api";
import { say } from "./language/interface";
import { Words } from "./language/Words";
import drawn from "./map.json";
import { IconButton, KindIcon, useData, useUI, Waiting } from "./ui";

/** The regions, in the order of tools/make-map.py. */
const REGIONS = ["Interface", "Sound", "Physics", "Parts and models", "Light and effects", "Characters", "Players and teams", "Shop", "Saving and servers", "Input and camera", "Chat and words", "Scripts and events", "Studio and plugins"];
/** Classes that the examples use together while neither page names the other. */
const PAIRS = [["AudioPlayer", "AudioDeviceOutput"], ["StyleRule", "StyleSheet"], ["Folder", "IntValue"]];
/** Room around a class that belongs to its region. */
const SHORE = 17;
const FOUND = 12;

interface Dot { id: string; x: number; y: number; region: number; size: number; uses: number; near: number[] }
const DOTS = (drawn as unknown as [string, number, number, number, number, number, number[]][]).map(([id, x, y, region, size, uses, near]): Dot => ({ id, x, y, region, size, uses, near }));
const NEAR = new Map(DOTS.map((d) => [d.id, d.near.map((i) => DOTS[i])]));
const BY_USE = [...DOTS].sort((a, b) => b.uses - a.uses || b.size - a.size);
const SHORES = REGIONS.map((name, region) => {
  const own = DOTS.filter((d) => d.region === region);
  const [top, bottom] = [Math.min(...own.map((d) => d.y - d.size)), Math.max(...own.map((d) => d.y + d.size))];
  return { name, region, count: own.length, x: own.reduce((sum, d) => sum + d.x, 0) / own.length, top: top - SHORE, bottom: bottom + SHORE };
  // A small region has the fewest places for its name, so it chooses first.
}).sort((a, b) => a.count - b.count);
const [LEFT, RIGHT] = [Math.min(...DOTS.map((d) => d.x)), Math.max(...DOTS.map((d) => d.x))];
const [TOP, BOTTOM] = [Math.min(...DOTS.map((d) => d.y)), Math.max(...DOTS.map((d) => d.y))];

interface View { scale: number; x: number; y: number }
interface Shown { dots: Dot[]; chosen?: Dot; found: Set<Dot> | null }

/** The name itself, then names that start with the text, then the others. */
const fit = (id: string, needle: string) => (id.toLowerCase() === needle ? 0 : id.toLowerCase().startsWith(needle) ? 1 : 2);

/** Draws the map. It holds no state of its own, so the same view always gives the same picture. */
function paint(canvas: HTMLCanvasElement, view: View, { dots, chosen, found }: Shown, over: Dot | null) {
  const pen = canvas.getContext("2d")!;
  const style = getComputedStyle(canvas);
  const color = (name: string) => style.getPropertyValue(name).trim();
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  const letters = parseFloat(style.fontSize) / 14;
  const X = (x: number) => x * view.scale + view.x;
  const Y = (y: number) => y * view.scale + view.y;
  pen.setTransform(canvas.width / w, 0, 0, canvas.height / h, 0, 0);
  pen.clearRect(0, 0, w, h);
  const near = chosen && NEAR.get(chosen.id)!.filter((d) => dots.includes(d));
  const lit = near ? new Set([chosen, ...near]) : found;
  const tones = REGIONS.map((_, i) => color(`--region-${i + 1}`));

  pen.globalAlpha = 0.15;
  tones.forEach((tone, region) => {
    pen.beginPath();
    for (const d of DOTS) {
      if (d.region !== region) continue;
      const r = (d.size + SHORE) * view.scale;
      pen.moveTo(X(d.x) + r, Y(d.y));
      pen.arc(X(d.x), Y(d.y), r, 0, 7);
    }
    pen.fillStyle = tone;
    pen.fill();
  });
  if (near) {
    pen.globalAlpha = 0.75;
    pen.strokeStyle = color("--accent");
    pen.lineWidth = 1.5;
    pen.beginPath();
    for (const d of near) {
      pen.moveTo(X(chosen.x), Y(chosen.y));
      pen.lineTo(X(d.x), Y(d.y));
    }
    pen.stroke();
  }
  for (const d of dots) {
    pen.globalAlpha = !lit || lit.has(d) ? 1 : 0.3;
    pen.fillStyle = d === chosen ? color("--accent") : tones[d.region];
    pen.beginPath();
    pen.arc(X(d.x), Y(d.y), Math.max(1.6, d.size * view.scale * 0.82), 0, 7);
    pen.fill();
  }
  pen.globalAlpha = 1;

  // Names are written in the order of their worth. One that has no room is left out.
  const taken: number[][] = [];
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  pen.lineJoin = "round";
  pen.lineWidth = 4;
  pen.strokeStyle = color("--bg-input");
  const write = (text: string, x: number, y: number, size: number, weight: number, tone: string, must = false): boolean => {
    pen.font = `${weight} ${size * letters}px ${style.fontFamily}`;
    const half = pen.measureText(text).width / 2 + 3;
    const high = (size * letters) / 2 + 2;
    if (must) {
      x = Math.min(Math.max(x, half + 2), w - half - 2);
      y = Math.min(Math.max(y, high + 2), h - high - 2);
    }
    const box = [x - half, y - high, x + half, y + high];
    if (box[0] < 2 || box[1] < 2 || box[2] > w - 2 || box[3] > h - 2) return false;
    if (!must && taken.some((b) => b[0] < box[2] && b[2] > box[0] && b[1] < box[3] && b[3] > box[1])) return false;
    taken.push(box);
    pen.strokeText(text, x, y);
    pen.fillStyle = tone;
    pen.fillText(text, x, y);
    return true;
  };
  const above = (d: Dot) => Y(d.y) - d.size * view.scale - 9 * letters;
  const close = view.scale > 1.25;
  if (chosen) write(chosen.id, X(chosen.x), above(chosen), 14, 600, color("--accent"), true);
  if (over && over !== chosen) write(over.id, X(over.x), above(over), 13, 600, color("--text-primary"), true);
  for (const d of near ?? found ?? []) write(d.id, X(d.x), above(d), 12, 400, color("--text-primary"));
  // A region says its name above itself, or where else there is room.
  const lines = [0, 0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875];
  for (const { name, region, x, top, bottom } of SHORES) {
    const put = (left: number, y: number, part = 1) => write(say(name), left, y, (close ? 16 : 14) * part, 650, tones[region]);
    const gap = (close ? 12 : 3) * letters;
    const aside = [0, -30, 30, -60, 60].map((by) => X(x) + by * letters);
    if (put(X(x), Y(top) - gap) || put(X(x), Y(bottom) + gap)) continue;
    // Where all is full, a smaller name is better than none.
    [1, 0.75].some((part) => aside.some((left) => put(left, Y(top) - gap, part) || put(left, Y(bottom) + gap, part) || lines.some((at) => put(left, Y(top + (bottom - top) * at), part))));
  }
  if (lit) return;
  let room = close ? Infinity : view.scale * 30;
  for (const d of BY_USE) if (dots.includes(d) && room-- > 0) write(d.id, X(d.x), Y(d.y) + d.size * view.scale + 8 * letters, 12, 400, color("--text-secondary"));
}

/** All classes of the engine as a map: what is used together stands together. */
export function EngineMap() {
  const { route, patch, open, settings } = useUI();
  const canvas = useRef<HTMLCanvasElement>(null);
  const page = useRef<HTMLButtonElement>(null);
  const view = useRef<View>({ scale: 1, x: 0, y: 0 });
  const over = useRef<Dot | null>(null);
  const moved = useRef(false);
  const drag = useRef<{ x: number; y: number; from: View; far: number } | null>(null);
  const read = useData("browse", { kind: "class", hidden: settings.showHidden });
  const about = useMemo(() => new Map(read.data?.items.map((it) => [it.name, it.summary])), [read.data]);
  const needle = (route.filter ?? "").trim().toLowerCase();
  const shown = useMemo((): Shown => {
    const dots = DOTS.filter((d) => about.has(d.id));
    return { dots, chosen: needle ? undefined : dots.find((d) => d.id === route.chart), found: needle ? new Set(BY_USE.filter((d) => about.has(d.id) && d.id.toLowerCase().includes(needle)).sort((a, b) => fit(a.id, needle) - fit(b.id, needle))) : null };
  }, [about, needle, route.chart]);
  const { dots, chosen, found } = shown;
  const now = useRef(shown);
  now.current = shown;

  const frame = useRef(0);
  const draw = () => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => canvas.current?.clientWidth && paint(canvas.current, view.current, now.current, over.current));
  };
  const whole = () => {
    const { clientWidth: w, clientHeight: h } = canvas.current!;
    moved.current = false;
    view.current = { scale: Math.min(w / (RIGHT - LEFT + 70), h / (BOTTOM - TOP + 100)), x: w / 2, y: h / 2 + 8 };
    draw();
  };
  const zoom = (by: number, x = canvas.current!.clientWidth / 2, y = canvas.current!.clientHeight / 2) => {
    const { scale, x: left, y: top } = view.current;
    const next = Math.min(6, Math.max(0.25, scale * by));
    moved.current = true;
    view.current = { scale: next, x: x - ((x - left) * next) / scale, y: y - ((y - top) * next) / scale };
    draw();
  };
  const shift = (x: number, y: number, from = view.current) => {
    moved.current = true;
    view.current = { ...from, x: from.x + x, y: from.y + y };
    draw();
  };

  const ready = !!read.data;
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    let last = [0, 0];
    const fit = () => {
      const [w, h] = [el.clientWidth, el.clientHeight];
      if (!w) return;
      el.width = Math.round(w * devicePixelRatio);
      el.height = Math.round(h * devicePixelRatio);
      if (moved.current) shift((w - last[0]) / 2, (h - last[1]) / 2);
      else whole();
      last = [w, h];
    };
    const size = new ResizeObserver(fit);
    size.observe(el);
    // The theme, the language and the size of text are written on the page itself.
    const looks = new MutationObserver(draw);
    looks.observe(document.documentElement, { attributes: true });
    void document.fonts.ready.then(draw);
    // React listens to the wheel without the right to keep the page still.
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const box = el.getBoundingClientRect();
      zoom(Math.exp(-e.deltaY * 0.0015), e.clientX - box.left, e.clientY - box.top);
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      size.disconnect();
      looks.disconnect();
      el.removeEventListener("wheel", wheel);
      cancelAnimationFrame(frame.current);
    };
  }, [ready]);
  useEffect(draw, [shown]);
  // What was chosen comes to the middle, unless it was picked on the map and is in sight already.
  const touched = useRef<string>(undefined);
  useEffect(() => {
    const el = canvas.current;
    if (!el || !chosen || touched.current === chosen.id) return;
    const scale = Math.max(view.current.scale, 1.5);
    moved.current = true;
    view.current = { scale, x: el.clientWidth / 2 - chosen.x * scale, y: el.clientHeight / 2 - chosen.y * scale };
    draw();
  }, [chosen, ready]);

  if (!read.data) return <Waiting of={read} rows={8} />;
  if (!dots.length) return <p className="empty" data-ui="map-empty">No {kinds.class.toLowerCase()} yet. They come with the next update.</p>;

  const at = (e: React.PointerEvent) => {
    const box = canvas.current!.getBoundingClientRect();
    const { scale, x, y } = view.current;
    let best: Dot | null = null;
    let far = 14;
    for (const d of dots) {
      const gap = Math.hypot(d.x * scale + x - e.clientX + box.left, d.y * scale + y - e.clientY + box.top) - d.size * scale * 0.8;
      if (gap < far) [far, best] = [gap, d];
    }
    return best;
  };
  const hover = (d: Dot | null) => {
    if (d === over.current) return;
    over.current = d;
    draw();
  };
  const choose = (id: string) => {
    touched.current = undefined;
    patch({ chart: id, filter: "" });
    // The button that was used goes away with its list.
    requestAnimationFrame(() => page.current?.focus());
  };
  /** Enter takes the class nearest to the middle, and opens its page when it is chosen already. */
  const middle = () => {
    const { scale, x, y } = view.current;
    const [w, h] = [canvas.current!.clientWidth / 2, canvas.current!.clientHeight / 2];
    if (chosen) return open({ kind: "class", name: chosen.id });
    const far = (d: Dot) => Math.hypot(d.x * scale + x - w, d.y * scale + y - h);
    choose(dots.reduce((a, b) => (far(b) < far(a) ? b : a)).id);
  };
  const keys = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const step = 60;
    const acts: Record<string, () => void> = {
      ArrowLeft: () => shift(step, 0), ArrowRight: () => shift(-step, 0), ArrowUp: () => shift(0, step), ArrowDown: () => shift(0, -step),
      "+": () => zoom(1.4), "=": () => zoom(1.4), "-": () => zoom(1 / 1.4), "0": whole,
    };
    if (e.key === "Enter") acts.Enter = middle;
    if (e.key === "Escape" && chosen) acts.Escape = () => patch({ chart: "" });
    if (!acts[e.key]) return;
    e.preventDefault();
    e.stopPropagation();
    acts[e.key]();
  };
  const link = (d: Dot, more?: React.ReactNode) => (
    <button type="button" key={d.id} data-ui="map-class" data-name={d.id} onClick={() => choose(d.id)}>
      <KindIcon kind="class" name={d.id} />
      <span><span translate="no">{d.id}</span>{more}</span>
    </button>
  );
  const near = chosen && NEAR.get(chosen.id)!.filter((d) => about.has(d.id));
  const pairs = PAIRS.filter((pair) => pair.every((id) => about.has(id)));
  const top = BY_USE.filter((d) => about.has(d.id)).slice(0, 6);

  return (
    <div className="engine-map" data-ui="engine-map">
      <div className="sea">
        <canvas
          ref={canvas} tabIndex={0} role="application" aria-label="Map of the engine" data-ui="map" onKeyDown={keys}
          onPointerDown={(e) => { drag.current = { x: e.clientX, y: e.clientY, from: view.current, far: 0 }; e.currentTarget.setPointerCapture(e.pointerId); }}
          onPointerMove={(e) => {
            const d = drag.current;
            if (!d) return hover(at(e));
            const [x, y] = [e.clientX - d.x, e.clientY - d.y];
            d.far = Math.max(d.far, Math.hypot(x, y));
            if (d.far >= 5) shift(x, y, d.from);
          }}
          onPointerUp={(e) => {
            const still = drag.current && drag.current.far < 5;
            drag.current = null;
            if (!still) return;
            const hit = at(e);
            touched.current = hit?.id;
            patch({ chart: hit?.id ?? "", ...(hit && { filter: "" }) });
            // In a narrow window the words stand below the map.
            if (hit) requestAnimationFrame(() => page.current?.scrollIntoView({ block: "nearest" }));
          }}
          onPointerCancel={() => { drag.current = null; }}
          onPointerLeave={() => hover(null)}
        />
        <div className="zoom">
          <IconButton id="map-farther" icon="minus" label="Farther" act={() => zoom(1 / 1.4)} />
          <IconButton id="map-closer" icon="plus" label="Closer" act={() => zoom(1.4)} />
        </div>
      </div>
      <aside aria-live="polite">
        {found ? (
          found.size ? <div className="map-links" data-ui="map-found">{[...found].slice(0, FOUND).map((d) => link(d))}</div> : <p className="muted" data-ui="map-none">No {kinds.class.toLowerCase()} with “{(route.filter ?? "").trim()}” in the name.</p>
        ) : chosen ? (
          <>
            <div>
              <h2 translate="no">{chosen.id}</h2>
              <p className="muted small">{REGIONS[chosen.region]}</p>
            </div>
            <p><Words text={about.get(chosen.id)!} first /></p>
            <button type="button" ref={page} className="button primary" data-ui="map-open" onClick={() => open({ kind: "class", name: chosen.id })}>Open page</button>
            {!!near?.length && <div><h3>Related classes</h3><div className="map-links">{near.map((d) => link(d))}</div></div>}
          </>
        ) : (
          <>
            <p className="muted small">Each dot is a class. Classes that belong together stand close, and each colored area is one topic. Larger dots have more connections.</p>
            <p className="muted small">Arrow keys move the map, + and - zoom, 0 shows all of it, Enter picks the class in the middle.</p>
            <div><h3>Most used in examples</h3><div className="map-links">{top.map((d) => link(d, <small>{d.uses} scripts</small>))}</div></div>
            {!!pairs.length && <div><h3>Used together, but their pages do not say so</h3><div className="map-links">{pairs.map(([a, b]) => (
              <button type="button" key={a} data-ui="map-class" data-name={a} onClick={() => choose(a)}><KindIcon kind="class" name={a} /><span translate="no">{a} + {b}</span></button>
            ))}</div></div>}
          </>
        )}
      </aside>
    </div>
  );
}
