import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";
import { buildLookup, isolated } from "../src/language/dictionary.ts";
import { byRegion, isRough, matches, named, pickLanguage } from "../src/language/languages.ts";
import { fromLoose, fromMarkup, inFieldWords, toLoose, toMarkup } from "../src/language/wording.ts";
import { inline } from "../src/markdown.ts";

const folder = new URL("../src/language/strings/", import.meta.url);
const read = (name) => JSON.parse(readFileSync(new URL(name, folder), "utf8"));
const codes = readdirSync(folder).filter((f) => f.endsWith(".json") && !["catalog.json", "rough.json", "names.json"].includes(f)).map((f) => f.slice(0, -5));
const packs = JSON.parse(readFileSync(new URL("../../core/src/languages.json", import.meta.url), "utf8")).map((l) => l.code);
const script = (...args) => execFileSync(process.execPath, args, { cwd: new URL("..", import.meta.url), encoding: "utf8" });

test("names, code and terms stay whole while the words around them change", () => {
  const w = toMarkup(inline("Use `Part.Size` with TweenService, see **the guide**."));
  assert.match(w.markup, /X1/);
  assert.doesNotMatch(w.markup, /Part\.Size|TweenService/);
  const back = fromMarkup(w.markup.replace("Use", "Usa").replace("the guide", "la guía"), w);
  assert.equal(back.map((s) => s.text ?? s.spans.map((x) => x.text).join("")).join(""), "Usa Part.Size with TweenService, see la guía.");
});
test("an answer that lost a name, or has it twice, is refused", () => {
  const w = toMarkup(inline("Use TweenService here."));
  assert.equal(fromMarkup("Usa aquí.", w), null);
  assert.equal(fromMarkup("Usa X1 X1 aquí.", w), null);
  assert.ok(fromMarkup("Aquí usa X1.", w));
});
test("without marks a link finds its words again, and a lost name still refuses the answer", () => {
  const w = toLoose(inline("Gives `Class.Model|models` a body, see `Class.TweenService` or **the guide**."));
  assert.equal(w.markup, "Gives models a body, see TweenService or the guide.");
  const back = fromLoose("Gibt Modellen einen Körper, siehe TweenService oder die Anleitung.", w);
  assert.deepEqual(back.map((s) => s.t), ["text", "ref", "text"]);
  assert.equal(fromLoose("Gibt Modellen einen Körper, siehe den Dienst.", w), null);
});
test("a text without words is not sent", () => assert.equal(toMarkup(inline("`Part.Size`")).markup, ""));
test("a search for a piece finds a part", () => assert.equal(inFieldWords("how to move a piece"), "how to move a part"));

test("only the app's own texts change", () => {
  const say = buildLookup({ Search: "Buscar", "{0} classes": "{0} clases", classes: "clases", "Get {0}": "Obtener {0}" });
  assert.equal(say("Search"), "Buscar");
  assert.equal(say(" Search "), " Buscar ");
  assert.equal(say("983 classes"), "983 clases");
  assert.equal(say("TweenService"), null);
});
test("a path stays whole in a text from right to left", () => {
  assert.equal(isolated("أضف إلى .vscode/settings.json:"), "أضف إلى \u2066.vscode/settings.json\u2069:");
  assert.equal(isolated("النسخة 12"), "النسخة 12");
});
test("the language of Windows is found, and English is the fallback", () => {
  assert.equal(pickLanguage(["pt-BR", "en"], codes), "pt");
  assert.equal(pickLanguage(["zh-TW"], codes), "zh-Hant");
  assert.equal(pickLanguage(["zh-CN"], codes), "zh-Hans");
  assert.equal(pickLanguage(["fil-PH"], codes), "tl");
  assert.equal(pickLanguage(["en-GB", "es"], codes), "en");
  assert.equal(pickLanguage(["xx"], codes), "en");
});
test("every language has a name and stands in one region", () => {
  const all = ["en", ...codes].map(named);
  assert.deepEqual(all.filter((it) => it.english === it.code).map((it) => it.code), []);
  const placed = byRegion(all).flatMap((r) => r.list.map((it) => it.code));
  assert.deepEqual([...placed].sort(), all.map((it) => it.code).sort());
});
test("a language is found by either name and without accents", () => {
  for (const q of ["espanol", "Spanish", "es"]) assert.ok(matches(named("es"), q), q);
});
test("a language with pages has menus, and only a language without pages is rough", () => {
  assert.deepEqual(packs.filter((c) => !codes.includes(c)), []);
  assert.deepEqual(packs.filter(isRough), []);
  assert.deepEqual(read("rough.json").filter((c) => !codes.includes(c)), []);
});
test("no translation lost a name, a hole or a full stop", () => assert.match(script("scripts/check-text.mjs"), / 0 problems/));
test("the list of texts is the one the views use", () => assert.doesNotThrow(() => script("scripts/extract-text.mjs", "--check")));
