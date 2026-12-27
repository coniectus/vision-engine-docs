/**
 * Reads the Markdown of the documentation into plain blocks. No DOM, no HTML output. The core cleans the pages. What
 * it should ever miss is dropped here: a tag, an entity or an opening without an end never reaches the screen.
 */
import type { Kind, Ref } from "./api.ts";
import { BESIDE, mediaOf, named as withNames, type Media } from "./media.ts";

export type Block =
  | { t: "p"; text: string }
  | { t: "h"; level: number; text: string }
  | { t: "code"; language: string; code: string }
  | { t: "list"; ordered: boolean; items: Block[][] }
  | { t: "table"; head: string[]; rows: string[][] }
  | { t: "note"; tone: string; blocks: Block[] };

export type Span =
  | { t: "text"; text: string }
  | { t: "code"; text: string }
  | { t: "strong" | "em"; spans: Span[] }
  | { t: "link"; href: string; spans: Span[] }
  | { t: "ref"; ref: Ref; label: string }
  | { t: "media"; media: Media };

export interface Page {
  blocks: Block[];
}

const REF = /^(Class|Enum|Datatype|Library|Global)\.(\w+)(?:[.:](\w+))?(?:\(\))?$/i;

/** Release notes write `Part.Size|Size`, a name with its label, and leave the kind out. */
const LABELLED = /^(\w+)(?:[.:](\w+))?(?:\(\))?$/;

/** `Class.Part.Anchored` and `Class.BasePart:GetMass()` name an entry of the library. */
export function docRef(path: string): Ref | undefined {
  const match = REF.exec(path.trim());
  if (!match) return undefined;
  const ref: Ref = { kind: match[1].toLowerCase() as Kind, name: match[2] };
  if (match[3]) ref.member = match[3];
  return ref;
}

const SHELVES: Record<string, Kind> = { classes: "class", enums: "enum", datatypes: "datatype", libraries: "library", globals: "global" };

/** An address of the documentation as an entry of the library. A guide is named by its path. */
export function pageRef(address: string): Ref | undefined {
  const path = /^https:\/\/create\.roblox\.com\/docs\/([^?#]+)(?:\?[^#]*)?(?:#(.*))?$/.exec(address);
  if (!path) return undefined;
  const entry = /^reference\/engine\/(\w+)\/(\w+)\/?$/.exec(path[1]);
  if (entry && SHELVES[entry[1]]) return { kind: SHELVES[entry[1]], name: entry[2], ...(/^\w+$/.test(path[2] ?? "") && { member: path[2] }) };
  return /^(reference|cloud\/reference)\//.test(path[1]) ? undefined : { kind: "guide", name: path[1].replace(/\/$/, "") };
}

const ENTITIES: Record<string, string> = {
  nbsp: " ", amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", mdash: "\u2014", ndash: "\u2013", hellip: "\u2026",
  times: "\u00d7", deg: "\u00b0", rarr: "\u2192", larr: "\u2190", le: "\u2264", ge: "\u2265", middot: "\u00b7", copy: "\u00a9", minus: "\u2212",
};
const ENTITY = /&(#\d{1,7}|#x[\da-f]{1,6}|[a-z]\w{1,31});/iy;

function entityAt(text: string, i: number): { shown: string; end: number } | undefined {
  ENTITY.lastIndex = i;
  const name = ENTITY.exec(text)?.[1];
  if (!name) return undefined;
  const code = /^#x/i.test(name) ? parseInt(name.slice(2), 16) : Number(name.slice(1));
  const shown = name[0] !== "#" ? ENTITIES[name] : code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : undefined;
  return shown === undefined ? undefined : { shown, end: ENTITY.lastIndex };
}

/* ---------- Text ---------- */

const isWord = (c: string | undefined) => c !== undefined && /[\p{L}\p{N}_]/u.test(c);
const isSpace = (c: string | undefined) => c === undefined || /\s/.test(c);

/**
 * Where code ends, which brackets belong together and where bold text ends, found in one walk over the text. Later
 * steps only look things up, so text full of openings without an end costs no more than any other.
 */
function survey(text: string) {
  const runs = Array.from(text.matchAll(/`+/g), (m) => ({ at: m.index, size: m[0].length, end: 0 }));
  const next = new Map<number, number>();
  for (const run of [...runs].reverse()) {
    run.end = next.get(run.size) ?? 0;
    next.set(run.size, run.at);
  }
  const code = new Map(runs.map((run) => [run.at, run]));
  const pairs = new Map<number, number>();
  const open: number[] = [];
  const bold: number[] = [];
  const star: number[] = [];
  const skip = /[`\\[\]*]/g;
  for (let m = skip.exec(text); m; m = skip.exec(text)) {
    const i = m.index;
    if (m[0] === "\\") skip.lastIndex = i + 2;
    else if (m[0] === "`") {
      const run = code.get(i);
      if (run) skip.lastIndex = run.end ? run.end + run.size : i + run.size;
    } else if (m[0] === "[") open.push(i);
    else if (m[0] === "]") {
      const start = open.pop();
      if (start !== undefined) pairs.set(start, i);
    } else {
      let end = i + 1;
      while (text[end] === "*") end++;
      if (end - i > 1) bold.push(end - 2);
      if (end - i !== 2) star.push(end - 1);
      skip.lastIndex = end;
    }
  }
  const after = (list: number[]) => {
    let at = 0;
    return (i: number) => {
      while (at < list.length && list[at] < i) at++;
      return list[at] ?? -1;
    };
  };
  return { code, pairs, bold: after(bold), star: after(star) };
}

/** The address behind a label, `(address "title")`. */
function addressAt(text: string, i: number): { href: string; end: number } | undefined {
  if (text[i] !== "(") return undefined;
  const last = Math.min(text.length, i + LONGEST_ADDRESS);
  let depth = 0;
  let at = i + 1;
  for (; at < last && !/\s/.test(text[at]); at++) {
    if (text[at] === "(") depth++;
    else if (text[at] === ")" && depth-- === 0) break;
  }
  const href = text.slice(i + 1, at).replace(/^<|>$/g, "");
  if (text[at] === ")") return { href, end: at + 1 };
  const title = /^\s+(?:"[^"]*"|'[^']*')?\s*\)/.exec(text.slice(at, last));
  return title ? { href, end: at + title[0].length } : undefined;
}

const TAG = /<\/?[A-Za-z][\w.:-]*(?=[\s/>]|$)/y;
const DEEPEST = 6;

export function inline(text: string, depth = 0): Span[] {
  const spans: Span[] = [];
  if (depth > DEEPEST) return [{ t: "text", text: text.replace(/[*`[\]<>\\]/g, "") }];
  if (!depth) text = withNames(text);
  const { code, pairs, bold, star } = survey(text);
  let words = "";
  let from = 0;
  let i = 0;
  /** No tag that begins before this place has an end. */
  let endless = 0;
  /** The same for the address behind a label. */
  let addressless = 0;
  /** Openings of comments that have no end in the rest of the text. */
  const unended = new Set<string>();
  /** Puts `shown` in the place of the text up to `end`. */
  const swap = (end: number, shown = "") => {
    words += text.slice(from, i) + shown;
    from = i = end;
  };
  const add = (end: number, span: Span) => {
    swap(end);
    if (words) spans.push({ t: "text", text: words });
    words = "";
    spans.push(span);
  };
  const find = /[`\\[!*_&<{]/g;
  for (;;) {
    find.lastIndex = i;
    const m = find.exec(text);
    if (!m) break;
    words += text.slice(from, m.index);
    from = i = m.index;
    const before = i ? text[i - 1] : undefined;
    const c = m[0];
    if (c === "`") {
      const run = code.get(i)!;
      if (!run.end) swap(i + run.size);
      else add(run.end + run.size, named(text.slice(i + run.size, run.end)));
    } else if (c === "\\") {
      if (/[!-/:-@[-`{-~]/.test(text[i + 1] ?? "")) swap(i + 2, text[i + 1]);
      else i++;
    } else if (c === "[" || (c === "!" && text[i + 1] === "[")) {
      const start = c === "!" ? i + 1 : i;
      const close = pairs.get(start);
      const to = close === undefined || close < addressless ? undefined : addressAt(text, close + 1);
      if (close !== undefined && !to && close >= addressless && text[close + 1] === "(") addressless = Math.max(addressless, wordEnd(text, close + 2) - 300);
      if (close === undefined) swap(start + 1, c === "!" ? "" : "[");
      else if (c === "!") {
        const media = to && mediaOf(to.href, plain(text.slice(start + 1, close)), text.slice(close, to.end).endsWith(BESIDE));
        if (media) add(to!.end, { t: "media", media });
        else swap(to?.end ?? close + 1);
      }
      else if (to) add(to.end, { t: "link", href: to.href, spans: inline(text.slice(i + 1, close), depth + 1) });
      else if (pairs.has(close + 1)) swap(pairs.get(close + 1)! + 1, text.slice(i + 1, close));
      else i++;
    } else if (c === "*") {
      let end = i + 1;
      while (text[end] === "*") end++;
      const alone = isSpace(before) && isSpace(text[end]);
      if (alone) i = end;
      else if (end - i > 1) {
        const close = isSpace(text[end]) ? -1 : bold(end);
        if (close > 0) add(close + 2, { t: "strong", spans: inline(text.slice(i + 2, close), depth + 1) });
        else swap(end);
      } else {
        const close = isWord(before) || isSpace(text[end]) ? -1 : star(end);
        if (close > 0 && !isSpace(text[close - 1]) && !isWord(text[close + 1])) add(close + 1, { t: "em", spans: inline(text.slice(end, close), depth + 1) });
        else if (isSpace(before) || isSpace(text[end])) swap(end);
        else i = end;
      }
    } else if (c === "_") {
      const size = text[i + 1] === "_" ? 2 : 1;
      const close = isWord(before) || isSpace(text[i + size]) || text[i + size] === "_" ? -1 : text.indexOf("_".repeat(size), i + size);
      if (close > 0 && close - i < 2000 && !isWord(text[close + size]) && !isSpace(text[close - 1])) add(close + size, { t: size === 2 ? "strong" : "em", spans: inline(text.slice(i + size, close), depth + 1) });
      else while (text[i] === "_") i++;
    } else if (c === "&") {
      const entity = entityAt(text, i);
      if (entity) swap(entity.end, entity.shown);
      else i++;
    } else if (c === "{" || text.startsWith("<!--", i)) {
      const [start, stop] = c === "{" ? ["{/*", "*/}"] : ["<!--", "-->"];
      const end = text.startsWith(start, i) && !unended.has(start) ? text.indexOf(stop, i) : -1;
      if (end > 0) swap(end + 3);
      else if (text.startsWith(start, i)) {
        unended.add(start);
        swap(i + start.length);
      } else i++;
    } else if (c === "<") {
      const link = /^<(https?:\/\/[^\s<>]{1,2000})>/.exec(text.slice(i, i + 2010));
      TAG.lastIndex = i;
      const tag = TAG.exec(text)?.[0];
      if (link) add(i + link[0].length, { t: "link", href: link[1], spans: [{ t: "text", text: link[1] }] });
      else if (!tag) i++;
      else {
        const end = i < endless ? -1 : tagEnd(text, i + tag.length);
        if (end < 0) endless = Math.max(endless, i + LONGEST_TAG);
        swap(end < 0 ? i + tag.length : end, /^<br$/i.test(tag) ? "\n" : "");
      }
    } else i++;
  }
  words += text.slice(from);
  if (words) spans.push({ t: "text", text: words });
  return spans;
}

const LONGEST_ADDRESS = 3000;
/** Where a run without spaces ends, looking no further than an address may be long. */
function wordEnd(text: string, from: number): number {
  let i = from;
  while (i < text.length && i < from + LONGEST_ADDRESS && !/\s/.test(text[i])) i++;
  return i;
}

const LONGEST_TAG = 3000;
function tagEnd(text: string, from: number): number {
  let quote = "";
  for (let i = from; i < Math.min(text.length, from + LONGEST_TAG); i++) {
    if (quote) {
      if (text[i] === quote) quote = "";
    } else if (text[i] === '"' || text[i] === "'") quote = text[i];
    else if (text[i] === ">") return i + 1;
  }
  return -1;
}

/** Inline code is a link when it names an entry. */
function named(raw: string): Span {
  const code = /^ .*` $|^ `.* $/s.test(raw) ? raw.slice(1, -1) : raw.replace(/\n/g, " ");
  const [path, alias] = code.split("|");
  const labelled = alias && !/\s/.test(code) && !docRef(path) ? LABELLED.exec(path) : null;
  const ref: Ref | undefined = labelled ? { kind: "class", name: labelled[1], ...(labelled[2] && { member: labelled[2] }) } : docRef(path);
  return ref ? { t: "ref", ref, label: alias || [ref.name, ref.member].filter(Boolean).join(".") } : { t: "code", text: code };
}

/** The words of a text without its markup, for a row where nothing inside can be a link. */
export function plain(text: string): string {
  const read = (spans: Span[]): string =>
    spans.map((s) => ("spans" in s ? read(s.spans) : s.t === "ref" ? s.label : s.t === "media" ? "" : s.text)).join("");
  return read(inline(text ?? "")).replace(/\s+/g, " ").trim();
}

/* ---------- Pages ---------- */

const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])(?:\s+(.*))?$/;
const FENCE = /^\s*(`{3,}|~{3,})(.*)$/;
const NOTE = /^\[!(\w{1,20})\]\s*$/;

/** A row of media over a row with their names becomes one row, in which each medium has its name. */
function tableNames(rows: string[][]) {
  const media = (cell: string) => /^!\[\]\([^\s()"]+\)$/.test(cell.trim());
  const words = (cell: string) => /^[^[\]()<>|`*]{1,80}$/.test(cell.trim());
  const out: string[][] = [];
  for (let i = 0; i < rows.length; i++) {
    const below = rows[i + 1];
    const fits = below?.length === rows[i].length && rows[i].every(media) && below.every(words);
    out.push(fits ? rows[i].map((cell, k) => cell.trim().replace("![]", () => `![${below[k].trim()}]`)) : rows[i]);
    if (fits) i++;
  }
  return out;
}

export function parse(source: string): Page {
  return { blocks: read(withNames(source ?? "").replace(/\r\n?/g, "\n").split("\n"), 0) };

  function read(lines: string[], depth: number): Block[] {
    const out: Block[] = [];
    let words: string[] = [];
    /** Adds a block of text unless nothing of it is to be seen, such as a tag alone. */
    const say = (raw: string, make: (text: string) => Block) => {
      const text = raw.trim();
      if (text && (!/[<{!]/.test(text) || inline(text).some((s) => s.t !== "text" || s.text.trim()))) out.push(make(text));
    };
    const flush = () => {
      if (words.length) say(words.join(" "), (text) => ({ t: "p", text }));
      words = [];
    };
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const start = line.trimStart();
      const mark = start.slice(0, 12);
      if (!start) {
        flush();
        continue;
      }
      const fence = FENCE.exec(line);
      const item = depth < DEEPEST ? ITEM.exec(line) : null;
      if (fence && !(fence[1][0] === "`" && fence[2].includes("`"))) {
        flush();
        const indent = indentOf(line);
        const code: string[] = [];
        for (i++; i < lines.length && !closes(lines[i], fence[1]); i++) code.push(lines[i].slice(Math.min(indent, indentOf(lines[i]))));
        out.push({ t: "code", language: fence[2].trim().split(/[\s{]/)[0] || "luau", code: code.join("\n").trimEnd() });
      } else if (/^#{1,6}(\s|$)/.test(mark)) {
        flush();
        const level = /^#+/.exec(mark)![0].length;
        say(start.slice(level).trimEnd().replace(/(?<=^|\s)#{1,6}$/, ""), (text) => ({ t: "h", level, text }));
      } else if (start.length < 200 && /^([-*_])(?:\s*\1){2,}\s*$/.test(start)) flush();
      else if (start[0] === ">" && depth < DEEPEST) {
        flush();
        const inner: string[] = [];
        for (; i < lines.length && lines[i].trimStart()[0] === ">"; i++) inner.push(lines[i].trimStart().replace(/^> ?/, ""));
        i--;
        const tone = NOTE.exec(inner[0]);
        out.push({ t: "note", tone: tone ? tone[1].toLowerCase() : "quote", blocks: read(tone ? inner.slice(1) : inner, depth + 1) });
      } else if (item) {
        flush();
        const ordered = /\d/.test(item[2]);
        const column = item[1].length;
        const items: string[][] = [[item[3] ?? ""]];
        let within = FENCE.exec(items[0][0])?.[1];
        while (i + 1 < lines.length) {
          const next = lines[i + 1];
          const inside = items[items.length - 1];
          if (within) {
            if (closes(next, within)) within = undefined;
            inside.push(next);
          } else {
            const sibling = ITEM.exec(next);
            if (sibling && sibling[1].length <= column) {
              if (sibling[1].length < column || /\d/.test(sibling[2]) !== ordered) break;
              items.push([sibling[3] ?? ""]);
              within = FENCE.exec(sibling[3] ?? "")?.[1];
            } else if (next.trim() && indentOf(next) <= column && (!lines[i].trim() || /^\s*(#|>|```|~~~)/.test(next))) break;
            else {
              inside.push(next);
              within = FENCE.exec(next)?.[1];
            }
          }
          i++;
        }
        out.push({ t: "list", ordered, items: items.map(([first, ...rest]) => read([first, ...dedent(rest)], depth + 1)).filter((it) => it.length) });
      } else if (line.includes("|") && /^[\s|:-]*$/.test(lines[i + 1] ?? "") && /-/.test(lines[i + 1] ?? "") && /\|/.test(lines[i + 1] ?? "")) {
        flush();
        const head = cells(line);
        const rows: string[][] = [];
        for (i += 2; i < lines.length && lines[i].includes("|"); i++) rows.push(cells(lines[i]));
        i--;
        out.push({ t: "table", head: head.some(Boolean) ? head : [], rows: tableNames(rows) });
      } else if (/[^\s|]/.test(line)) words.push(line.trim());
    }
    flush();
    return out;
  }
}

const cells = (row: string) => {
  const line = row.trim();
  return line.slice(line[0] === "|" ? 1 : 0, /(^|[^\\])\|$/.test(line) && line.length > 1 ? -1 : undefined).split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
};
const closes = (line: string, fence: string) => {
  const text = line.trim();
  return text.length >= fence.length && text.startsWith(fence) && text === fence[0].repeat(text.length);
};
const indentOf = (line: string) => line.length - line.trimStart().length;

function dedent(lines: string[]): string[] {
  let depth = Infinity;
  for (const line of lines) if (line.trim()) depth = Math.min(depth, indentOf(line));
  return depth && Number.isFinite(depth) ? lines.map((l) => l.slice(Math.min(depth, indentOf(l)))) : lines;
}
