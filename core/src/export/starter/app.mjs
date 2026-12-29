// Runs on this computer only. The key stays in this process and never reaches the page.
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { randomBytes, timingSafeEqual } from "node:crypto";

const env = `${import.meta.dirname}/.env`;
if (existsSync(env)) process.loadEnvFile(env);
const key = process.env.ROBLOX_KEY ?? "", game = process.env.UNIVERSE_ID ?? "";
const base = new URL(process.env.ROBLOX_BASE ?? "https://apis.roblox.com");
if (!key || !/^\d+$/.test(game)) { console.error(existsSync(env) ? "Fill in ROBLOX_KEY and UNIVERSE_ID in the .env file. UNIVERSE_ID is a number." : "There is no .env file yet. Copy .env.example to .env and fill it in. README.md says how."); process.exit(1); }
if (base.origin !== "https://apis.roblox.com" && base.hostname !== "127.0.0.1") { console.error("The key is only ever sent to Roblox."); process.exit(1); }

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const blocks = JSON.parse(read("blocks.json")), page = read("page.html"), pass = randomBytes(24).toString("base64url");
const patience = Number(process.env.PATIENCE_MS) || 15000;
const used = new Map();
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
class Wrong extends Error {}

function value(f, given) {
  const text = String(given ?? "").trim();
  if (f.type === "yes") return given === true;
  if (!text) { if (f.optional) return undefined; throw new Wrong(`${f.label} is empty.`); }
  if (f.type === "id") { if (!/^[1-9]\d{0,18}$/.test(text)) throw new Wrong(`${f.label} is a number, without letters.`); return text; }
  if (f.type === "number" || f.type === "hours") {
    const n = Number(text);
    if (!Number.isFinite(n) || n <= 0 || n < (f.low ?? 0) || n > (f.high ?? 1e6)) throw new Wrong(`${f.label} has to be ${f.low ? `from ${f.low} to ${f.high}` : "more than 0"}.`);
    return f.type === "hours" ? `${Math.round(n * 3600)}s` : Math.round(n);
  }
  if (f.most && text.length > f.most) throw new Wrong(`${f.label} is longer than ${f.most} characters.`);
  return text;
}
function put(into, name, v) {
  const parts = name.split("."), last = parts.pop();
  for (const p of parts) into = into[p] ??= {};
  into[last] = v;
}
function request(b, values) {
  const path = { universeId: game, universe_id: game }, body = {};
  for (const [name, v] of Object.entries(b.fixed ?? {})) put(body, name, v);
  for (const f of b.fields) {
    const v = value(f, values[f.name]);
    if (v === undefined) continue;
    if (f.in === "path") path[f.name] = v; else put(body, f.name, v);
  }
  const url = new URL(b.path.replace(/\{(\w+)\}/g, (_, n) => {
    // A name of dots would change the address instead of naming an entry.
    if (/^\.+$/.test(path[n])) throw new Wrong("This name cannot be used.");
    return encodeURIComponent(path[n]);
  }), base);
  for (const [k, v] of Object.entries(b.query ?? {})) url.searchParams.set(k, v);
  return { url, method: b.method, body: b.method === "GET" ? undefined : JSON.stringify(body) };
}
/** Stays under the limit that Roblox names for this action. */
function allowed(b) {
  if (!b.limit) return;
  const now = Date.now(), times = (used.get(b.id) ?? []).filter((t) => now - t < b.limit.every);
  if (times.length >= b.limit.most) throw new Wrong("That was a lot at once. Try again in a minute.");
  used.set(b.id, [...times, now]);
}
const SAID = { 400: "Roblox did not accept these values.", 401: "The key is wrong or no longer valid.", 403: "The key has no permission for this.", 404: "Roblox did not find it.", 409: "Something else changed it at the same time.", 429: "Roblox asks for a pause. Try again in a minute." };
async function act(b, values) {
  const r = request(b, values);
  for (let turn = 0; ; turn++) {
    allowed(b);
    const answer = await fetch(r.url, { method: r.method, body: r.body, redirect: "error", signal: AbortSignal.timeout(patience), headers: { "x-api-key": key, ...(r.body ? { "content-type": "application/json" } : {}) } });
    const text = (await answer.text()).slice(0, 4_000_000).replaceAll(key, "(key)");
    // Only reading is tried again. Repeating a change could do it twice.
    if (r.method === "GET" && turn === 0 && (answer.status === 429 || answer.status >= 500)) { await wait(Math.min(10, Number(answer.headers.get("retry-after")) || 1) * 1000); continue; }
    if (answer.status >= 500 && r.method !== "GET") throw new Error("no clear answer");
    if (!answer.ok) throw new Wrong(SAID[answer.status] ?? `Roblox answered with ${answer.status}.`);
    try { return JSON.parse(text || "{}"); } catch { return { text }; }
  }
}
const same = (a) => { const x = Buffer.from(String(a ?? "")), y = Buffer.from(pass); return x.length === y.length && timingSafeEqual(x, y); };
const server = createServer(async (q, a) => {
  const send = (code, type, text) => a.writeHead(code, { "content-type": `${type}; charset=utf-8`, "cache-control": "no-store", "x-content-type-options": "nosniff", "referrer-policy": "no-referrer", "x-frame-options": "DENY", "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'" }).end(text);
  const json = (code, v) => send(code, "application/json", JSON.stringify(v));
  // A web page could point its own name at this computer, so the name in the request counts.
  if (q.headers.host !== `127.0.0.1:${server.address().port}`) return json(403, { wrong: "Not from here." });
  if (q.method === "GET" && q.url === "/") return send(200, "text/html", page);
  if (!same(q.headers["x-pass"])) return json(403, { wrong: "Open the address that the app printed." });
  if (q.method === "GET" && q.url === "/blocks") return json(200, blocks.map(({ id, title, about, button, ask, fields, show }) => ({ id, title, about, button, ask, fields, show })));
  if (q.method !== "POST" || q.url !== "/act") return json(404, { wrong: "Nothing here." });
  let changing = false;
  try {
    let text = "";
    for await (const part of q) if ((text += part).length > 100_000) throw new Wrong("That is too long.");
    const { id, values, sure } = JSON.parse(text), b = blocks.find((x) => x.id === id);
    if (!b) throw new Wrong("This app does not do that.");
    if (b.method !== "GET" && sure !== true) throw new Wrong("Please confirm it first.");
    changing = b.method !== "GET";
    json(200, { back: await act(b, values ?? {}) });
  } catch (e) {
    if (e instanceof Wrong) return json(400, { wrong: e.message });
    if (e instanceof SyntaxError) return json(400, { wrong: "That could not be read." });
    // A change without an answer may have happened. Only a refused connection proves that it did not.
    if (changing && e.cause?.code !== "ECONNREFUSED" && e.cause?.code !== "ENOTFOUND") return json(502, { wrong: "No clear answer came. It may have happened or not. Look before you do it again." });
    json(502, { wrong: "Roblox could not be reached." });
  }
});
server.listen(Number(process.env.PORT ?? 0), "127.0.0.1", () => console.log(`http://127.0.0.1:${server.address().port}/#${pass}`));
