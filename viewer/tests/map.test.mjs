import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const dots = JSON.parse(read("../src/map.json"));
const regions = JSON.parse(/const REGIONS = (\[[^\]]*\])/.exec(read("../src/EngineMap.tsx"))[1]);

test("every class stands on the map once, in a region that has a name and a color", () => {
  assert.equal(new Set(dots.map(([id]) => id)).size, dots.length);
  assert.ok(dots.length > 500);
  const css = read("../src/index.css");
  regions.forEach((name, i) => {
    assert.ok(dots.some((d) => d[3] === i), name);
    assert.equal(css.match(new RegExp(`--region-${i + 1}: `, "g")).length, 2, name);
  });
  assert.ok(dots.every((d) => regions[d[3]]));
});

test("neighbors are other classes on the map, and no two dots cover each other", () => {
  dots.forEach(([id, x, y, , size, , near], i) => {
    assert.ok(near.length <= 8 && near.every((j) => dots[j] && j !== i), id);
    for (const [other, ox, oy, , its] of dots.slice(i + 1)) assert.ok(Math.hypot(x - ox, y - oy) > (size + its) * 0.82, `${id} covers ${other}`);
  });
});
