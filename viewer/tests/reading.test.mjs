import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { HIDDEN, hideKeys, numbersIn, pieces, readCode, showKeys, tidy } from "../src/reading.ts";

/** A picture with blocks as letters: every letter is 8 wide, every line 20 high. */
function drawn(lines, { paper = [30, 30, 30], ink = [220, 220, 220] } = {}) {
  const width = 8 * 40, height = 20 * lines.length + 10;
  const data = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) data.set([...paper, 255], i * 4);
  lines.forEach((line, row) => [...line].forEach((c, at) => {
    if (c === " ") return;
    for (let y = 0; y < 12; y++) for (let x = 1; x < 7; x++) data.set([...ink, 255], ((row * 20 + 6 + y) * width + at * 8 + x) * 4);
  }));
  return { data, width, height };
}
/** Answers with the words where they were drawn, so only the work around the reader is tested. */
const reader = (lines) => (picture, what) => {
  assert.equal(what, "page", "nothing is left over to read again");
  // The page is enlarged, with room around it.
  const high = 12, zoom = 26 / high, edge = Math.round(high * zoom * 0.5);
  assert.equal(picture.data.length, picture.width * picture.height * 4);
  return lines.flatMap((line, row) => [...line.matchAll(/\S+/g)].map((m) => ({ text: m[0], x: (m.index * 8 + 1) * zoom + edge, y: (row * 20 + 6) * zoom + edge, width: (m[0].length * 8 - 2) * zoom, height: high * zoom })));
};

test("spaces and empty lines of a picture come back", () => {
  const code = ["local part = script", "", "if part then", "    part.Name = x", "end"];
  assert.equal(readCode(drawn(code), reader(code)), code.join("\n"));
  const light = { paper: [255, 255, 255], ink: [40, 40, 40] };
  assert.equal(readCode(drawn(code, light), reader(code)), code.join("\n"));
});
test("a picture without text gives nothing", () => assert.equal(readCode(drawn(["", ""]), () => assert.fail("nothing to read")), ""));
test("what cannot be read is marked and never left out", () => {
  const code = ["local a = b", "local c = d", "print x"];
  const page = reader(code);
  const deaf = (p, what) => (what === "page" ? page(p, what).filter((w) => w.text !== "b") : []);
  assert.equal(readCode(drawn(code), deaf).split("\n")[0], "local a = ?");
});
test("a low dash stays in its line", () => {
  const code = ["local a = b", "print a", "if c then"];
  const picture = drawn(code);
  // Two rows of dots, with a gap above them.
  for (let y = 20; y < 22; y++) for (let x = 49; x < 55; x++) picture.data.set([220, 220, 220, 255], (y * picture.width + x) * 4);
  const lines = readCode(picture, (p, what) => (what === "page" ? reader(code)(p, what) : [])).split("\n");
  assert.equal(lines.length, 3);
});
test("only what cannot be right is changed", () => {
  assert.equal(tidy('print(“hi”)'), 'print("hi")');
  assert.equal(tidy('f(""on", ""off")'), 'f("on", "off")');
  assert.equal(tidy('a = "" .. b'), 'a = "" .. b');
  assert.equal(tidy("if a ~= b then x = ~{y}~"), "if a ~= b then x = `{y}`");
  assert.equal(tidy("x = @"), "x = 0");
  assert.equal(tidy("part : Destroy()"), "part:Destroy()");
  assert.equal(tidy('local mail = "a@b"'), 'local mail = "a@b"');
});
test("numbers and unread places are pointed out", () => {
  assert.deepEqual(numbersIn("a1 = 0x1F + 2.5 - v3").map((n) => n.length), [4, 3]);
  const text = "wait(5) ? x -- ok?";
  assert.equal(pieces(text).map((p) => p.text).join(""), text);
  assert.deepEqual(pieces(text).filter((p) => p.look).map((p) => [p.text, p.look]), [["5", "number"], ["?", "unread"]]);
});
test("keys are hidden until they are asked for", () => {
  const long = "Ab3".repeat(14);
  for (const line of [`local cookie = "_|${"WARNING"}:-DO-NOT-SHARE-THIS.--x|_${long}"`, `Authorization: ${long}`, 'api_key = "abc123"', "local password = 'hunter22'", `https://discord.com/api/webhooks/123/${long}`]) {
    const safe = hideKeys(line);
    assert.ok(safe.keys.length, line);
    assert.ok(safe.text.includes(HIDDEN) && !safe.keys.some((k) => safe.text.includes(k)), safe.text);
    assert.equal(showKeys(safe.text, safe.keys), line);
  }
  for (const line of ['game:GetService("ReplicatedStorage")', 'id = "rbxassetid://12345678901234567890123456789012345"', "local token = nil", "----------------------------------------", "part.CFrame = CFrame.new(1, 2, 3)", "HumanoidRootPartPositionChangedConnectionHandler()"]) assert.deepEqual(hideKeys(line).keys, [], line);
});
test("reading needs no address outside the app", () => {
  for (const file of ["reading.ts", "reading.worker.ts", "screen.ts", "FromPicture.tsx"]) assert.doesNotMatch(readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8"), /https?:|localStorage|sessionStorage|indexedDB/, file);
});
