import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FILES, type Corner, type MediaSettings } from "./media";

export const kinds = { class: "Classes", enum: "Enums", datatype: "Data types", library: "Libraries", global: "Globals", guide: "Guides" };
export type Kind = keyof typeof kinds;
export interface Ref {
  kind: Kind;
  name: string;
  member?: string;
}
export interface Hit {
  kind: Kind | "member" | "enumItem";
  owner: string | null;
  ownerKind?: Kind | null;
  name: string;
  signature?: string;
  summary: string;
  deprecated: boolean;
  matched: "name" | "text";
}
export interface Sample {
  title: string;
  description: string;
  code: string;
  language: string;
}
export type Access = "everyone" | "plugin" | "roblox" | "none";
export interface Member {
  name: string;
  kind: "property" | "method" | "event" | "callback" | "function" | "constructor" | "constant";
  from: string;
  signature: string;
  type?: string;
  params: { name: string; type: string; default?: string; summary: string }[];
  returns: { type: string; summary: string }[];
  summary: string;
  description: string;
  access: { read: Access; write: Access; note?: string };
  yields: boolean;
  threadSafety?: string;
  tags: string[];
  deprecated: string | null;
  default?: string;
  samples: Sample[];
}
export interface Entry {
  kind: Kind;
  name: string;
  summary: string;
  description: string;
  url: string;
  deprecated: string | null;
  tags: string[];
  memoryCategory?: string;
  chain: string[];
  children: string[];
  /** What the scripts of the documentation use most of a class. */
  mostUsed?: string[];
  usedBy: { kind: Kind; name: string; how: string }[];
  members: Member[];
  items?: { name: string; value: number; summary: string; deprecated: boolean }[];
  samples: Sample[];
  body?: string;
  /** A guide that is mostly a program, so its text is only a part of the page. */
  interactive?: boolean;
}
export type CountName = "classes" | "members" | "enums" | "datatypes" | "libraries" | "globals" | "guides" | "samples" | "releases";
export interface Status {
  ready: boolean;
  engineVersion: string | null;
  docsCommit: string | null;
  docsDate: string | null;
  latestRelease: number | null;
  updatedAt: number | null;
  dbBytes: number;
  counts: Record<CountName, number>;
  lastCheck: { at: number; state: "current" | "behind" | "unknown"; message?: string } | null;
}
export const parts = { api: "Engine API", docs: "Guides and examples", releases: "Release notes" };
export type Part = keyof typeof parts;
export interface Progress {
  part: Part | "finish";
  step: "looking" | "downloading" | "reading" | "saving" | "done" | "skipped" | "failed";
  done?: number;
  total?: number;
  /** Pages from before the newest ones. The first time these are hundreds. */
  older?: boolean;
  text: string;
}
export interface Report {
  ok: boolean;
  changed: boolean;
  parts: { id: Part; state: "updated" | "current" | "failed"; from: unknown; to: unknown; added: number; changed: number; removed: number; message?: string }[];
  undo: string | null;
  seconds: number;
}
/** Small remembered choices that have no field of their own in the settings. */
export interface Seen {
  tray?: boolean;
  exportFormat?: string;
  exportFolder?: string;
  freeze?: boolean;
  /** The version of the terms that the reader agreed to. */
  terms?: number;
  /** Missing counts as yes. */
  appOnOpen?: boolean;
  /** Missing counts as yes. */
  keepPlaying?: boolean;
  player?: { corner: Corner; large?: boolean };
}
/** What a look for a new version of the app found. */
export type AppFound = { state: "current" | "manual" } | { state: "new"; version: string; notes: string; bytes: number };
export interface Settings {
  updateOnOpen: boolean;
  dailyInTray: boolean;
  keepInTray: boolean;
  notifications: boolean;
  theme: string;
  /** Empty means as on this computer. */
  language: string;
  textScale: number;
  showHidden: boolean;
  /** The small search box over other programs. */
  hud: boolean;
  hudKeys: string;
  /** Reading a part of the screen: off until it is turned on. */
  screen: boolean;
  screenKeys: string;
  recent: Ref[];
  pinned: Ref[];
  seen: Seen;
  media?: MediaSettings;
}
export type Scope = { all: true } | { roots: { kind: Kind; name: string }[]; withRelated: boolean } | { blocks: string[] };
/** A part of the small app that Export can make. */
export interface Block { id: string; title: string; about: string; scopes: string[] }
export interface Preview {
  files: { path: string; bytes: number; head: string }[];
  entries: number;
  howTo: { title: string; text: string; code?: string }[];
  example: { code: string; language: string; explains: string };
}
export interface Written {
  folder: string;
  files: { path: string; bytes: number; state: "same" | "written" }[];
  kept: string[];
}
export interface Delta {
  kind: Kind | "member" | "enumItem";
  name: string;
  owner?: string | null;
  /** Out of reach for ordinary scripts. */
  hidden?: boolean;
}
export interface Change {
  ref: Delta;
  before: unknown;
  after: unknown;
}
/** What the reader of scripts says about one line. The first page of an old part is the new one. */
export interface Said {
  line: number;
  text: string;
  pages: Ref[];
}
/** Who can use an address of the web API. */
export type Who = "game" | "key" | "open" | "login" | "unsaid";
export interface WebItem { id: string; method: string; address: string; title: string; group: string; who: Who; deprecated: boolean }
export interface WebField { name: string; type: string; required: boolean; summary?: string; choices?: string[] }
export interface WebAction extends Omit<WebItem, "id"> {
  about: string;
  stage: string;
  instead: string;
  newer: string | null;
  engine: string | null;
  limit: string | null;
  scopes: string[];
  path: WebField[];
  query: WebField[];
  body: WebField[];
}
export type Side = "unknown" | "server" | "client";
type None = Record<string, never>;

export interface Calls {
  status: [None, Status];
  search: [{ q: string; kinds?: Kind[]; limit?: number; hidden?: boolean }, { total: number; hits: Hit[] }];
  browse: [{ kind: Kind; hidden?: boolean }, { items: { name: string; summary: string; group: string; deprecated: boolean; chain?: string[]; tags?: string[] }[] }];
  entry: [{ kind: Kind; name: string }, Entry | null];
  map: [{ name: string }, { center: string; chain: string[]; children: { name: string; count: number }[]; links: { to: string; kind: Kind; via: string[]; direction: "uses" | "usedBy" }[] }];
  releases: [None, { items: { release: number; title: string; date?: string; notes: number; stored: boolean }[] }];
  release: [{ release: number }, { release: number; url: string; notes: { kind: "improvement" | "fix"; status: "live" | "pending"; text: string }[]; api: { added: Delta[]; removed: Delta[]; changed: Change[] } | null } | null];
  "web.list": [None, { items: WebItem[] }];
  "web.entry": [{ id: string }, WebAction | null];
  examples: [{ q: string; limit?: number }, { total: number; items: { title: string; code: string; from: Ref }[] }];
  example: [{ name: string; member?: string }, (Sample & { line: number; from: Ref }) | null];
  explain: [{ text: string; side: Side }, { lines: Said[]; mistakes: Said[]; old: (Said & { name: string; now: string | null })[]; only: Said | null }];
  "settings.get": [None, Settings];
  "settings.set": [{ changes: Partial<Settings> }, Settings];
  "update.check": [None, { state: string; parts: { id: Part; state: string; have: unknown; latest: unknown; message?: string }[] }];
  "update.run": [{ parts?: Part[] }, Report];
  "update.cancel": [None, { cancelled: boolean }];
  "update.history": [None, { items: { id: string; at: number; summary: string; parts: unknown; canUndo: boolean }[] }];
  "update.undo": [{ id: string }, Status];
  "language.list": [None, { languages: { code: string; version: string; bytes: number; parts: string[]; ready: boolean }[] }];
  "language.load": [{ code: string }, { ready: boolean }];
  "language.file": [{ code: string; part: string }, { data: string }];
  "language.remove": [{ code: string }, { ready: boolean }];
  "media.sound": [{ url: string }, { type: string; bytes: number; data: string }];
  "export.list": [None, { formats: { id: string; title: string; forWhom: string; files: string[]; needs: string[]; blocks?: Block[] }[] }];
  "export.preview": [{ format: string; scope: Scope; folder?: string }, Preview];
  "export.write": [{ format: string; scope: Scope; folder: string }, Written];
}

export const desktop = isTauri();
export const linux = desktop && "__DOCS_LINUX__" in window;

export function message(e: unknown): string {
  if (typeof e === "object" && e && "message" in e) return [e.message, "hint" in e && e.hint].filter(Boolean).join(" ");
  return String(e);
}

/** Asks the docs. In a browser the development bridge streams the progress and the answer as lines of JSON. */
export async function call<K extends keyof Calls>(name: K, args: Calls[K][0], onProgress?: (p: Progress) => void): Promise<Calls[K][1]> {
  if (desktop) {
    const progress = new Channel<Progress>();
    progress.onmessage = (p) => onProgress?.(p);
    return invoke("call", { name, args, progress });
  }
  const response = await fetch("/call", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ name, args }) });
  if (!response.ok || !response.body) throw new Error("The docs process does not answer. Start it again and retry.");
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  let buffer = "";
  for (;;) {
    const { value, done } = await reader.read();
    buffer += value ?? "";
    const lines = buffer.split("\n");
    buffer = done ? "" : lines.pop()!;
    for (const line of lines) {
      if (!line.trim()) continue;
      const frame = JSON.parse(line);
      if ("error" in frame) throw frame.error;
      if ("progress" in frame) onProgress?.(frame.progress);
      else return frame.result;
    }
    if (done) throw new Error("The docs process stopped before it answered. Try again.");
  }
}

function openable(address: string): URL | null {
  let url: URL;
  try { url = new URL(address); } catch { return null; }
  if (url.protocol !== "https:" || url.port || url.username || url.password) return null;
  const known = url.hostname === "create.roblox.com" || (url.hostname === "github.com" && url.pathname.startsWith("/Roblox/")) || (url.origin === FILES && url.pathname.startsWith("/assets/")) || (url.hostname === "www.youtube.com" && url.pathname === "/watch");
  return known ? url : null;
}

/** What only the desktop window can do. */
export const host = {
  ready: () => invoke("painted"),
  window: (action: "minimize" | "toggleMaximize" | "close") => getCurrentWindow()[action](),
  events: (f: (action: string) => void) => listen<string>("viewer-action", (e) => f(e.payload)),
  opened: (f: (hit: Hit) => void) => listen<Hit>("viewer-open", (e) => f(e.payload)),
  hud: { ready: () => invoke<boolean>("hud_ready"), show: () => invoke("hud_show") },
  screen: {
    ready: () => invoke<boolean>("screen_ready"),
    pick: () => invoke("screen_pick"),
    take: () => invoke<ArrayBuffer>("screen_take"),
    copy: (text: string) => invoke<boolean>("screen_copy", { text }),
    taken: (f: () => void) => listen("viewer-screen", f),
  },
  pasted: () => invoke<ArrayBuffer>("pasted_picture"),
  folder: () => invoke<string | null>("pick_folder"),
  path: () => invoke<string>("data_path"),
  reveal: (path: string) => invoke("open_folder", { path }),
  canOpen: (address: string) => openable(address) !== null,
  link: async (address: string) => {
    const url = openable(address);
    if (!url) throw new Error("Only pages of the Roblox documentation open from here.");
    if (desktop) await invoke("open_link", { url: url.href });
    else window.open(url.href, "_blank", "noopener,noreferrer");
  },
  texts: (texts: Record<string, string>) => invoke("texts", { texts }),
  trayAvailable: () => invoke<boolean>("tray_available"),
  report: (state: string, busy: boolean) => invoke("tray_status", { state, busy }),
  notify: (body: string, action: "news" | "panel" | "app") => invoke("notify", { body, action }),
  app: {
    version: () => invoke<{ version: string; installed: boolean; manual: boolean }>("app_version"),
    look: () => invoke<AppFound>("app_look"),
    download: (heard: (p: { done: number; total: number | null }) => void) => {
      const progress = new Channel<{ done: number; total: number | null }>();
      progress.onmessage = heard;
      return invoke("app_download", { progress });
    },
    install: () => invoke("app_install"),
    page: () => invoke("app_page"),
    license: () => invoke("app_license"),
  },
  quit: () => invoke("quit"),
};
