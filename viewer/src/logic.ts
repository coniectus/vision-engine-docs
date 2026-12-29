import type { Access, Change, Delta, Entry, Hit, Kind, Member, Progress, Ref, Settings, Status } from "./api.ts";
import { locale } from "./language/locale.ts";
import { plain } from "./markdown.ts";

export const KINDS: Kind[] = ["class", "enum", "datatype", "library", "global", "guide"];

/* ---------- Names ---------- */

export const title = (r: Ref) => [r.name, r.member].filter(Boolean).join(".");
export const idOf = (r: Ref) => `${r.kind}:${title(r)}`;

/** The name as a script writes it. Members of the global lists stand on their own. */
export const symbolOf = (r: Ref) => (r.kind === "global" && r.member ? r.member : (r.kind === "enum" ? "Enum." : "") + title(r));

export function asRef(hit: Hit): Ref {
  if (hit.kind === "member") return { kind: hit.ownerKind ?? "class", name: hit.owner ?? "", member: hit.name };
  if (hit.kind === "enumItem") return { kind: "enum", name: hit.owner ?? "", member: hit.name };
  return { kind: hit.kind, name: hit.name };
}

export function remember(list: Ref[], r: Ref, limit = 12): Ref[] {
  return [r, ...list.filter((item) => idOf(item) !== idOf(r))].slice(0, limit);
}

/** Pressed keys as `Ctrl+Shift+F8`. Null while only Ctrl, Alt or Shift are held, empty for keys that other programs need. */
export function keysFrom(e: Pick<KeyboardEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "code" | "key">): string | null {
  if (["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(e.key)) return null;
  const key = /^(?:Key([A-Z])|Digit(\d)|(F(?:1\d|2[0-4]|[1-9])))$/.exec(e.code);
  if (!key || e.metaKey) return "";
  const held = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean).join("+");
  const fine = key[3] ? held && key[3] !== "F12" && !(key[3] === "F4" && e.altKey) : held === "Ctrl+Shift" || held === "Alt+Shift";
  return fine ? `${held}+${key[1] ?? key[2] ?? key[3]}` : "";
}

/* ---------- Members ---------- */

export interface Lock {
  icon: "lock" | "plug" | "block";
  label: string;
}

/** What a script cannot do with a member. `null` means everything is open. */
export function lockOf(m: { kind: Member["kind"]; access: { read: Access; write: Access } }): Lock | null {
  const { read, write } = m.access;
  if (read === "roblox") return { icon: "block", label: "Roblox only" };
  if (read === "plugin") return { icon: "plug", label: "Plugins only" };
  if (read === "none") return write === "none" ? { icon: "block", label: "Not available to scripts" } : { icon: "lock", label: "Write only" };
  if (m.kind !== "property") return null;
  if (write === "none") return { icon: "lock", label: "Read only" };
  if (write === "plugin") return { icon: "plug", label: "Only plugins can change it" };
  if (write === "roblox") return { icon: "block", label: "Only Roblox can change it" };
  return null;
}

/** Internal means out of reach for a script. The upstream `Hidden` tag only hides a property in Studio: Position has it. */
export const isInternal = (m: Member) => m.access.read === "roblox" || m.access.read === "none" || m.tags.includes("NotScriptable");

export function variableName(name: string): string {
  return name.replace(/^[A-Z]+(?=[A-Z][a-z])|^[A-Z]+$|^[A-Z]/, (s) => s.toLowerCase());
}

export function snippet(owner: Pick<Entry, "kind" | "name" | "tags">, m: Pick<Member, "kind" | "name" | "params">): string {
  const args = m.params.map((p) => (p.name === "..." ? "..." : p.name.replace(/\W/g, "") || "value")).join(", ");
  const isStatic = owner.kind === "library" || m.kind === "constructor" || m.kind === "constant" || (owner.kind === "datatype" && m.kind === "function");
  const target = owner.kind === "global" ? "" : isStatic ? owner.name : variableName(owner.name);
  const service = owner.kind === "class" && owner.tags.includes("Service") ? `local ${target} = game:GetService("${owner.name}")\n` : "";
  const field = target ? `${target}.${m.name}` : m.name;
  switch (m.kind) {
    case "method":
      return `${service}${target}:${m.name}(${args})`;
    case "event":
      return `${service}${field}:Connect(function(${args})\n\t\nend)`;
    case "callback":
      return `${service}${field} = function(${args})\n\t\nend`;
    case "function":
    case "constructor":
      return `${service}${field}(${args})`;
    default:
      return service + field;
  }
}

export interface Group {
  name: string;
  inherited: boolean;
  members: Member[];
}

export function groupMembers(entry: Entry, filter: string, showHidden: boolean, wanted?: string): Group[] {
  const needle = filter.trim().toLowerCase();
  const groups = new Map<string, Group>();
  for (const name of [entry.name, ...entry.chain]) groups.set(name, { name, inherited: name !== entry.name, members: [] });
  for (const m of entry.members) {
    if (m.name !== wanted && !showHidden && (m.deprecated || isInternal(m))) continue;
    if (needle && !m.name.toLowerCase().includes(needle)) continue;
    const from = m.from || entry.name;
    if (!groups.has(from)) groups.set(from, { name: from, inherited: from !== entry.name, members: [] });
    groups.get(from)!.members.push(m);
  }
  return [...groups.values()].filter((g) => g.members.length);
}

/* ---------- What changed ---------- */

export interface ChangeGroup {
  ref: Ref;
  whole: boolean;
  members: Ref[];
}

export function deltaRef(d: Delta): Ref {
  if (!d.owner) return { kind: d.kind === "member" || d.kind === "enumItem" ? "class" : d.kind, name: d.name };
  return { kind: d.kind === "enum" || d.kind === "enumItem" ? "enum" : "class", name: d.owner, member: d.name };
}

/** One line per class or enum. A new class is one thing, so its members are not listed again. */
export function groupChanges(list: Delta[]): ChangeGroup[] {
  const groups = new Map<string, ChangeGroup>();
  for (const d of list) {
    const ref = deltaRef(d);
    const owner: Ref = { kind: ref.kind, name: ref.name };
    const key = idOf(owner);
    if (!groups.has(key)) groups.set(key, { ref: owner, whole: false, members: [] });
    const group = groups.get(key)!;
    if (ref.member) group.members.push(ref);
    else group.whole = true;
  }
  return [...groups.values()].sort((a, b) => Number(b.whole) - Number(a.whole) || a.ref.name.localeCompare(b.ref.name));
}

/** What changed about one class or enum, with each member under it. */
export function groupChanged(list: Change[]): { ref: Ref; items: { ref: Ref; before: string; after: string }[] }[] {
  const groups = new Map<string, { ref: Ref; items: { ref: Ref; before: string; after: string }[] }>();
  for (const c of list) {
    const ref = deltaRef(c.ref);
    const owner: Ref = { kind: ref.kind, name: ref.name };
    const key = idOf(owner);
    if (!groups.has(key)) groups.set(key, { ref: owner, items: [] });
    groups.get(key)!.items.push({ ref, ...difference(c) });
  }
  return [...groups.values()].sort((a, b) => a.ref.name.localeCompare(b.ref.name));
}

export interface ApiChanges {
  added: Delta[];
  removed: Delta[];
  changed: Change[];
}

/** Ordinary scripts first. The rest is for Roblox itself, and `entries` says how many lines it makes. */
export function splitChanges(api: ApiChanges): { open: ApiChanges; internal: ApiChanges & { entries: number } } {
  const pick = (hidden: boolean): ApiChanges => ({
    added: api.added.filter((d) => !!d.hidden === hidden),
    removed: api.removed.filter((d) => !!d.hidden === hidden),
    changed: api.changed.filter((c) => !!c.ref.hidden === hidden),
  });
  const internal = pick(true);
  return { open: pick(false), internal: { ...internal, entries: groupChanges(internal.added).length + groupChanged(internal.changed).length + groupChanges(internal.removed).length } };
}

/** "Part", "Part and Tool", "Part, Tool and Seat". */
export function listed(names: string[]): string {
  return names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

/** What an export of chosen entries takes along, in words. */
export function takesAlong(names: string[], entries: number, related: boolean): string {
  const more = entries - names.length;
  if (!related) return `Only ${listed(names)}`;
  if (more <= 0) return `${listed(names)}. Nothing else is needed`;
  const chosen = names.length > 3 ? `${names.length} entries` : listed(names);
  return `${chosen}${names.length > 1 && names.length <= 3 ? "," : ""} and ${amount(more, "entry", "entries")} ${names.length === 1 ? "it needs" : "they need"}`;
}

/** Words of the engine for a member that ordinary scripts may not touch. */
const CLOSED = /^(?:(?:Read|Write)=)?\w*Security,?$|^NotScriptable,?$/;

/** The words that differ between two descriptions of the same member. */
export function difference(c: Change): { before: string; after: string } {
  const text = (v: unknown) => (typeof v === "string" ? v : JSON.stringify(v));
  const words = (v: unknown) => text(v).replace(/,(?=\S)/g, ", ").split(/\s+/).filter((w) => w && w !== "None");
  const same = (a?: string, b?: string) => a?.replace(/,$/, "") === b?.replace(/,$/, "");
  const before = words(c.before);
  const after = words(c.after);
  while (before.length && after.length && same(before[0], after[0])) before.shift(), after.shift();
  while (before.length && after.length && same(before.at(-1), after.at(-1))) before.pop(), after.pop();
  if (!after.length && before.some((w) => CLOSED.test(w)) && before.every((w) => CLOSED.test(w) || /^(Hidden|NotBrowsable|Read=None),?$/.test(w))) return { before: "", after: "open to scripts" };
  const join = (list: string[]) => list.join(" ").replace(/,$/, "");
  return { before: join(before), after: join(after) };
}

/* ---------- Words and numbers ---------- */

export const shortVersion = (v: string | null) => (v ? v.split(".").slice(0, 2).join(".") : "");

/** The first sentence, without markup. A point inside a name or an abbreviation does not end it. */
export function sentence(raw: string): string {
  const text = plain(raw);
  const end = /^.*?(?<!\b(?:e\.g|i\.e|etc|vs|approx|no))[.!?](?=\s+[^a-z]|$)/s.exec(text);
  return end ? end[0] : text;
}

const day = (at: number) => new Date(at * 1000).setHours(0, 0, 0, 0);

export function dayWord(at: number, now = Date.now() / 1000): string {
  const days = Math.round((day(now) - day(at)) / 86_400_000);
  if (days === 0) return "today";
  if (days === 1) return "yesterday";
  const date = new Date(at * 1000);
  const sameYear = date.getFullYear() === new Date(now * 1000).getFullYear();
  return date.toLocaleDateString(locale.now, { day: "numeric", month: "long", year: sameYear ? undefined : "numeric" });
}

export const stamp = (at: number) => new Date(at * 1000).toLocaleString(locale.now, { dateStyle: "medium", timeStyle: "short" });

export function brief(s: Status, now?: number): string {
  if (!s.ready) return "No documentation yet";
  const updated = s.updatedAt ? `updated ${dayWord(s.updatedAt, now)}` : "";
  if (!s.engineVersion) return updated ? `Documentation ${updated}` : "Documentation";
  return [`Engine ${shortVersion(s.engineVersion)}`, updated].filter(Boolean).join(", ");
}

export function bytes(n: number): string {
  if (n >= 1_048_576) return `${(n / 1_048_576).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} bytes`;
}

export const amount = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString(locale.now)} ${n === 1 ? one : many}`;

/* ---------- Updating ---------- */

export function shouldStart(s: Status, p: Settings, now = Date.now() / 1000): boolean {
  if (!p.updateOnOpen) return false;
  if (!s.ready) return true;
  if (!s.lastCheck || s.lastCheck.state === "unknown") return true;
  const age = now - s.lastCheck.at;
  return age < 0 || age >= 3600;
}

/** Milliseconds until the daily check in the tray is due. */
export function dailyDelay(last: number, now = Date.now() / 1000): number {
  return Math.min(86_400, Math.max(60, last + 86_400 - now)) * 1000;
}

/** 0 to 1 when the amount is known, `null` while it is not. */
export function fraction(p?: Progress): number | null {
  if (!p) return 0;
  if (p.step === "done" || p.step === "skipped") return 1;
  return p.total ? Math.min(1, (p.done ?? 0) / p.total) : null;
}

/* ---------- Highlighting ---------- */

const TOKEN =
  /--\[(=*)\[[\s\S]*?(?:\]\1\]|$)|--[^\n]*|\[(=*)\[[\s\S]*?(?:\]\2\]|$)|"(?:\\[\s\S]|[^"\\\n])*"?|'(?:\\[\s\S]|[^'\\\n])*'?|`(?:\\[\s\S]|[^`\\])*`?|0[xXbB][\da-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?|[A-Za-z_]\w*|\s+|[\s\S]/g;
const WORDS = new Set("and break continue do else elseif end export false for function if in local nil not or repeat return self then true type typeof until while".split(" "));

export interface Token {
  text: string;
  role: string;
}

export function lex(source: string): Token[] {
  const tokens: Token[] = [];
  let before = "";
  for (const m of source.matchAll(TOKEN)) {
    const text = m[0];
    const next = source[m.index + text.length];
    let role = "";
    if (text.startsWith("--")) role = "comment";
    else if (/^["'`]|^\[=*\[/.test(text)) role = "string";
    else if (/^\d/.test(text)) role = "number";
    else if (!/^\w/.test(text)) role = text.trim() ? "operator" : "";
    else if (WORDS.has(text) && before !== "." && before !== ":") role = "keyword";
    else if (text === "Enum") role = "enum";
    else if (next === "(" || next === '"' || next === "{") role = "func";
    else if (before === ":") role = "type";
    else if (before === ".") role = "prop";
    else if (/^[A-Z]|^(?:string|number|boolean|bool|any|void|unknown|never|thread|buffer|table|float|double|int|int64)$/.test(text)) role = "type";
    const last = tokens.at(-1);
    if (last && last.role === role) last.text += text;
    else tokens.push({ text, role });
    if (text.trim()) before = text;
  }
  return tokens;
}

/** The colors of each line. A text or a comment over several lines keeps its color on all of them. */
export function lexLines(source: string): Token[][] {
  const lines: Token[][] = [[]];
  for (const { text, role } of lex(source))
    text.split("\n").forEach((part, i) => {
      if (i) lines.push([]);
      if (part) lines.at(-1)!.push({ text: part, role });
    });
  return lines;
}

/** Newest first, a hundred numbers to a group. */
export function groupReleases(releases: number[]): { group: number; list: number[] }[] {
  const groups = new Map<number, number[]>();
  for (const n of releases) groups.set(Math.floor(n / 100), [...(groups.get(Math.floor(n / 100)) ?? []), n]);
  return [...groups].map(([group, list]) => ({ group, list }));
}
