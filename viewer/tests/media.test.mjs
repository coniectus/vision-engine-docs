import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { clock, counted, following, mediaIn, mediaOf, mediaSettings, named, nameOf, nearest, peaksOf, smallWidth, visible } from "../src/media.ts";

const file = (name) => `https://prod.docsiteassets.roblox.com/assets/${name}`;

test("the ending tells what a file is", () => {
  const kinds = { "a.png": "picture", "a.JPG": "picture", "a/b.svg": "picture", "a.gif": "animation", "a.mp4": "video", "a.mov": "video", "a.mp3": "sound", "a.m4a": "sound" };
  for (const [name, kind] of Object.entries(kinds)) assert.equal(mediaOf(file(name)).kind, kind, name);
  for (const name of ["a.html", "a.js", "a", "a.png/"]) assert.equal(mediaOf(file(name)), undefined, name);
});

test("only the two known hosts are used", () => {
  for (const address of [
    "http://prod.docsiteassets.roblox.com/assets/a.png",
    "https://prod.docsiteassets.roblox.com.evil.test/assets/a.png",
    "https://prod.docsiteassets.roblox.com:8443/assets/a.png",
    "https://x@prod.docsiteassets.roblox.com/assets/a.png",
    "https://prod.docsiteassets.roblox.com/other/a.png",
    "https://prod.docsiteassets.roblox.com/assets/../a.png",
    "https://evil.test/a.png",
    "//prod.docsiteassets.roblox.com/assets/a.png",
    "data:image/png;base64,AAAA",
    "javascript:alert(1)",
    "https://www.youtube.com/embed/-HYByqvW2uc",
    "https://www.youtube-nocookie.com/embed/short",
    "https://www.youtube-nocookie.com/embed/-HYByqvW2uc/more",
    "https://www.youtube-nocookie.com/watch?v=-HYByqvW2uc",
  ])
    assert.equal(mediaOf(address), undefined, address);
});

test("a YouTube video plays from one address and opens from another", () => {
  const media = mediaOf("https://www.youtube-nocookie.com/embed/-HYByqvW2uc?autoplay=1&list=x");
  assert.equal(media.address, "https://www.youtube-nocookie.com/embed/-HYByqvW2uc?rel=0");
  assert.equal(media.page, "https://www.youtube.com/watch?v=-HYByqvW2uc");
});

test("media are counted once and never in code", () => {
  const list = mediaIn([`![A](${file("a.png")}) ![](${file("b.png")})\n\n\`\`\`\n![](${file("c.png")})\n\`\`\`\n\n![](${file("v.mp4")})`, `![](${file("a.png")})`]);
  assert.equal(counted(list), "2 pictures, 1 video");
  assert.deepEqual(list.map(nameOf), ["A", "Picture without description", "Video"]);
  assert.equal(counted([]), "");
});

test("nothing is shown until it is wanted, and YouTube has its own choice", () => {
  const off = mediaSettings();
  for (const kind of ["picture", "animation", "video", "sound", "youtube"]) assert.equal(visible(kind, off, false), false, kind);
  assert.equal(visible("video", off, true), true);
  assert.equal(visible("youtube", off, true), false);
  const on = mediaSettings({ show: true, videos: false });
  assert.deepEqual(["picture", "video", "youtube"].map((kind) => visible(kind, on, false)), [true, false, false]);
  assert.equal(visible("youtube", mediaSettings({ show: true, youtube: true }), false), true);
});

test("the small window takes the nearest corner", () => {
  const room = { left: 100, top: 50, width: 1000, height: 600 };
  assert.deepEqual([[150, 60], [1050, 60], [150, 640], [1050, 640]].map(([x, y]) => nearest(room, x, y)), ["tl", "tr", "bl", "br"]);
});

test("the window may load from these hosts and no other", () => {
  const { csp } = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8")).app.security;
  const rules = Object.fromEntries(csp.split(";").map((rule) => rule.trim().split(/\s+/)).map(([name, ...from]) => [name, from.filter((it) => it.startsWith("https:"))]));
  assert.deepEqual(rules["img-src"], ["https://prod.docsiteassets.roblox.com"]);
  assert.deepEqual(rules["media-src"], ["https://prod.docsiteassets.roblox.com"]);
  assert.deepEqual(rules["frame-src"], ["https://www.youtube-nocookie.com"]);
  for (const [name, from] of Object.entries(rules)) if (!["img-src", "media-src", "frame-src"].includes(name)) assert.deepEqual(from, [], name);
  const capability = JSON.parse(readFileSync(new URL("../src-tauri/capabilities/default.json", import.meta.url), "utf8"));
  assert.equal(capability.remote, undefined, "a page of another host reaches no command");
});

test("a picture without words of its own is named by the text after it, and says it once", () => {
  const text = `![](${file("a.png")} "caption")\n\nThe **red** \`Class.Part|parts\` move\n\n| Sound |\n|---|\n| ![](${file("b.mp3")} "caption")<br>With echo |\n\n\`\`\`\n![](${file("c.png")} "caption")\nas it is\n\`\`\``;
  assert.deepEqual(mediaIn([text]).map((m) => [m.kind, m.caption, m.beside]), [["picture", "The red parts move", true], ["sound", "With echo", true]]);
  assert.match(named(text), /!\[\]\([^)]*c\.png "caption"\)\nas it is/);
  assert.equal(named(named(text)), named(text));
});

test("the small window goes round and has room for its buttons", () => {
  const round = [];
  for (let at = "tl", i = 0; i < 4; i++) round.push((at = following(at)));
  assert.deepEqual(round, ["tr", "br", "bl", "tl"]);
  assert.equal(smallWidth("video", 1), 300);
  for (const scale of [1, 1.5, 2]) {
    assert.ok((smallWidth("youtube", scale) * 9) / 16 >= 200);
    assert.ok(smallWidth("video", scale) >= 24 + 4 * 32 * scale + 4 * 8 + 60 * scale);
  }
});

test("the shape of a sound is measured, and silence has none", () => {
  const samples = Float32Array.from({ length: 100 }, (_, i) => (i < 50 ? 0.1 : -0.4));
  assert.deepEqual(peaksOf([samples], 2).map((v) => Math.round(v * 100)), [25, 100]);
  assert.equal(peaksOf([new Float32Array(100)], 2), undefined);
  assert.equal(peaksOf([], 2), undefined);
  assert.deepEqual([0, 7.9, 65].map(clock), ["0:00", "0:07", "1:05"]);
});

test("words above or below their medium become its name", () => {
  const at = (n) => file(`${n}.mp3`);
  const names = (text) => mediaIn([text]).map((m) => m.caption);
  assert.deepEqual(names(`Text.\n\n*Without*\n\n![](${at("a")} "caption")\n\n*With \`Class.AudioEcho\`*\n\n![](${at("b")} "caption")\n\n### Next\n\nMore`), ["Without", "With AudioEcho"]);
  assert.deepEqual(names(`### Part\n\n![](${at("a")} "caption")\n\n*One*\n\n![](${at("b")} "caption")\n\n*Two*\n\nMore`), ["One", "Two"]);
  assert.deepEqual(names(`*Aside*\n\n![](${at("a")} "caption")\n\n*One*\n\n![](${at("b")} "caption")\n\n*Two*\n\nMore`), ["One", "Two"]);
  assert.deepEqual(names(`![](${at("a")} "caption")\n\n### Next`), [""]);
});
