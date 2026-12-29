import type { WebAction, WebField, WebItem } from "./api";

/** Example code for an address of the web API. It is only shown: this app never sends a request to one. */
type Value = string | number | boolean | unknown[] | Record<string, never>;

function valueOf(f: WebField): Value {
  if (f.choices?.length) return f.choices[0];
  if (f.type === "boolean") return true;
  if (f.type === "integer" || f.type === "number") return 1;
  if (f.type === "array") return [];
  if (f.type === "object") return {};
  return "...";
}
/** What has to be sent, or two fields as a start when nothing is said to be needed. */
function sent(a: WebAction): WebField[] {
  const needed = a.body.filter((f) => f.required);
  return needed.length ? needed : a.body.slice(0, 2);
}
const variables = (a: WebAction) => [...new Set([...a.address.matchAll(/\{(\w+)[^}]*\}/g)].map((m) => m[1]))];
/** Everything between the braces but the name of the value is for readers. */
const addressOf = (a: WebAction) => a.address.replace(/\{(\w+)[^}]*\}/g, "{$1}");
function questionOf(a: WebAction): string {
  const needed = a.query.filter((f) => f.required).map((f) => `${f.name}=${f.type === "array" && !f.choices?.length ? 1 : valueOf(f)}`);
  return needed.length ? `?${needed.join("&")}` : "";
}
const isName = (name: string) => /^[A-Za-z_]\w*$/.test(name) && !/^(and|break|do|else|elseif|end|false|for|function|if|in|local|nil|not|or|repeat|return|then|true|until|while)$/.test(name);
const quoted = (text: string) => JSON.stringify(text);

export function luauFor(a: WebAction): string {
  const names = variables(a);
  const fields = sent(a);
  const quote = names.length ? "`" : '"';
  const start = (name: string) => (/universe/i.test(name) ? "game.GameId" : /^place/i.test(name) ? "game.PlaceId" : '"..."');
  const literal = (v: Value) => (typeof v === "string" ? quoted(v) : typeof v === "object" ? "{}" : String(v));
  return [
    'local HttpService = game:GetService("HttpService")',
    ...names.map((name) => `local ${name} = ${start(name)}`),
    "",
    "local ok, answer = pcall(function()",
    "\treturn HttpService:RequestAsync({",
    `\t\tUrl = ${quote}https://${addressOf(a)}${questionOf(a)}${quote},`,
    `\t\tMethod = "${a.method}",`,
    "\t\tHeaders = {",
    '\t\t\t["x-api-key"] = HttpService:GetSecret("MyKey"),',
    ...(fields.length ? ['\t\t\t["Content-Type"] = "application/json",'] : []),
    "\t\t},",
    ...(fields.length ? ["\t\tBody = HttpService:JSONEncode({", ...fields.map((f) => `\t\t\t${isName(f.name) ? f.name : `[${quoted(f.name)}]`} = ${literal(valueOf(f))},`), "\t\t}),"] : []),
    "\t})",
    "end)",
    "",
    "if ok and answer.Success then",
    "\tprint(answer.Body)",
    "else",
    "\twarn(ok and answer.StatusCode or answer)",
    "end",
  ].join("\n");
}

export function curlFor(a: WebAction): string {
  const fields = sent(a);
  const body = JSON.stringify(Object.fromEntries(fields.map((f) => [f.name, valueOf(f)])));
  return [
    `curl -X ${a.method} "https://${addressOf(a)}${questionOf(a)}"`,
    ...(a.who === "open" ? [] : ['  -H "x-api-key: $MY_KEY"']),
    ...(fields.length ? ['  -H "Content-Type: application/json"', `  -d '${body}'`] : []),
  ].join(" \\\n");
}

export function pythonFor(a: WebAction): string {
  const literal = (v: Value) => (v === true ? "True" : Array.isArray(v) ? "[]" : typeof v === "object" ? "{}" : JSON.stringify(v));
  const fields = sent(a).map((f) => `${quoted(f.name)}: ${literal(valueOf(f))}`);
  return [
    ...(a.who === "open" ? [] : ["import os"]),
    "import requests",
    "",
    "answer = requests.request(",
    `    "${a.method}",`,
    `    "https://${addressOf(a)}${questionOf(a)}",`,
    ...(a.who === "open" ? [] : ['    headers={"x-api-key": os.environ["MY_KEY"]},']),
    ...(fields.length ? [`    json={${fields.join(", ")}},`] : []),
    ")",
    "print(answer.status_code, answer.text)",
  ].join("\n");
}

export const CODES = { luau: ["Luau", luauFor], curl: ["curl", curlFor], python: ["Python", pythonFor] } as const;
export type CodeName = keyof typeof CODES;
/** A program outside of games cannot use the secrets of a game. */
export const codesFor = (a: WebAction): CodeName[] => (a.who === "game" ? ["luau", "curl", "python"] : a.who === "key" || a.who === "open" ? ["curl", "python"] : []);

const ASKS = /\b(open ?cloud|(web|rest|http|cloud|roblox) apis?|endpoints?|api keys?|x-api-key|curl|webhooks?)\b|roblox\.com|\/v\d\b/gi;
const SMALL = new Set("a an the of to for in on with from by and or how do i can my get use using is what api".split(" "));
/** Whether a question is about the web API and not about the engine. */
export const asksForWeb = (q: string) => q.search(ASKS) >= 0;
/** Reads, then writes, then what deletes. */
const LATER: Record<string, number> = { GET: 0, POST: 3, PUT: 3, PATCH: 3, DELETE: 8 };
/** The addresses in the order of how well their title fits these words. */
export function rateWeb(items: WebItem[], words: string[]): WebItem[] {
  const rate = (it: WebItem) => {
    const title = it.title.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    const named = words.filter((w) => title.some((t) => t.startsWith(w))).length;
    return (it.deprecated ? 100 : 0) + LATER[it.method] - named * 12 + title.length / 2;
  };
  return items.map((it) => ({ it, rate: rate(it) })).sort((a, b) => a.rate - b.rate).map((r) => r.it);
}
/** The addresses that hold every word of a question: those a game can use first, old ones last. */
export function findWeb(items: WebItem[], q: string, limit: number): WebItem[] {
  const words = q.replace(/https?:\/\//gi, "").replace(/(?:[\w-]+\.)*roblox\.com/gi, " ").replace(ASKS, " ").toLowerCase().split(/[^a-z0-9]+/).filter((w) => w && !SMALL.has(w)).map((w) => (w.length > 4 ? w.replace(/(ing|es|s|e)$/, "") : w));
  if (!words.length) return [];
  const order = { game: 0, key: 1, open: 1, unsaid: 2, login: 3 };
  const rated = items.flatMap((it) => {
    const split = (text: string) => text.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase().split(/[^a-z0-9]+/);
    const [title, rest] = [split(it.title), split(`${it.group} ${it.address}`)];
    const joined = `${it.title} ${it.address}`.toLowerCase().replace(/[^a-z0-9]+/g, "");
    let named = 0;
    for (const w of words) {
      if (title.some((t) => t.startsWith(w))) named++;
      else if (!rest.some((t) => t.startsWith(w)) && !(w.length > 4 && joined.includes(w))) return [];
    }
    return [{ it, rate: (it.deprecated ? 100 : 0) + (it.method === "DELETE" && !/\b(delete|remove)/i.test(q) ? 8 : 0) + order[it.who] * 10 - named * 12 + title.length / 10 }];
  });
  return rated.sort((a, b) => a.rate - b.rate).slice(0, limit).map((r) => r.it);
}
