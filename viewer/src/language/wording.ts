/** Turns the pieces of a text into one sentence a model can translate, and its answer back into pieces. No DOM. */
import type { Span } from "../markdown.ts";

export interface Wording {
  /** What the model reads. Empty when there is nothing to translate. */
  markup: string;
  kept: Span[];
}

/** Words of this field that a general model reads as something else, so "tweens" became teenagers. */
const TERMS = ["roblox studio", "roblox", "luau", "tweens?", "tweening", "studs?", "lerp", "humanoids?", "data ?stores?", "rigs?", "gizmos?", "raycasts?", "raycasting", "viewports?"];
const TERM = new RegExp(String.raw`\b(${TERMS.join("|")})\b|\b(?:[A-Z]?[a-z0-9]+[A-Z]\w*|\w+_\w+|[A-Za-z]\w*(?:[.:][A-Za-z]\w*)+(?:\(\))?|\w+\(\))`, "gi");
const NAME = /[a-z0-9][A-Z]|_|\w[.:]\w|\(\)/;

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const unescape = (text: string) => text.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#0?39;|&apos;/g, "'").replace(/&nbsp;/g, " ").replace(/&amp;/g, "&");

/**
 * A name, code or a term becomes X1, X2 and so on: a model keeps such a word and moves it to its place. A link or an emphasis
 * stays as a tag around its words. With `plain` it is held like a name, for a language where a tag loses its place.
 */
export function toMarkup(spans: Span[], plain = false): Wording {
  const kept: Span[] = [];
  let words = false;
  const hold = (span: Span) => `X${kept.push(span)}`;
  const safe = plain ? (text: string) => text : escape;
  const write = (list: Span[]): string =>
    list.map((s) => {
      switch (s.t) {
        case "text": {
          if (/\p{L}{2}/u.test(s.text)) words = true;
          let out = "";
          let from = 0;
          for (const found of s.text.matchAll(TERM)) {
            if (!found[1] && !NAME.test(found[0])) continue;
            out += safe(s.text.slice(from, found.index)) + hold({ t: "text", text: found[0] });
            from = found.index + found[0].length;
          }
          return out + safe(s.text.slice(from));
        }
        case "code":
        case "ref":
        case "media":
          return hold(s);
        case "strong":
        case "em":
        case "link": {
          if (plain) return hold(s);
          const at = kept.push(s);
          return `<b x="${at}">${write(s.spans)}</b>`;
        }
      }
    }).join("");
  const markup = write(spans);
  return { markup: words ? markup : "", kept };
}

const TOKEN = /<(\/?)b(?: x="(\d+)")?>|<[^>]*>|[^<]+/g;
const WIDE = /[\uFF10-\uFF19\uFF38]/g;
const HELD = /(?<![A-Za-z0-9])X(\d+)(?!\d)/;

/** Nothing when the answer lost a piece or has one twice, so the page never shows half a sentence. */
export function fromMarkup(answer: string, { kept }: Wording, plain = false): Span[] | null {
  const top: Span[] = [];
  const stack: Span[][] = [top];
  const used = new Set<number>();
  const text = (part: string): boolean =>
    part.replace(WIDE, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0)).split(HELD).every((it, i) => {
      const list = stack[stack.length - 1];
      if (i % 2 === 0) return it ? list.push({ t: "text", text: it }) > 0 : true;
      const at = Number(it) - 1;
      if (!kept[at] || used.has(at) || (!plain && "spans" in kept[at])) return false;
      used.add(at);
      return list.push(kept[at]) > 0;
    });
  if (plain) {
    if (!text(answer)) return null;
  } else
    for (const [all, close, x] of answer.matchAll(TOKEN)) {
      if (!all.startsWith("<")) {
        if (!text(unescape(all))) return null;
      } else if (close) {
        if (stack.length > 1) stack.pop();
      } else if (x) {
        const span = kept[Number(x) - 1];
        if (!span || !("spans" in span)) return null;
        const inner: Span[] = [];
        stack[stack.length - 1].push({ ...span, spans: inner });
        stack.push(inner);
        used.add(Number(x) - 1);
      }
    }
  if (stack.length > 1 || used.size < kept.length || (!plain && bare(top))) return null;
  return tidy(top);
}

/** A link or an emphasis without words. */
const bare = (spans: Span[]): boolean => spans.some((s) => "spans" in s && (!s.spans.some((x) => x.t !== "text" || x.text.trim()) || bare(s.spans)));

function tidy(spans: Span[]): Span[] {
  const out: Span[] = [];
  for (const s of spans) {
    const last = out[out.length - 1];
    if (s.t === "text" && last?.t === "text") last.text += s.text;
    else out.push(s.t === "text" ? { ...s } : "spans" in s ? { ...s, spans: tidy(s.spans) } : s);
  }
  return out.map((s) => (s.t === "text" ? { ...s, text: s.text.replace(/ {2,}/g, " ") } : s));
}

/** The last try, with every name written out, for a sentence in which a model loses the marks. */
export function toLoose(spans: Span[]): Wording {
  const kept: Span[] = [];
  const write = (list: Span[]): string =>
    list.map((s) => {
      if (s.t === "strong" || s.t === "em") return write(s.spans);
      if (s.t === "text") {
        for (const [name, term] of s.text.matchAll(TERM)) if (!term && NAME.test(name)) kept.push({ t: "text", text: name });
        return s.text;
      }
      kept.push(s);
      return wordsOf(s);
    }).join("");
  return { markup: write(spans), kept };
}
const wordsOf = (s: Span): string => ("spans" in s ? s.spans.map(wordsOf).join("") : s.t === "ref" ? s.label : s.t === "media" ? "" : s.text);
/** A link comes back where its words stand and is left out when they were translated. A lost name or code refuses the answer. */
export function fromLoose(answer: string, { kept }: Wording): Span[] | null {
  let out: Span[] = [{ t: "text", text: answer }];
  for (const span of kept) {
    const words = wordsOf(span);
    const at = words ? out.findIndex((s) => s.t === "text" && s.text.includes(words)) : -1;
    if (at < 0) {
      if (span.t === "text" || span.t === "code" || span.t === "media" || NAME.test(words)) return null;
      continue;
    }
    const { text } = out[at] as { text: string };
    const from = text.indexOf(words);
    const parts: Span[] = [{ t: "text", text: text.slice(0, from) }, span, { t: "text", text: text.slice(from + words.length) }];
    out = [...out.slice(0, at), ...parts.filter((s) => s.t !== "text" || s.text), ...out.slice(at + 1)];
  }
  return tidy(out);
}

/** What this field calls a thing that a general model names otherwise. */
export const inFieldWords = (english: string) => english.replace(/\b([Pp])iece(s?)\b/g, (_, p: string, s: string) => `${p}art${s}`);
