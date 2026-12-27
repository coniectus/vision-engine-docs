/** Translates the documentation on this computer: one worker with one model, and a store for what it already did. */
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { call, message } from "../api";
import { inline, type Span } from "../markdown";
import { fromLoose, fromMarkup, inFieldWords, toLoose, toMarkup } from "./wording";

export interface Pack {
  code: string;
  version: string;
  bytes: number;
  parts: string[];
  ready: boolean;
}
export interface TranslatorState {
  /** The language of the interface. */
  code: string;
  packs?: Pack[];
  /** Its pages: no model exists, not here yet, on its way, in use. */
  pages: "none" | "missing" | "getting" | "ready" | "failed";
  /** From 0 to 1 while it is on its way. */
  progress: number;
  error?: string;
  /** The reader wants the pages as they were written. */
  original: boolean;
}

/** These are written without spaces, so a model loses the place of a tag in them. */
const UNSPACED = /^(ja|zh|th)/;
const BATCH = 6;
const REST = 4 * 60_000;

let state: TranslatorState = { code: "en", pages: "none", progress: 0, original: false };
const listeners = new Set<() => void>();
function set(changes: Partial<TranslatorState>) {
  state = { ...state, ...changes };
  for (const tell of listeners) tell();
}
const subscribe = (tell: () => void) => (listeners.add(tell), () => void listeners.delete(tell));
export const useTranslator = () => useSyncExternalStore(subscribe, () => state);
export const showOriginal = (original: boolean) => set({ original });

/* ---------- The worker ---------- */

let worker: Worker | null = null;
let opened: Promise<void> | null = null;
let last = 0;
let resting = 0;
/** Goes up when another language is chosen. What was asked for before no longer counts then. */
let turn = 0;
const asked = new Map<number, { yes: (value: never) => void; no: (e: Error) => void }>();

function ask<T>(name: string, ...args: unknown[]): Promise<T> {
  return new Promise((yes, no) => {
    asked.set(++last, { yes, no });
    worker!.postMessage({ id: last, name, args });
  });
}
function close() {
  worker?.terminate();
  worker = null;
  opened = null;
  returning = null;
  for (const { no } of asked.values()) no(new Error("The translator was closed."));
  asked.clear();
}
async function bytesOf(code: string, part: string): Promise<ArrayBuffer> {
  const { data } = await call("language.file", { code, part });
  const quick = (Uint8Array as unknown as { fromBase64?: (text: string) => Uint8Array<ArrayBuffer> }).fromBase64;
  return (quick ? quick(data) : Uint8Array.from(atob(data), (c) => c.charCodeAt(0))).buffer;
}
type Files = Record<string, ArrayBuffer>;
async function load(from: string, to: string, parts: string[], code: string) {
  const files: Files = Object.fromEntries(await Promise.all(parts.map(async (part) => [part.replace("back-", ""), await bytesOf(code, part)] as const)));
  await ask("loadTranslationModel", { from, to }, { model: files.model, shortlist: files.lex, vocabs: files.vocab ? [files.vocab] : [files.srcvocab, files.trgvocab], qualityModel: null, config: {} });
}
const back = (part: string) => part.startsWith("back-");
async function start(pack: Pack) {
  worker = new Worker("/translator/translator-worker.js");
  const own = worker;
  own.onmessage = ({ data: { id, result, error } }) => {
    const waiting = asked.get(id);
    asked.delete(id);
    if (error) waiting?.no(new Error(error.message));
    else waiting?.yes(result as never);
  };
  own.onerror = () => own === worker && close();
  await ask("initialize", {});
  await load("en", pack.code, pack.parts.filter((part) => !back(part)), pack.code);
}
/** Opens the worker when there is something to do. A model needs much memory, so it goes again after a while. */
function ready(): Promise<void> {
  clearTimeout(resting);
  resting = window.setTimeout(close, REST);
  return (opened ??= start(state.packs!.find((p) => p.code === state.code)!));
}
async function run(texts: string[], html: boolean): Promise<string[]> {
  if (!texts.length) return [];
  await ready();
  const answers = await ask<{ target: { text: string } }[]>("translate", { models: [{ from: "en", to: state.code }], texts: texts.map((text) => ({ text, html, qualityScores: false })) });
  return answers.map((it) => it.target.text);
}

/** What the reader typed, in English. It loads the model for the way back when it is first needed. */
let returning: Promise<void> | null = null;
export async function toEnglish(text: string): Promise<string> {
  const { code, pages, packs } = state;
  const parts = packs?.find((p) => p.code === code)?.parts.filter(back) ?? [];
  if (pages !== "ready" || !parts.length) return text;
  await ready();
  const mine = turn;
  try {
    await (returning ??= load(code, "en", parts, code));
  } catch (e) {
    // The next try fetches what was damaged.
    if (mine === turn) {
      close();
      set({ pages: "failed", error: message(e) });
    }
    throw e;
  }
  const [answer] = await ask<{ target: { text: string } }[]>("translate", { models: [{ from: code, to: "en" }], texts: [{ text, html: false, qualityScores: false }] });
  return inFieldWords(answer.target.text.replace(/[.?!。]+$/, ""));
}

/** Plain words, no name of the reference such as TweenService or Part.Size. */
const SPOKEN = /^(?!.*[a-z][A-Z])[\p{L}\p{M}\p{N}\s?¿!¡,'’-]{2,120}$/u;
/** The English words for a search. Nothing while they are the same or not known. */
export function useEnglish(q: string): { english: string; asking: boolean } {
  const { code, pages } = useTranslator();
  const [found, setFound] = useState({ q: "", english: "" });
  const on = pages === "ready" && q.length >= (UNSPACED.test(code) ? 1 : 4) && SPOKEN.test(q);
  useEffect(() => {
    if (!on) return;
    let live = true;
    const timer = setTimeout(() => {
      toEnglish(q).then((english) => live && setFound({ q, english: english.toLowerCase() === q.toLowerCase() ? "" : english }), () => live && setFound({ q, english: "" }));
    }, 180);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [on, q, code]);
  const current = found.q === q;
  return { english: on && current ? found.english : "", asking: on && !current };
}

/** Every text in its place. One that lost a name or a link stays as it was written. */
async function translate(list: Span[][], plain = UNSPACED.test(state.code), deep = 0): Promise<Span[][]> {
  const wordings = list.map((spans) => toMarkup(spans, plain));
  const todo = wordings.flatMap((w, i) => (w.markup ? [i] : []));
  const answers = await run(todo.map((i) => wordings[i].markup), !plain);
  const out = [...list];
  const again: number[] = [];
  const lost: number[] = [];
  todo.forEach((i, n) => {
    const spans = fromMarkup(answers[n], wordings[i], plain);
    if (spans) out[i] = spans;
    else (plain ? lost : again).push(i);
  });
  if (again.length) (await translate(again.map((i) => list[i]), true, deep)).forEach((spans, n) => (out[again[n]] = spans));
  if (lost.length) {
    const loose = lost.map((i) => toLoose(list[i]));
    const answers = await run(loose.map((w) => w.markup), false);
    lost.forEach((i, n) => (out[i] = fromLoose(answers[n], loose[n]) ?? out[i]));
  }
  // The words inside a link or an emphasis were only a name in the sentence around them.
  if (plain && deep < 3) {
    const inner = todo.flatMap((i) => (out[i] === list[i] || lost.includes(i) ? [] : out[i].flatMap((s, k) => ("spans" in s ? [{ i, k, s }] : []))));
    if (inner.length) {
      const done = await translate(inner.map(({ s }) => s.spans), true, deep + 1);
      inner.forEach(({ i, k, s }, n) => (out[i][k] = { ...s, spans: done[n] }));
    }
  }
  return out;
}

/* ---------- What was translated before ---------- */

const STORE = "texts";
let store: Promise<IDBDatabase | null> | null = null;
const open = () =>
  (store ??= new Promise((done) => {
    const request = indexedDB.open("translations", 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE);
    request.onsuccess = () => done(request.result);
    request.onerror = request.onblocked = () => done(null);
  }));
/** A newer model or a newer way to split a text begins anew. */
const keyOf = (code: string, text: string) => `${code}|${versions.get(code) ?? ""}|3|${text}`;
const versions = new Map<string, string>();
async function remembered(keys: string[]): Promise<(Span[] | undefined)[]> {
  const db = await open();
  if (!db) return keys.map(() => undefined);
  const from = db.transaction(STORE).objectStore(STORE);
  return Promise.all(keys.map((key) => new Promise<Span[] | undefined>((done) => {
    const request = from.get(key);
    request.onsuccess = () => done(request.result);
    request.onerror = () => done(undefined);
  })));
}
async function keep(entries: [string, Span[]][]) {
  const db = await open();
  if (!db || !entries.length) return;
  const into = db.transaction(STORE, "readwrite").objectStore(STORE);
  for (const [key, spans] of entries) into.put(spans, key);
}
async function forget(code: string) {
  const db = await open();
  db?.transaction(STORE, "readwrite").objectStore(STORE).delete(IDBKeyRange.bound(`${code}|`, `${code}|\uffff`));
}

/* ---------- The queue ---------- */

const known = new Map<string, Span[]>();
/** Texts on the screen, from the top. One that left the screen before its turn is dropped. */
const wanted = new Map<string, { text: string; readers: Set<() => void> }>();
let working = false;

async function work() {
  if (working) return;
  working = true;
  // The rest of the page asks in the same moment.
  await new Promise((done) => setTimeout(done));
  while (wanted.size && state.pages === "ready") {
    const mine = turn;
    try {
      const all = [...wanted.entries()].slice(0, 60);
      const old = await remembered(all.map(([key]) => key));
      const found = all.filter(([key], i) => old[i] && known.set(key, old[i]!));
      const batch = found.length ? [] : all.slice(0, BATCH);
      if (batch.length) {
        const done = await translate(batch.map(([, it]) => inline(it.text)));
        if (mine !== turn) continue;
        batch.forEach(([key], i) => known.set(key, done[i]));
        void keep(batch.map(([key], i) => [key, done[i]]));
      }
      for (const [key] of [...found, ...batch]) {
        // The view can have been drawn anew meanwhile, so whoever waits now is told.
        const waiting = wanted.get(key);
        wanted.delete(key);
        for (const tell of waiting?.readers ?? []) tell();
      }
    } catch (e) {
      if (mine !== turn) continue;
      close();
      set({ pages: "failed", error: message(e) });
    }
  }
  working = false;
}

/** The pieces of a text in the language of the reader, or as written until they are there. */
export function useWords(text: string): { spans: Span[]; pending: boolean; translated: boolean } {
  const { code, pages, original } = useTranslator();
  const written = useMemo(() => inline(text), [text]);
  const [, renew] = useState(0);
  const on = pages === "ready" && !original && !!text;
  const key = keyOf(code, text);
  const done = on ? known.get(key) : undefined;
  useEffect(() => {
    if (!on) return;
    const tell = () => renew((n) => n + 1);
    // It can have arrived between drawing and here.
    if (known.has(key)) return done ? undefined : tell();
    const entry = wanted.get(key) ?? { text, readers: new Set() };
    entry.readers.add(tell);
    wanted.set(key, entry);
    void work();
    return () => {
      entry.readers.delete(tell);
      if (!entry.readers.size && wanted.get(key) === entry) wanted.delete(key);
    };
  }, [on, key]);
  return { spans: done ?? written, pending: on && !done, translated: !!done };
}

/* ---------- Choosing ---------- */

async function read() {
  const { languages } = await call("language.list", {});
  for (const it of languages) versions.set(it.code, it.version);
  return languages;
}
/** The interface changes at once. Pages follow when their model is on this computer. */
export async function chooseLanguage(code: string) {
  if (code === state.code && state.packs) return;
  turn++;
  close();
  known.clear();
  wanted.clear();
  set({ code, pages: "none", progress: 0, error: undefined, original: false });
  try {
    const packs = state.packs ?? (await read());
    if (state.code !== code) return;
    const pack = packs.find((p) => p.code === code);
    set({ packs, pages: pack ? (pack.ready ? "ready" : "missing") : "none" });
    // The first page should not wait for the model.
    if (pack?.ready) void ready().catch(() => undefined);
  } catch (e) {
    if (state.code === code) set({ pages: "failed", error: message(e) });
  }
}
export async function getPages() {
  const { code } = state;
  if (state.pages === "getting") return;
  set({ pages: "getting", progress: 0, error: undefined });
  try {
    await call("language.load", { code }, (p) => state.code === code && set({ progress: p.total ? (p.done ?? 0) / p.total : 0 }));
    const packs = await read();
    set(state.code === code ? { packs, pages: "ready" } : { packs });
  } catch (e) {
    if (state.code === code) set({ pages: "failed", error: message(e) });
  }
}
export async function removePages(code: string) {
  if (code === state.code) {
    turn++;
    close();
    known.clear();
    set({ pages: "missing" });
  }
  await call("language.remove", { code });
  await forget(code);
  set({ packs: await read() });
}
/** After a failure, the next try begins with what is on the disk. */
export async function tryAgain() {
  const packs = await read();
  const pack = packs.find((p) => p.code === state.code);
  if (pack?.ready) set({ packs, pages: "ready", error: undefined });
  else await getPages();
}
