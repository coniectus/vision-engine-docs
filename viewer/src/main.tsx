import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter/index.css";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-700.css";
import "./index.css";
import mark from "./assets/vision-mark.svg";
import { desktop, host, linux, message, type Ref } from "./api";
import { classifyNativeShortcut, editableTargetOf, inputMenuItems, type MenuEntry } from "./BrowserGuards";
import { DevInspect } from "./DevInspect";
import { EntryPage } from "./Entry";
import { ExplainPage } from "./Explain";
import { ExportPage } from "./Export";
import { Find, Layer, Toasts, type Menu, type Shown } from "./Layers";
import { interfaceCodes, say, showInterface, shownLocale } from "./language/interface";
import { pickLanguage } from "./language/languages";
import { locale } from "./language/locale";
import { chooseLanguage } from "./language/translator";
import { LibraryPage } from "./Library";
import { asRef, idOf, remember, symbolOf, title } from "./logic";
import type { Media } from "./media";
import type { Picture } from "./reading";
import { LargePicture, picturesOf, Player, StageProvider, useStage } from "./Stage";
import { hold, takeShot } from "./screen";
import { Ring } from "./Ring";
import { NewsPage } from "./News";
import { SearchPage, useOptions, type Command, type Option } from "./Search";
import { SCALES, SettingsPage } from "./Settings";
import { useStore, type Toast } from "./store";
import { AppWatch, lookForVersion, useManualUpdates } from "./AppVersion";
import { Terms, TERMS } from "./Terms";
import { FirstStart, UpdatePanel } from "./Update";
import { Icon, IconButton, Problem, Looks, Tips, UI, useLooks, useUI, type Context, type Place, type Route } from "./ui";
import { Guard } from "./Broken";
import { families } from "./icons/classIcons";

const PLACES: Record<Place, string> = { search: "Search", library: "Library", explain: "Explain", news: "What's new", export: "Export", settings: "Settings" };
const places = Object.keys(PLACES) as Place[];

/** What the tray and notifications say for the app. */
const OUTSIDE = ["Open", "Search", "Update now", "What's new", "Quit", "Still running in the tray. You can change that in Settings.", "Enter opens it. Esc goes back.", "Nothing found. Try another word.", "Type a name or a question. Esc goes back.", "Draw a box around the text. Press Esc to stop."];

interface Visit {
  route: Route;
  top: number;
  focus?: string;
}

const selectorOf = (el: Element | null) =>
  el instanceof HTMLElement && el.dataset.ui ? `[data-ui="${CSS.escape(el.dataset.ui)}"]${el.dataset.name ? `[data-name="${CSS.escape(el.dataset.name)}"]` : ""}` : undefined;

function App() {
  const [route, setRoute] = useState<Route>({ page: "search" });
  const [visitKey, setVisitKey] = useState(0);
  const [toasts, setToasts] = useState<Shown[]>([]);
  const toastId = useRef(0);
  const main = useRef<HTMLElement>(null);
  const lastFocus = useRef<string>(undefined);
  const trail = useRef<{ past: Visit[]; future: Visit[]; restore?: Visit; places: Partial<Record<string, Visit>> }>({ past: [], future: [], places: {} });

  const toast = (t: Toast) => setToasts((list) => [...list.filter((x) => x.text !== t.text).slice(-2), { ...t, id: ++toastId.current }]);
  const store = useStore(toast, () => go({ page: "news" }), (s) => (s.seen.terms ?? 0) >= TERMS);
  const { settings, status, save } = store;
  const pins = useRef<Ref[]>([]);
  pins.current = settings?.pinned ?? [];

  const here = (): Visit => ({ route, top: main.current?.scrollTop ?? 0, focus: lastFocus.current });
  function show(next: Route, restore?: Visit) {
    trail.current.places[route.page] = here();
    trail.current.restore = restore;
    lastFocus.current = undefined;
    setRoute(next);
    setVisitKey((n) => n + 1);
  }
  function go(next: Route) {
    trail.current.past = [...trail.current.past.slice(-99), here()];
    trail.current.future = [];
    show(next);
  }
  /** A place in the bar opens as it was left. */
  function visit(place: Place) {
    const before = trail.current.places[place];
    if (route.page === place || place === "search" || !before) return go({ page: place });
    trail.current.past = [...trail.current.past.slice(-99), here()];
    trail.current.future = [];
    show(before.route, before);
  }
  function travel(from: "past" | "future") {
    const next = trail.current[from].pop();
    if (!next) return;
    trail.current[from === "past" ? "future" : "past"].push(here());
    show(next.route, next);
  }
  const patch = (changes: Partial<Route>) => setRoute((r) => ({ ...r, ...changes }));
  const open = (ref: Ref, how: Partial<Route> = {}) => {
    if (settings) save({ recent: remember(settings.recent, ref) });
    go({ ...how, page: "entry", ref });
  };
  const copy = (text: string, what = `Copied ${text}`) =>
    void (navigator.clipboard?.writeText(text) ?? Promise.reject()).then(
      () => toast({ text: what, tone: "good" }),
      () => toast({ text: "The clipboard is in use. Nothing was copied.", tone: "bad", label: "Try again", act: () => copy(text, what) }),
    );

  useLayoutEffect(() => {
    const el = main.current;
    if (!el || !visitKey) return;
    const { restore } = trail.current;
    el.scrollTop = 0;
    if (!restore) {
      if (route.page !== "search") el.focus({ preventScroll: true });
      return;
    }
    const place = () => {
      if (el.querySelector(".skeleton")) return false;
      if (route.page !== "search") ((restore.focus && el.querySelector<HTMLElement>(restore.focus)) || el).focus({ preventScroll: true });
      el.scrollTop = restore.top;
      return true;
    };
    if (place()) return;
    const watch = new MutationObserver(() => place() && watch.disconnect());
    watch.observe(el, { childList: true, subtree: true });
    return () => watch.disconnect();
  }, [visitKey]);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = settings?.theme === "light" ? "light" : "dark";
    for (const [name, tones] of Object.entries(families)) root.style.setProperty(`--family-${name}`, tones[settings?.theme === "light" ? 1 : 0]);
    root.style.fontSize = `${Math.min(2, Math.max(1, settings?.textScale || 1)) * 100}%`;
  }, [settings?.theme, settings?.textScale]);

  /* The interface waits for its texts, so it never shows English first. */
  const language = settings && (settings.language || pickLanguage(navigator.languages, interfaceCodes));
  const [spoken, setSpoken] = useState<string>();
  useEffect(() => {
    if (!language) return;
    void chooseLanguage(language);
    void showInterface(language).then(() => {
      locale.now = shownLocale();
      setSpoken(language);
      if (desktop) void host.texts(Object.fromEntries(OUTSIDE.map((text) => [text, say(text)]))).catch(() => undefined);
    });
  }, [language]);

  const drop = (id: number) => setToasts((list) => list.filter((t) => t.id !== id));
  const notices = <Toasts list={toasts} drop={drop} />;
  if (!settings || !status || !spoken)
    return (
      <div className="app" data-gizmo="gzm-engine-docs">
        <TitleBar toast={toast} />
        <div className="opening">{store.error ? <Problem text={store.error} retry={() => void store.load()} /> : <p className="muted late" role="status">Opening the library</p>}</div>
        <Ready />
        {notices}
      </div>
    );
  if ((settings.seen.terms ?? 0) < TERMS)
    return (
      <div className="app" data-gizmo="gzm-engine-docs">
        <TitleBar toast={toast} />
        <Terms settings={settings} save={(changes) => { save(changes); store.begin(); }} toast={toast} />
        <Ready />
        {notices}
      </div>
    );
  const context: Context = {
    route, go, patch, open, settings, save, status, store, toast, copy,
    isPinned: (r) => settings.pinned.some((p) => idOf(p) === idOf(r)),
    togglePin: (r) => {
      const on = settings.pinned.some((p) => idOf(p) === idOf(r));
      save({ pinned: on ? settings.pinned.filter((p) => idOf(p) !== idOf(r)) : [...settings.pinned, r] });
      const at = settings.pinned.findIndex((p) => idOf(p) === idOf(r));
      if (on) toast({ text: `Unpinned ${r.name}`, tone: "good", label: "Undo", act: () => save({ pinned: [...pins.current.slice(0, at), r, ...pins.current.slice(at).filter((p) => idOf(p) !== idOf(r))] }) });
    },
  };
  return (
    <UI.Provider value={context}>
      <div className="app" data-gizmo="gzm-engine-docs">
        <TitleBar toast={toast} />
        <Shell main={main} visitKey={visitKey} visit={visit} travel={travel} canBack={trail.current.past.length > 0} canForward={trail.current.future.length > 0} onFocusMoved={(el) => (lastFocus.current = selectorOf(el))} />
        <Ready />
        {notices}
        <Tips />
        <Ring />
        <AppWatch />
      </div>
    </UI.Provider>
  );
}

/** The desktop window stays hidden until there is something to see. */
function Ready() {
  useEffect(() => {
    if (desktop) requestAnimationFrame(() => void host.ready().catch(() => undefined));
  }, []);
  return null;
}

function TitleBar({ toast }: { toast: (t: Toast) => void }) {
  const act = (action: Parameters<typeof host.window>[0]) => () => void host.window(action).catch((e) => toast({ text: message(e), tone: "bad" }));
  return (
    <header className="title-bar" data-tauri-drag-region="deep">
      <img src={mark} alt="" />
      <span className="title">Vision Engine Docs</span>
      {desktop && (
        <div className="window-buttons">
          <IconButton id="window-minimize" icon="minimize" label="Minimize" act={act("minimize")} />
          <IconButton id="window-maximize" icon="maximize" label="Maximize or restore" act={act("toggleMaximize")} />
          <IconButton id="window-close" icon="close" label="Close" act={act("close")} />
        </div>
      )}
    </header>
  );
}

interface ShellProps {
  main: React.RefObject<HTMLElement | null>;
  visitKey: number;
  visit: (p: Place) => void;
  travel: (from: "past" | "future") => void;
  canBack: boolean;
  canForward: boolean;
  onFocusMoved: (el: Element) => void;
}

function Shell({ main, visitKey, visit, travel, canBack, canForward, onFocusMoved }: ShellProps) {
  const ui = useUI();
  const { route, go, patch, open, settings, save, status, store, copy, toast, togglePin, isPinned } = ui;
  const { job } = store;
  const manual = useManualUpdates();
  const [query, setQuery] = useState(route.q ?? "");
  const [menu, setMenu] = useState<Menu>();
  const [panel, setPanel] = useState(false);
  const [finding, setFinding] = useState(false);
  const [large, setLarge] = useState<{ list: Media[]; first: number; from: HTMLElement }>();
  const stage = useStage((media, from) => {
    const list = picturesOf(main.current!);
    const first = list.findIndex((it) => it.address === media.address);
    setLarge(first < 0 ? { list: [media], first: 0, from } : { list, first, from });
  });
  const [inspect, setInspect] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const ref = route.page === "entry" ? route.ref : undefined;
  const pageName = ref ? title(ref) : PLACES[route.page as Place];
  const scale = SCALES.findIndex((s) => s >= settings.textScale);

  const commands: Command[] = [
    ...(ref ? [{ id: "copy", label: `Copy ${symbolOf(ref)}`, icon: "copy" as const, act: () => copy(symbolOf(ref)) }, { id: "pin", label: isPinned({ kind: ref.kind, name: ref.name }) ? `Unpin ${ref.name}` : `Pin ${ref.name}`, icon: "pin" as const, act: () => togglePin({ kind: ref.kind, name: ref.name }) }] : []),
    ...places.slice(1).map((p) => ({ id: p, label: PLACES[p], icon: p, act: () => visit(p) })),
    job.busy ? { id: "stop", label: "Stop the update", icon: "stop", act: () => void store.stop() } : { id: "update", label: "Update now", icon: "update", act: () => { setPanel(true); void store.run(true); } },
    ...(desktop ? [{ id: "app-update", label: manual ? "App version" : "Check for updates", icon: "update" as const, act: () => {
      go({ page: "settings", open: ["app"] });
      void lookForVersion();
    } }] : []),
    { id: "find", label: "Find on this page", icon: "search", keys: "Ctrl+F", act: () => setFinding(true) },
    { id: "theme", label: settings.theme === "light" ? "Dark theme" : "Light theme", icon: "settings", act: () => save({ theme: settings.theme === "light" ? "dark" : "light" }) },
    ...(scale < SCALES.length - 1 ? [{ id: "larger", label: "Larger text", icon: "plus" as const, act: () => save({ textScale: SCALES[scale + 1] }) }] : []),
    ...(scale > 0 ? [{ id: "smaller", label: "Smaller text", icon: "minus" as const, act: () => save({ textScale: SCALES[scale - 1] }) }] : []),
    { id: "hidden", label: settings.showHidden ? "Hide deprecated and internal" : "Show deprecated and internal", icon: "lock", act: () => save({ showHidden: !settings.showHidden }) },
    { id: "inspect", label: "Developer inspect", icon: "code", keys: "Ctrl+Shift+X", act: () => setInspect((on) => !on) },
    ...(desktop ? [{ id: "quit", label: "Quit", icon: "close" as const, act: () => void host.quit() }] : []),
  ];
  const list = useOptions(query, commands);
  const overlay = list.commanding && route.page !== "search";

  // The field shows the words of the page it stands on.
  useLayoutEffect(() => {
    setQuery(route.q ?? "");
    setFinding(false);
    setPanel(false);
    setMenu(undefined);
    setLarge(undefined);
    if (route.page === "search") field.current?.focus();
  }, [visitKey]);

  function focusSearch() {
    setMenu(undefined);
    setPanel(false);
    requestAnimationFrame(() => {
      field.current?.focus();
      field.current?.select();
    });
  }
  function type(text: string) {
    setQuery(text);
    const at = text.trim() ? 0 : undefined;
    if (text.startsWith(">")) return patch({ at: 0 });
    if (route.page === "search") {
      patch({ q: text, at });
      if (main.current) main.current.scrollTop = 0;
    } else if (text.trim()) go({ page: "search", q: text, at });
  }
  function choose(o: Option) {
    if (o.ref) return open(o.ref);
    if (list.commanding || o.ui === "command") {
      setQuery(list.commanding ? (route.q ?? "").replace(/^>.*/, "") : query);
      patch({ at: undefined });
      if (overlay) main.current?.focus({ preventScroll: true });
    }
    o.command!.act();
  }
  function fieldKeys(e: React.KeyboardEvent) {
    if (e.nativeEvent.isComposing) return;
    const last = list.options.length - 1;
    const at = Math.min(route.at ?? (list.searching ? 0 : -1), last);
    const step = ({ ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 } as Record<string, number>)[e.key];
    if (step && !e.altKey && !e.ctrlKey) {
      e.preventDefault();
      if (route.page !== "search" && !list.commanding) return go({ page: "search", at: 0 });
      if (last >= 0) patch({ at: Math.max(0, Math.min(last, at + step)) });
    } else if (e.key === "Enter") {
      e.preventDefault();
      if ((route.page === "search" || list.commanding) && list.options[at] && !(list.searching && list.read.loading)) choose(list.options[at]);
      else if (list.searching && list.read.loading) pending.current = true;
    }
  }
  // Enter pressed before the answer came opens the first result as soon as it is there.
  const pending = useRef(false);
  useEffect(() => {
    if (!pending.current || list.read.loading) return;
    pending.current = false;
    if (list.searching && (list.options[0]?.hit || list.options[0]?.web)) choose(list.options[0]);
  });
  useEffect(() => void (pending.current = false), [query]);

  /* What the tray, a notification and the window say. */
  const act = (name: string) => {
    if (name === "hide") {
      stage.hide();
      return store.setHidden(true);
    }
    if (name === "seen-tray") return save({ seen: { ...settings.seen, tray: true } });
    if (name === "update") return job.busy ? undefined : void store.run(true);
    store.setHidden(false);
    if (name === "panel") setPanel(true);
    else if (name === "search") focusSearch();
    else if (name === "news" && route.page !== name) go({ page: name });
    else if (name === "app" || name === "tray") go({ page: "settings", open: [name] });
  };
  const latest = useRef(act);
  latest.current = act;
  const chosen = useRef(open);
  chosen.current = open;
  const shown = useRef<(shot?: Picture) => void>(undefined!);
  shown.current = (shot) => {
    if (!shot) return toast({ text: "The screen could not be read. Try again.", tone: "bad" });
    hold(shot);
    if (route.page !== "explain") go({ page: "explain" });
  };
  useEffect(() => {
    if (!desktop) return;
    const listening = host.events((name) => latest.current(name));
    const opening = host.opened((hit) => chosen.current(asRef(hit)));
    const reading = host.screen.taken(() => void takeShot().catch(() => undefined).then((shot) => shown.current(shot)));
    return () => void [listening, opening, reading].forEach((it) => void it.then((off) => off()));
  }, []);

  useEffect(() => {
    const block = (e: Event) => e.preventDefault();
    const surface = (e: MouseEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      if (target?.closest('[role="menu"]')) return;
      const input = editableTargetOf(target);
      const chosen = window.getSelection()?.toString().trim() ?? "";
      const near = target?.closest<HTMLElement>("[data-ref]");
      const about: Ref | undefined = near ? JSON.parse(near.dataset.ref!) : ref;
      const page = about && { kind: about.kind, name: about.name };
      const items: MenuEntry[] = input
        ? inputMenuItems(input, (text, tone) => toast({ text, tone: tone === "ok" ? "good" : "bad" }))
        : [
            ...(chosen ? [{ label: "Copy selection", shortcut: "Ctrl+C", onSelect: () => copy(chosen, "Selection copied") }] : []),
            ...(chosen && chosen.length <= 60 && !chosen.includes("\n") ? [{ label: `Search “${chosen}”`, onSelect: () => type(chosen) }] : []),
            ...(near && near.dataset.ui !== "entry" && near.dataset.ui !== "member" && about ? [{ label: `Open ${title(about)}`, onSelect: () => open(about) }] : []),
            ...(about && page ? [{ label: `Copy ${symbolOf(about)}`, onSelect: () => copy(symbolOf(about)) }, { label: `${isPinned(page) ? "Unpin" : "Pin"} ${page.name}`, onSelect: () => togglePin(page) }] : []),
            ...(chosen || about ? (["separator"] as const) : []),
            { label: "Back", shortcut: "Alt+Left", disabled: !canBack, onSelect: () => travel("past") },
            { label: "Search", shortcut: "Ctrl+K", onSelect: focusSearch },
            ...(query ? [{ label: "Clear search", onSelect: () => { type(""); focusSearch(); } }] : []),
            { label: "Find on this page", shortcut: "Ctrl+F", onSelect: () => setFinding(true) },
            "separator",
            { label: `${inspect ? "Stop" : "Start"} developer inspect`, shortcut: "Ctrl+Shift+X", onSelect: () => setInspect(!inspect) },
          ];
      const box = target?.getBoundingClientRect();
      const byKey = e.clientX === 0 && e.clientY === 0 && box;
      setMenu({ items, x: byKey ? box.left + 16 : e.clientX, y: byKey ? box.bottom : e.clientY });
    };
    const mouse = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.type === "mouseup" && !menu && !panel && !large) travel(e.button === 3 ? "past" : "future");
    };
    const keys = (e: KeyboardEvent) => {
      if (e.isComposing || e.defaultPrevented) return;
      const key = e.key.toLowerCase();
      const native = classifyNativeShortcut(e);
      const chord = (e.ctrlKey || e.metaKey) && !e.altKey;
      const handled = () => {
        e.preventDefault();
        e.stopPropagation();
      };
      if (native) {
        handled();
        if (native === "back" || native === "forward") {
          if (menu) setMenu(undefined);
          else if (panel) setPanel(false);
          else if (large) setLarge(undefined);
          else travel(native === "back" ? "past" : "future");
        } else if (menu || panel || large) return;
        else if (native === "downloads") visit("settings");
        else if (native === "print") go({ page: "export", roots: ref && ref.kind !== "guide" ? [{ kind: ref.kind, name: ref.name }] : undefined });
        else if (native === "find") {
          if (finding && key !== "f") document.querySelector<HTMLElement>(`[data-ui="${e.shiftKey ? "find-prev" : "find-next"}"]`)?.click();
          else if (finding) document.querySelector<HTMLInputElement>('[data-ui="find-input"]')?.select();
          else setFinding(true);
        }
      } else if (key === "escape") {
        if (menu) setMenu(undefined);
        else if (panel) setPanel(false);
        else if (large) setLarge(undefined);
        else if (e.target instanceof Element && e.target.closest(".player")) return;
        else if (list.commanding) setQuery(route.q ?? "");
        else if (finding) {
          setFinding(false);
          main.current?.focus({ preventScroll: true });
        } else if (e.target === field.current && query) type("");
        else return;
        handled();
      } else if (!menu && !large && !inspect && ((chord && !e.shiftKey && key === "k") || (key === "/" && !chord && !e.altKey && !editableTargetOf(e.target)))) {
        handled();
        focusSearch();
      } else if (!menu && chord && e.shiftKey && key === "p") handled();
    };
    const buttons = ["mousedown", "mouseup", "auxclick"] as const;
    addEventListener("contextmenu", block, true);
    addEventListener("contextmenu", surface);
    addEventListener("keydown", keys, true);
    for (const name of buttons) addEventListener(name, mouse, true);
    return () => {
      removeEventListener("contextmenu", block, true);
      removeEventListener("contextmenu", surface);
      removeEventListener("keydown", keys, true);
      for (const name of buttons) removeEventListener(name, mouse, true);
    };
  });

  const quietLine = job.busy ? "" : job.stopped || job.error || status.lastCheck?.state === "unknown" ? store.line : "";
  const first = !status.ready && route.page !== "settings";
  const looks = useLooks(status.ready);
  const results = <SearchPage list={list} choose={choose} line={quietLine} />;
  const expanded = route.page === "search" || overlay;
  const at = Math.min(route.at ?? (list.searching ? 0 : -1), list.options.length - 1);
  return (
    <Looks.Provider value={looks}>
    <StageProvider value={stage}>
      <nav className="places" aria-label="Places">
        {places.map((p) => (
          <button type="button" key={p} className="place" data-ui={`nav-${p}`} data-tip={PLACES[p]} aria-label={PLACES[p]} aria-current={route.page === p ? "page" : undefined} onClick={() => visit(p)}>
            <Icon name={p} filled={route.page === p} />
            <span>{PLACES[p]}</span>
          </button>
        ))}
        <button type="button" className="place update" data-ui="update" data-tip={store.line || "Update"} aria-label={job.busy ? `Updating. ${store.line}` : status.lastCheck?.state === "behind" ? "Update, new documentation is ready" : "Update"} aria-expanded={panel} onClick={() => setPanel(!panel)}>
          <Icon name="update" className={job.busy ? "spin" : undefined} />
          <span>{job.busy ? "Updating" : "Update"}</span>
          {!job.busy && (status.lastCheck?.state === "behind" || job.error) && <i className={job.error ? "dot bad" : "dot"} />}
        </button>
      </nav>
      <div className="workspace" data-beside={inspect || undefined}>
        <div className="toolbar">
          <IconButton id="back" icon="back" label="Back" keys="Alt+Left" disabled={!canBack} act={() => travel("past")} />
          <IconButton id="forward" icon="forward" label="Forward" keys="Alt+Right" disabled={!canForward} act={() => travel("future")} />
          <div className="field search-field">
            <Icon name="search" />
            <input ref={field} data-ui="search" role="combobox" aria-expanded={expanded} aria-controls="options" aria-activedescendant={expanded && at >= 0 ? `option-${at}` : undefined} aria-autocomplete="list" aria-label="Search" placeholder="Part.Anchored, how to make a door" spellCheck={false} autoComplete="off" disabled={first} value={query} onChange={(e) => type(e.target.value)} onKeyDown={fieldKeys} />
            {query ? <IconButton id="clear-search" icon="close" label="Clear" keys="Esc" act={() => { type(""); focusSearch(); }} /> : <kbd>Ctrl K</kbd>}
          </div>
          <IconButton id="commands" icon="command" label="Commands" keys=">" disabled={first} on={list.commanding} act={() => { setQuery(list.commanding ? "" : ">"); patch({ at: 0 }); field.current?.focus(); }} />
          {finding && <Find close={() => { setFinding(false); main.current?.focus({ preventScroll: true }); }} />}
        </div>
        <main ref={main} tabIndex={-1} aria-label={pageName} data-page={route.page} onFocus={(e) => e.target !== main.current && onFocusMoved(e.target)}>
          <div className="page" key={visitKey}>
            <Guard name={pageName}>{first ? <FirstStart store={store} /> : overlay ? results
              : route.page === "search" ? results
              : route.page === "entry" ? <EntryPage key={idOf({ ...ref!, member: undefined })} />
              : route.page === "library" ? <LibraryPage />
              : route.page === "explain" ? <ExplainPage />
              : route.page === "news" ? <NewsPage />
              : route.page === "export" ? <ExportPage />
              : <SettingsPage inspect={inspect} toggleInspect={() => setInspect(!inspect)} />}</Guard>
          </div>
          <Player stage={stage} main={main} />
        </main>
      </div>
      {panel && <Layer id="update-panel" label="Update" gizmo="gzm-dialog" from={document.querySelector('[data-ui="update"]')} first="update-close" close={() => setPanel(false)}><UpdatePanel store={store} close={() => setPanel(false)} /></Layer>}
      {large && <Layer id="picture-view" label="Picture" gizmo="gzm-picture-view" className="view" from={large.from} first="picture-close" close={() => setLarge(undefined)}><LargePicture list={large.list} first={large.first} close={() => setLarge(undefined)} /></Layer>}
      {menu && <Layer id="context-menu" label="Context menu" menu={menu} close={() => setMenu(undefined)} />}
      <DevInspect enabled={inspect} freeze={!!settings.seen.freeze} searchInputRef={field} onToggle={() => setInspect((on) => !on)} getPage={() => ({ app: "Vision Engine Docs", title: pageName, facts: { page: route.page } })} />
    </StageProvider>
    </Looks.Provider>
  );
}

if (linux) document.documentElement.dataset.system = "linux";
createRoot(document.getElementById("root")!).render(<App />);
