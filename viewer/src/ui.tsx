import { createContext, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ButtonHTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { call, message, type Calls, type Kind, type Ref, type Settings, type Status } from "./api";
import { lookOf, shapeOf, type AnyKind, type Look } from "./icons/pick";
import { Words } from "./language/Words";
import { lex } from "./logic";
import { handOver } from "./motion";
import type { Store, Toast } from "./store";

export type Place = "search" | "library" | "news" | "export" | "settings";
export interface Route {
  page: Place | "entry";
  ref?: Ref;
  q?: string;
  at?: number;
  kind?: Kind;
  filter?: string;
  release?: number;
  map?: boolean;
  /** Names of what is open on the page, so that going back finds it as it was. */
  open?: string[];
  format?: string;
  /** The entries chosen for an export. */
  roots?: Ref[];
  choosing?: boolean;
  alone?: boolean;
}

export interface Context {
  route: Route;
  go: (r: Route) => void;
  patch: (r: Partial<Route>) => void;
  open: (r: Ref, how?: Partial<Route>) => void;
  settings: Settings;
  save: (changes: Partial<Settings>) => void;
  status: Status;
  store: Store;
  toast: (t: Toast) => void;
  copy: (text: string, what?: string) => void;
  togglePin: (r: Ref) => void;
  isPinned: (r: Ref) => boolean;
}
export const UI = createContext<Context>(null!);
export const useUI = () => useContext(UI);

/* ---------- Data ---------- */

const cache = new Map<string, unknown>();

/** Reads one answer of the docs. The last answer stays on screen while the next one is on its way. */
export function useData<K extends keyof Calls>(name: K, args: Calls[K][0], { enabled = true, delay = 0, keep = false } = {}) {
  const { store } = useUI();
  const [retry, setRetry] = useState(0);
  const question = JSON.stringify([name, args]);
  const key = `${store.revision}${question}`;
  const [state, setState] = useState<{ key: string; question: string; data?: Calls[K][1]; error?: string }>();
  useEffect(() => {
    if (!enabled || cache.has(key)) return;
    let live = true;
    const timer = setTimeout(
      () =>
        call(name, args).then(
          (data) => {
            if (cache.size > 60) cache.delete(cache.keys().next().value!);
            cache.set(key, data);
            if (live) setState({ key, question, data });
          },
          (e) => live && setState({ key, question, error: message(e) }),
        ),
      delay,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key, enabled, retry]);

  const known = cache.has(key);
  const last = useRef<{ question: string; data: Calls[K][1] }>(undefined);
  if (known) last.current = { question, data: cache.get(key) as Calls[K][1] };
  else if (state?.key === key && "data" in state) last.current = { question, data: state.data as Calls[K][1] };
  const fresh = known || (state?.key === key && "data" in state);
  const usable = enabled && last.current && (fresh || keep || last.current.question === question);
  const error = state?.key === key ? state.error : undefined;
  return {
    data: usable ? last.current!.data : undefined,
    error,
    loading: enabled && !fresh && !error,
    retry: () => {
      setState(undefined);
      setRetry((n) => n + 1);
    },
  };
}

/** What stands in the place of content that is not there yet, or could not be read. */
export function Waiting({ of, rows = 6, text }: { of: { data?: unknown; error?: string; retry: () => void }; rows?: number; text?: string }) {
  if (of.error) return <Problem text={of.error} retry={of.retry} />;
  if (of.data !== undefined) return null;
  return (
    <div className="skeleton" aria-busy="true" role="status" aria-label={text ?? "Loading"}>
      {text && <p className="muted">{text}</p>}
      {Array.from({ length: rows }, (_, i) => <i key={i} style={{ width: `${88 - ((i * 23) % 40)}%` }} />)}
    </div>
  );
}

export function Problem({ text, retry }: { text: string; retry: () => void }) {
  return (
    <div className="problem" role="alert">
      <Icon name="alert" />
      <p>{text}</p>
      <button className="button" data-ui="retry" onClick={(e) => { handOver(e.currentTarget.parentElement!); retry(); }}>Try again</button>
    </div>
  );
}

/* ---------- Icons ---------- */

const paths = {
  search: "M20 20l-4.6-4.6M17 10.5a6.5 6.5 0 1 1-13 0a6.5 6.5 0 1 1 13 0",
  library: "M5 4v16M10 4v16M15 5l4.5 14.5M3.5 20h18",
  news: "M12 3l1.9 5.6L19.5 10.5l-5.6 1.9L12 18l-1.9-5.6L4.5 10.5l5.6-1.9zM19 16v5M16.5 18.5h5",
  export: "M12 15V3.5M7.5 8L12 3.5 16.5 8M4.5 13v7h15v-7",
  settings: "M4 7h8M16 7h4M4 17h4M12 17h8M16 7a2 2 0 1 1-4 0a2 2 0 1 1 4 0M12 17a2 2 0 1 1-4 0a2 2 0 1 1 4 0",
  update: "M20 11a8 8 0 0 0-14.5-3.5L4 9.5M4 4.5v5h5M4 13a8 8 0 0 0 14.5 3.5L20 14.5M20 19.5v-5h-5",
  back: "M19 12H5M11 6l-6 6 6 6",
  forward: "M5 12h14M13 6l6 6-6 6",
  close: "M6 6l12 12M18 6L6 18",
  minimize: "M6 12h12",
  maximize: "M6 6h12v12H6z",
  chevron: "M9.5 6l6 6-6 6",
  down: "M6 9.5l6 6 6-6",
  up: "M6 14.5l6-6 6 6",
  command: "M5 7l5 5-5 5M12.5 17H19",
  pin: "M9 4h6M10 4v6l-3 4h10l-3-4V4M12 14v6",
  pinned: "M9 4h6M10 4v6l-3 4h10l-3-4V4M12 14v6",
  copy: "M9 9h11v11H9zM15 5.5V4H4v11h1.5",
  code: "M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5",
  link: "M11 5H5v14h14v-6M14 4h6v6M20 4l-9 9",
  check: "M5 12.5l4.5 4.5L19 7.5",
  alert: "M12 4L2.8 19.5h18.4zM12 10v4.5M12 17v.1",
  stop: "M8 8h8v8H8z",
  folder: "M3.5 6h6l2 2.5h9V19h-17z",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  undo: "M8 5L4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-4",
  picture: "M4 5h16v14H4zM4 16l4.5-4.5 4 4 3-3L20 17M15.5 9v.1",
  video: "M4 6h16v12H4zM10.5 9.5v5l4-2.5z",
  sound: "M4 10v4h3.5L12 18V6L7.5 10zM15.5 9.5a3.5 3.5 0 0 1 0 5M18 7a7 7 0 0 1 0 10",
  play: "M8 5.5v13l10.5-6.5z",
  dock: "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7",
  small: "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM12.5 15.5h5v-2.5h-5z",
  full: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
  corner: "M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3",
  loop: "M4 12V9a3 3 0 0 1 3-3h12M16 3l3 3-3 3M20 12v3a3 3 0 0 1-3 3H5M8 21l-3-3 3-3",
  zoom: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4 4M8 11h6M11 8v6",
  previous: "M15 5l-7 7 7 7",
  next: "M9 5l7 7-7 7",
  lock: "M6.5 11h11v9h-11zM9 11V8a3 3 0 0 1 6 0v3",
} as const;
export type Glyph = keyof typeof paths;

/** Drawings that point along the line, so a mirrored window turns them. */
const SIDED = new Set<Glyph>(["back", "forward", "chevron"]);

export function Icon({ name, className }: { name: Glyph; className?: string }) {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" className={className ? `icon ${className}` : "icon"} data-side={SIDED.has(name) || undefined} fill={name === "pinned" ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
      <path d={paths[name]} />
    </svg>
  );
}

/** One drawing of the set that tells kinds of things apart. It always stands beside its word. */
export function LookIcon({ look }: { look: Look }) {
  const [line, solid] = shapeOf(look);
  const [shape, hue] = look.split(" ");
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" className={`picture hue-${hue}`} data-picture={shape}>
      {line && <path d={line} />}
      {solid && <path className="solid" d={solid} />}
    </svg>
  );
}

type Shelf = Map<string, Look>;
/** The looks of all classes and guides, worked out once per state of the library. */
export const Looks = createContext<Shelf>(new Map());
export function useLooks(ready: boolean): Shelf {
  const classes = useData("browse", { kind: "class", hidden: true }, { enabled: ready, keep: true }).data;
  const guides = useData("browse", { kind: "guide", hidden: true }, { enabled: ready, keep: true }).data;
  return useMemo(() => {
    const looks: Shelf = new Map();
    for (const it of classes?.items ?? []) looks.set(`class:${it.name}`, lookOf("class", it.name, it));
    for (const it of guides?.items ?? []) looks.set(`guide:${it.name}`, lookOf("guide", it.name, it));
    return looks;
  }, [classes, guides]);
}
export const KindIcon = ({ kind, name }: { kind: AnyKind; name?: string }) => <LookIcon look={useContext(Looks).get(`${kind}:${name}`) ?? lookOf(kind, name)} />;

/* ---------- Controls ---------- */

/** A button that cannot be used right now. One that has the focus keeps it until the focus moves on. */
export function Button({ disabled, onClick, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  const own = useRef<HTMLButtonElement>(null);
  const [, left] = useState(0);
  const held = !!disabled && !!own.current && own.current === document.activeElement;
  return <button type="button" {...rest} ref={own} disabled={disabled && !held} aria-disabled={held || undefined} onBlur={held ? () => left((n) => n + 1) : undefined} onClick={held ? undefined : onClick} />;
}

export function IconButton({ id, cmp, icon, label, act, disabled, on, keys, className = "" }: { id: string; cmp?: string; icon: Glyph; label: string; act: () => void; disabled?: boolean; on?: boolean; keys?: string; className?: string }) {
  return (
    <Button className={`icon-button ${className}`} data-ui={id} data-cmp={cmp} data-tip={keys ? `${label}  ${keys}` : label} aria-label={label} aria-pressed={on} disabled={disabled} onClick={act}>
      <Icon name={icon} />
    </Button>
  );
}

export function Segments<T extends string>({ label, id, options, value, pick }: { label: string; id: string; options: readonly (readonly [T, string])[]; value: T; pick: (v: T) => void }) {
  return (
    <div className="segments" role="group" aria-label={label}>
      {options.map(([key, text]) => (
        <button type="button" key={key} data-ui={`${id}-${key}`} aria-pressed={key === value} onClick={() => pick(key)}>{text}</button>
      ))}
    </div>
  );
}

export function Switch({ id, label, note, on, set, disabled }: { id: string; label: string; note?: string; on: boolean; set: (on: boolean) => void; disabled?: boolean }) {
  const about = useId();
  return (
    <label className="setting">
      <span>
        {label}
        {note && <small id={about}>{note}</small>}
      </span>
      <input type="checkbox" role="switch" data-ui={id} checked={on} disabled={disabled} aria-describedby={note ? about : undefined} onChange={() => set(!on)} />
    </label>
  );
}

/** A part of the page that opens in place. Which ones are open belongs to the route. */
export function Fold({ name, label, children, ui }: { name: string; label: ReactNode; children: ReactNode; ui?: string }) {
  const { route, patch } = useUI();
  const open = !!route.open?.includes(name);
  return (
    <div className="fold">
      <button type="button" className="fold-button" data-ui={ui ?? "more"} aria-expanded={open} onClick={() => patch({ open: toggled(route.open, name) })}>
        <Icon name={open ? "down" : "chevron"} />
        {label}
      </button>
      {open && children}
    </div>
  );
}

export const toggled = (list: string[] = [], name: string) => (list.includes(name) ? list.filter((n) => n !== name) : [...list, name]);

/** Long lists begin with what fits a screen or two. The rest follows on request. */
export function Capped<T>({ name, items, limit, children }: { name: string; items: T[]; limit: number; children: (item: T, i: number) => ReactNode }) {
  const { route, patch } = useUI();
  const all = items.length <= limit * 1.25 || !!route.open?.includes(`all:${name}`);
  return (
    <>
      {(all ? items : items.slice(0, limit)).map(children)}
      {!all && <button type="button" className="button quiet show-all" data-ui="show-all" data-name={name} onClick={(e) => { handOver(e.currentTarget); patch({ open: [...(route.open ?? []), `all:${name}`] }); }}>Show all {items.length.toLocaleString()}</button>}
    </>
  );
}

/* ---------- Code ---------- */

export function Syntax({ text }: { text: string }) {
  return (
    <code translate="no">
      {text.length > 40_000 ? text : lex(text).map((t, i) => (t.role ? <span key={i} className={`syn-${t.role}`}>{t.text}</span> : t.text))}
    </code>
  );
}

const CODE_LINES = 16;
export function Code({ text, title, id = "copy-example", language = "luau" }: { text: string; title?: string; id?: string; language?: string }) {
  const { copy } = useUI();
  const [open, setOpen] = useState(false);
  const lines = text.split("\n");
  const long = lines.length > CODE_LINES + 4;
  return (
    <figure className="code">
      <figcaption>
        <span>{title && <Words text={title} />}</span>
        <button type="button" className="button quiet" data-ui={id} onClick={() => copy(text, id === "copy-example" ? "Example copied" : "Copied")}>
          <Icon name="copy" />Copy
        </button>
      </figcaption>
      <pre tabIndex={0} aria-label={title ?? "Code"}>{/^(lua|luau|ts|tsx|typescript|js|javascript|json)$/i.test(language) ? <Syntax text={long && !open ? lines.slice(0, CODE_LINES).join("\n") : text} /> : <code translate="no">{text}</code>}</pre>
      {long && <button type="button" className="button quiet" data-ui="code-all" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Show less" : `Show all ${lines.length} lines`}</button>}
    </figure>
  );
}

/* ---------- Keyboard ---------- */

/** Up and Down move between the rows of a list. From a filter field, Enter opens the first row. */
export function walk(e: KeyboardEvent, selector: string) {
  if (e.nativeEvent.isComposing || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  const target = e.target as HTMLElement;
  const field = target instanceof HTMLInputElement;
  const rows = Array.from(e.currentTarget.querySelectorAll<HTMLElement>(selector)).filter((n) => n.checkVisibility());
  const at = rows.indexOf(target);
  if (!rows.length || (at < 0 && !field)) return;
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step) {
    e.preventDefault();
    if (at + step < 0) e.currentTarget.querySelector<HTMLElement>("input")?.focus();
    else rows[Math.min(rows.length - 1, at + step)].focus();
  } else if (!field && (e.key === "Home" || e.key === "End")) {
    e.preventDefault();
    rows.at(e.key === "Home" ? 0 : -1)!.focus();
  } else if (field && e.key === "Enter") {
    e.preventDefault();
    rows[0].click();
  }
}

/* ---------- Hints ---------- */

/** One themed hint for every control with `data-tip`, shown on hover and on keyboard focus. */
export function Tips() {
  const [tip, setTip] = useState<{ text: string; el: Element }>();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let timer = 0;
    const show = (target: EventTarget | null, wait: number) => {
      const el = target instanceof Element ? target.closest("[data-tip]") : null;
      clearTimeout(timer);
      if (!el) setTip(undefined);
      else timer = window.setTimeout(() => setTip(el.isConnected ? { text: el.getAttribute("data-tip")!, el } : undefined), wait);
    };
    const over = (e: PointerEvent) => show(e.target, 350);
    const focus = (e: FocusEvent) => (e.target instanceof Element && e.target.matches(":focus-visible") ? show(e.target, 120) : undefined);
    const hide = () => show(null, 0);
    addEventListener("pointerover", over);
    addEventListener("focusin", focus);
    addEventListener("focusout", hide);
    addEventListener("pointerdown", hide, true);
    addEventListener("keydown", hide, true);
    addEventListener("scroll", hide, true);
    return () => {
      clearTimeout(timer);
      removeEventListener("pointerover", over);
      removeEventListener("focusin", focus);
      removeEventListener("focusout", hide);
      removeEventListener("pointerdown", hide, true);
      removeEventListener("keydown", hide, true);
      removeEventListener("scroll", hide, true);
    };
  }, []);
  useLayoutEffect(() => {
    if (!tip || !box.current) return;
    const at = tip.el.getBoundingClientRect();
    const { offsetWidth: w, offsetHeight: h } = box.current;
    const beside = tip.el.closest("nav");
    const x = beside ? at.right + 8 : at.left + at.width / 2 - w / 2;
    const y = beside ? at.top + at.height / 2 - h / 2 : at.bottom + 6 + h > innerHeight ? at.top - h - 6 : at.bottom + 6;
    box.current.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`;
    box.current.style.top = `${Math.max(8, Math.min(y, innerHeight - h - 8))}px`;
    // Above every layer, also above what fills the screen.
    if (typeof box.current.showPopover === "function" && !box.current.matches(":popover-open")) box.current.showPopover();
  }, [tip]);
  return tip ? <div ref={box} role="tooltip" popover="manual" className="tip">{tip.text}</div> : null;
}
