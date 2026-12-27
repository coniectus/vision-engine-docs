import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const parts = readdirSync(new URL("../gizmos", import.meta.url)).map((name) => [name, JSON.parse(read(`gizmos/${name}`))]);

test("each file describes the one part it is named after", () => {
  for (const [file, part] of parts) assert.equal(`${part.id.slice(4)}.json`, file);
});

test("the interface and the descriptions name the same parts", () => {
  const source = readdirSync(new URL("../src", import.meta.url)).filter((name) => name.endsWith(".tsx")).map((name) => read(`src/${name}`)).join("\n");
  const used = (start) => new Set(source.match(new RegExp(`\\b${start}-[a-z-]+`, "g")));
  assert.deepEqual([...used("gzm")].sort(), parts.map(([, part]) => part.id).sort());
  assert.deepEqual([...used("cmp")].sort(), [...new Set(parts.flatMap(([, part]) => part.components.map((c) => c.id)))].sort());
});
