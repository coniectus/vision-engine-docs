import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const css = readFileSync(new URL("../src/index.css", import.meta.url), "utf8");
const themes = Object.fromEntries(["dark", "light"].map((name) => {
  const body = css.slice(css.indexOf(`[data-theme="${name}"] {`)).split("}")[0];
  return [name, Object.fromEntries(Array.from(body.matchAll(/--([\w-]+):\s*(#[\da-f]{6})/gi), (m) => [m[1], m[2]]))];
}));
const light = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a, b) => {
  const [high, low] = [light(a), light(b)].sort((x, y) => y - x);
  return (high + 0.05) / (low + 0.05);
};

for (const [name, tokens] of Object.entries(themes)) {
  test(`${name} theme text is readable`, () => {
    const weak = [];
    const need = (text, ground, least = 4.5) => {
      assert.ok(tokens[text] && tokens[ground], `${text} or ${ground} is missing`);
      const value = contrast(tokens[text], tokens[ground]);
      if (value < least) weak.push(`${text} on ${ground}: ${value.toFixed(2)}`);
    };
    for (const text of ["text-primary", "text-secondary", "text-muted", "accent"]) for (const ground of ["bg-canvas", "bg-surface", "bg-elevated", "bg-input", "bg-hover"]) need(text, ground);
    for (const text of Object.keys(tokens).filter((t) => t.startsWith("syn-"))) for (const ground of ["bg-canvas", "bg-surface", "bg-input"]) need(text, ground);
    need("accent", "accent-muted");
    need("on-accent", "accent");
    need("on-danger", "danger");
    need("focus-ring", "bg-canvas", 3);
    for (const ground of ["bg-surface", "bg-elevated"]) need("track", ground, 3);
    for (const sign of ["mark-1", "mark-2"]) need(sign, "bg-elevated", 3);
    assert.deepEqual(weak, []);
  });
}
