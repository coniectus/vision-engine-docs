// Checks the translations of the app's own texts: node scripts/check-text.mjs [codes...]
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

const folder = fileURLToPath(new URL("../src/language/strings/", import.meta.url));
const read = (name) => JSON.parse(readFileSync(folder + name, "utf8"));
const catalog = read("catalog.json");
const known = new Set(catalog);
const codes = process.argv.slice(2);
const files = codes.length ? codes.map((c) => `${c}.json`) : readdirSync(folder).filter((f) => /^[a-z]{2,3}(-\w+)?\.json$/.test(f));
/** What has to be the same in every language. */
const fixed = (text) => (text.match(/\{\d\}|create\.roblox\.com|\w+\.(?:md|json|d\.luau)\b|\.vscode\/\S+\.json|pkg\/published|Ctrl\+V|VS Code|YouTube|TypeScript|Markdown|Node\b|Luau/g) ?? []).sort().join(" ");
let bad = 0;
for (const file of files) {
  const texts = read(file);
  const say = (what, list) => list.length && (bad += list.length, console.log(`${file}: ${what} (${list.length})\n  ${list.slice(0, 6).join("\n  ")}`));
  say("unknown text", Object.keys(texts).filter((k) => !known.has(k)));
  if (codes.length) say("missing", catalog.filter((k) => !texts[k]));
  say("lost or changed a hole or a name", Object.entries(texts).filter(([k, v]) => fixed(k) !== fixed(v)).map(([k, v]) => `${k} => ${v}`));
  say("empty, broken or with a dash as a pause", Object.entries(texts).filter(([, v]) => !v.trim() || /\uFFFD|[\u200b-\u200d\u202a-\u202e]|\s[–—]\s/.test(v)).map(([k, v]) => `${k} => ${v}`));
  // Thai sentences end without a sign.
  if (!file.startsWith("th.")) say("no full stop as in English", Object.entries(texts).filter(([k, v]) => /[^.]\.$/.test(k) && !/[.。।۔։။។።᙮।!?…]$|[\u0E00-\u0E7F\u0E80-\u0EFF]$/.test(v)).map(([k, v]) => `${k} => ${v}`));
}
console.log(`${files.length} languages, ${catalog.length} texts, ${bad} problems`);
process.exit(bad ? 1 : 0);
