import { createContext, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ButtonHTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { call, message, type Calls, type Kind, type Ref, type Settings, type Side, type Status } from "./api";
import { glyphs, solid, type Drawing } from "./icons/phosphor";
import { lookOf, shapeOf, type AnyKind, type Look } from "./icons/pick";
import { Words } from "./language/Words";
import { lex } from "./logic";
import { handOver } from "./motion";
import type { Store, Toast } from "./store";

export type Place = "search" | "library" | "explain" | "news" | "export" | "settings";
export interface Route {
  page: Place | "entry";
  ref?: Ref;
  q?: string;
  at?: number;
  kind?: Kind;
  filter?: string;
  /** The web API in the library: empty for its list, else the address that is shown. */
  web?: string;
  /** The examples in the library, and how many of them are shown. */
  examples?: number;
  /** The map in the library: empty for the whole, else the class that is chosen on it. */
  chart?: string;
  who?: "game" | "key" | "open" | "login" | "all";
  code?: string;
  release?: number;
  map?: boolean;
  /** Names of what is open on the page, so that going back finds it as it was. */
  open?: string[];
  format?: string;
  /** The entries chosen for an export. */
  roots?: Ref[];
  /** The chosen parts of the small app. */
  blocks?: string[];
  choosing?: boolean;
  alone?: boolean;
  /** The script in the field, and the one that is explained. They are never saved. */
  draft?: string;
  script?: string;
  side?: Side;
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

export type Glyph = keyof typeof glyphs;

/** Drawings that point along the line, so a mirrored window turns them. */
const SIDED = new Set<Glyph>(["back", "forward", "chevron"]);

/** A sign of the interface. Filled it says that something is chosen. */
export function Icon({ name, className, filled }: { name: Glyph; className?: string; filled?: boolean }) {
  return <Picture drawing={(filled && solid[name]) || glyphs[name]} className={className ? `icon ${className}` : "icon"} side={SIDED.has(name)} />;
}

/** One picture of the set that tells kinds of things apart. It always stands beside its word. */
export function LookIcon({ look }: { look: Look }) {
  const [shape, hue] = look.split(" ");
  return <Picture drawing={shapeOf(look)} className={`picture hue-${hue}`} name={shape} />;
}

function Picture({ drawing: [outline, area], className, side, name }: { drawing: Drawing; className: string; side?: boolean; name?: string }) {
  return (
    <svg viewBox="0 0 256 256" aria-hidden="true" className={className} data-side={side || undefined} data-picture={name} fill="currentColor">
      {area && <path className="area" d={area} />}
      <path d={outline} />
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
      <Icon name={icon} filled={on} />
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
