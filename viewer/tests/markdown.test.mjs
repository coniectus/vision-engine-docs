import test from "node:test";
import assert from "node:assert/strict";
import { parse, plain, inline, docRef, pageRef } from "../src/markdown.ts";

test("references name an entry", () => {
  assert.deepEqual(docRef("Class.BasePart:ApplyImpulse()"), { kind: "class", name: "BasePart", member: "ApplyImpulse" });
  assert.deepEqual(docRef("Datatype.CFrame"), { kind: "datatype", name: "CFrame" });
  assert.equal(docRef("HumanoidRootPart"), undefined);
});

test("rows show words, not markup", () => {
  assert.equal(plain("Creates `Class.Tween|Tweens` for **any** [part](../parts/index.md)&nbsp;here"), "Creates Tweens for any part here");
});

test("links may hold a reference", () => {
  const [link] = inline("[`Class.Part`](https://x.test/a_(b))");
  assert.equal(link.href, "https://x.test/a_(b)");
  assert.equal(link.spans[0].t, "ref");
});

test("lists nest and hold code", () => {
  const { blocks } = parse("Do this:\n\n1. First\n   more words\n\n   ```lua\n   local a = 1\n     b()\n   ```\n2. Second\n   - inner\n   - other\n\nAfter");
  assert.deepEqual(blocks.map((b) => b.t), ["p", "list", "p"]);
  const [first, second] = blocks[1].items;
  assert.deepEqual(first.map((b) => b.t), ["p", "code"]);
  assert.equal(first[1].code, "local a = 1\n  b()");
  assert.equal(second[1].items.length, 2);
});

const seen = (text) => {
  const words = [];
  const spans = (list) => list.forEach((s) => (s.spans ? spans(s.spans) : words.push(s.t === "ref" ? s.label : s.text)));
  const blocks = (list) => list.forEach((b) => (b.text !== undefined ? spans(inline(b.text)) : b.items ? b.items.forEach(blocks) : b.blocks ? blocks(b.blocks) : b.rows ? [b.head, ...b.rows].flat().forEach((c) => spans(inline(c))) : undefined));
  blocks(parse(text).blocks);
  return words.join("").trim();
};

test("notes, tables and pictures", () => {
  const { blocks } = parse("![x](a.png)\n\n> [!WARNING]\n> Use `Array<string>` here.\n>\n> - one\n\n| A | B |\n| --- | --- |\n| `Class.Part\\|part` | one<br>two \\| three |\n\n> Said");
  assert.deepEqual(blocks.map((b) => b.t), ["note", "table", "note"]);
  assert.equal(blocks[0].tone, "warning");
  assert.deepEqual(blocks[0].blocks.map((b) => b.t), ["p", "list"]);
  assert.deepEqual(blocks[1], { t: "table", head: ["A", "B"], rows: [["`Class.Part|part`", "one<br>two | three"]] });
  assert.equal(inline(blocks[1].rows[0][0])[0].label, "part");
  assert.deepEqual(inline(blocks[1].rows[0][1]), [{ t: "text", text: "one\ntwo | three" }]);
  assert.equal(blocks[2].tone, "quote");
});

test("what the cleaner misses does not reach the screen", () => {
  const leaks = {
    "<Grid container spacing={2}>Text</Grid>": "Text",
    '<a href="x" title="a > b">Text</a>': "Text",
    "Text <Broken attr": "Text  attr",
    "{/* note */}Text<!-- note -->": "Text",
    "Fish &amp; chips &#8212; &nbsp;now": "Fish & chips \u2014  now",
    "&lt;Frame&gt;": "<Frame>",
    "**Text": "Text",
    "Text**": "Text",
    "****Text****": "Text",
    "***Text***": "Text",
    "*Text": "Text",
    "`Text": "Text",
    "[Text][ref]": "Text",
    "[Text](https://x.test 'title')": "Text",
    "\\*Text\\*": "*Text*",
    "### Text ###": "Text",
    "<b>**Text**</b>": "Text",
    "|  |\n|  |\n\nText": "Text",
  };
  for (const [source, text] of Object.entries(leaks)) assert.equal(seen(source), text, source);
});

test("media stand at their place in the text", () => {
  const at = "https://prod.docsiteassets.roblox.com/assets/a.png";
  const [before, picture, after] = inline(`See ![**Likely** spenders](${at}) here`);
  assert.deepEqual([before.text, picture.t, picture.media.address, picture.media.caption, after.text], ["See ", "media", at, "Likely spenders", " here"]);
  assert.equal(inline(`![](${at})`)[0].media.caption, "");
  assert.equal(plain(`See ![x](${at}) here`), "See here");
  assert.deepEqual(parse(`![](${at})`).blocks.map((b) => b.t), ["p"]);
  assert.deepEqual(inline("![x](https://prod.docsiteassets.roblox.com.evil.test/assets/a.png)"), []);
});

test("signs that are no markup stay", () => {
  for (const text of ["2 * 3 * 4", "a*b", "a < b and c > d", "snake_case_name", "__index and __newindex", "list[1]", "AT&T; R&D", "x <3", "C:\\Users", "{ a = 1 }"]) assert.equal(seen(text), text);
});

test("markup inside code stays code", () => {
  const { blocks } = parse("```tsx\n<img src='a'/>\n# no heading\n```");
  assert.deepEqual(blocks, [{ t: "code", language: "tsx", code: "<img src='a'/>\n# no heading" }]);
});

test("a megabyte of anything is read in under a second", () => {
  const parts = ["`", "``` ", "` `` ", "**", "*a ", "**a ", "_a ", "__a ", "[", "[a](", "[a](b", "![", "<", "<a ", '<a "', "<a>", "<!--", "{/*", "&", "&a", "\\", "|", "| a |\n| - |\n", "- ", "- a\n", "> ", ">", "# ", "#", "```\n", "~~~\na\n", "\n", " ", "\t- ", "a\n", "(", "[a](((", "1. ", "- - ", "***", "<table><tr><td>", "\u0001"];
  const deep = Array.from({ length: 1400 }, (_, i) => `${" ".repeat(i)}- a`).join("\n");
  for (const text of [...parts.map((part) => part.repeat(Math.ceil(1e6 / part.length))), deep]) {
    const start = performance.now();
    for (const block of parse(text).blocks) if (block.text) inline(block.text);
    inline(text);
    const ms = performance.now() - start;
    assert.ok(ms < 1000, `${JSON.stringify(text.slice(0, 12))} took ${Math.round(ms)} ms`);
  }
});

test("a labelled name in a release note is a link", () => {
  assert.deepEqual(inline("`TeleportOptions.ForcePublicServer|ForcePublicServer`"), [{ t: "ref", ref: { kind: "class", name: "TeleportOptions", member: "ForcePublicServer" }, label: "ForcePublicServer" }]);
  assert.deepEqual(inline("`string | number`"), [{ t: "code", text: "string | number" }]);
});

test("documentation addresses name entries and guides", () => {
  assert.deepEqual(pageRef("https://create.roblox.com/docs/workspace/raycasting#filters"), { kind: "guide", name: "workspace/raycasting" });
  assert.deepEqual(pageRef("https://create.roblox.com/docs/reference/engine/classes/BasePart#Anchored"), { kind: "class", name: "BasePart", member: "Anchored" });
  assert.equal(pageRef("https://create.roblox.com/docs/cloud/reference/Universe"), undefined);
  assert.equal(pageRef("https://example.com/docs/workspace"), undefined);
});

test("a row of names under a row of media names them", () => {
  const rows = (text) => parse(text).blocks[0].rows;
  const a = "https://prod.docsiteassets.roblox.com/assets/a.mp3";
  const head = "|  |  |\n| --- | --- |\n";
  assert.deepEqual(rows(`${head}| ![](${a}) | ![](${a}) |\n| Dry | With $& echo |`), [[`![Dry](${a})`, `![With $& echo](${a})`]]);
  for (const below of ["| Dry | [Echo](x) |", "| Dry |  |", `| Dry | ![](${a}) |`]) assert.equal(rows(`${head}| ![](${a}) | ![](${a}) |\n${below}`).length, 2);
  assert.equal(rows(`${head}| Before | ![](${a}) |\n| Dry | Echo |`).length, 2);
});
