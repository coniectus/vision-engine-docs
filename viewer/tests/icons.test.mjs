import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { families, wearers } from "../src/icons/classIcons.ts";
import { drawings, glyphs, shapes } from "../src/icons/phosphor.ts";
import { lookOf, shapeOf } from "../src/icons/pick.ts";

const here = (path) => new URL(path, import.meta.url);
/** Every class of engine 0.751 with its parent, and 1 for a service. */
const classes = JSON.parse(readFileSync(here("classes.json"), "utf8"));
const css = readFileSync(here("../src/index.css"), "utf8");
function lookOfClass(name) {
  const chain = [name];
  while (classes[chain.at(-1)]?.[0]) chain.push(classes[chain.at(-1)][0]);
  return lookOf("class", name, { chain, tags: classes[name][1] ? ["Service"] : [] });
}

test("every class has an icon and few are left with the general object", () => {
  const count = {};
  for (const name of Object.keys(classes)) {
    const look = lookOfClass(name);
    assert.ok(shapeOf(look)?.join(""), `${name}: ${look}`);
    (count[look.split(" ")[0]] ??= []).push(name);
  }
  if (process.env.SHOW) for (const [shape, names] of Object.entries(count).sort((a, b) => b[1].length - a[1].length).slice(0, 25)) console.log(shape, names.length, names.join(" ").slice(0, 900));
  assert.ok(count.object.length < Object.keys(classes).length / 4, `${count.object.length} general objects`);
});

test("a class without a drawing looks like what it inherits from", () => {
  assert.equal(lookOf("class", "NewPart2", { chain: ["NewPart2", "Part", "BasePart"] }), "part blue");
  assert.equal(lookOf("class", "Something", { chain: ["Something", "PointLight", "Light", "Instance"] }), "bulb yellow");
  assert.equal(lookOf("class", "Odd", { chain: ["Odd", "Instance"], tags: ["Service"] }), "service grey");
  assert.equal(lookOf("class", "Odd", { chain: ["Odd", "Instance"] }), "object grey");
});

test("neighbours in a list differ in shape", () => {
  const near = ["Part", "MeshPart", "Model", "PointLight", "Sound", "Script", "Frame", "TextLabel", "RemoteEvent", "WeldConstraint", "Humanoid", "TweenService"].map((name) => shapeOf(lookOfClass(name)).join());
  assert.equal(new Set(near).size, near.length);
  const kinds = ["property", "method", "event", "callback", "constructor", "constant", "enumItem"].map((kind) => shapeOf(lookOf(kind)).join());
  assert.equal(new Set(kinds).size, kinds.length);
});

test("no drawing is empty and every look can be drawn", () => {
  for (const [name, [outline, area]] of Object.entries({ ...shapes, ...drawings, ...glyphs })) {
    assert.match(outline, /^M[-\d.]/, name);
    assert.doesNotMatch(outline + (area ?? ""), /NaN|undefined/, name);
  }
  assert.deepEqual(Object.keys(drawings).filter((name) => shapes[name]), []);
  const source = readFileSync(here("../src/icons/pick.ts"), "utf8");
  const looks = [...Object.keys(wearers), ...Array.from(source.matchAll(/"([\w-]+ [a-z]+)"/g), (m) => m[1])];
  for (const look of looks) {
    assert.ok(shapeOf(look), look);
    assert.ok(css.includes(`.hue-${look.split(" ")[1]} {`), `${look} has no colour`);
  }
});

test("family colours stand out from the page in both themes", () => {
  const light = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  for (const [at, theme] of ["dark", "light"].entries()) {
    const tokens = css.slice(css.indexOf(`[data-theme="${theme}"] {`)).split("}")[0];
    for (const ground of ["bg-canvas", "bg-surface", "bg-elevated", "bg-hover", "bg-active", "accent-muted"]) {
      const back = new RegExp(`--${ground}:\\s*(#[\\da-f]{6})`, "i").exec(tokens)[1];
      for (const [name, tones] of Object.entries(families)) {
        const [high, low] = [light(tones[at]), light(back)].sort((a, b) => b - a);
        assert.ok((high + 0.05) / (low + 0.05) >= 3, `${theme} ${name} on ${ground}: ${((high + 0.05) / (low + 0.05)).toFixed(2)}`);
      }
    }
  }
});

test("two classes never share a picture by accident", () => {
  assert.equal(new Set(Object.values(shapes).map((drawing) => drawing.join())).size, Object.keys(shapes).length);
});

/** The folder of the drawings, for computers that have it. */
const source = process.env.CLASS_ICONS_SOURCE;
test("the class icons are what their source gives", { skip: !source && "CLASS_ICONS_SOURCE is not set" }, () => {
  execFileSync(process.execPath, [fileURLToPath(here("../../tools/import-class-icons.cjs")), source, "--check"], { windowsHide: true });
});

test("every export format has a picture", () => {
  const line = readFileSync(new URL("../src/Export.tsx", import.meta.url), "utf8").match(/const FORMATS[^\n]*/)[0];
  const looks = [...line.matchAll(/: "([\w-]+ \w+)"/g)].map((m) => m[1]);
  assert.ok(looks.length >= 5);
  for (const look of looks) assert.ok(shapeOf(look), look);
});
