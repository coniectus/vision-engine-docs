import test from "node:test";
import assert from "node:assert/strict";
import * as L from "../src/logic.ts";

const access = (read, write = read) => ({ read, write });
const member = (over = {}) => ({
  name: "Anchored", kind: "property", from: "BasePart", signature: "bool", params: [], returns: [], summary: "", description: "",
  access: access("everyone"), yields: false, tags: [], deprecated: null, samples: [], ...over,
});

test("a mark names only what a person cannot do", () => {
  assert.equal(L.lockOf(member()), null);
  assert.equal(L.lockOf(member({ access: access("everyone", "none") })).label, "Read only");
  assert.equal(L.lockOf(member({ access: access("plugin") })).label, "Plugins only");
  assert.equal(L.lockOf(member({ access: access("roblox") })).label, "Roblox only");
  assert.equal(L.lockOf(member({ access: access("everyone", "plugin") })).label, "Only plugins can change it");
  assert.equal(L.lockOf(member({ kind: "method", access: access("everyone", "none") })), null);
});

test("code copies as a script would write it", () => {
  const part = { kind: "class", name: "Part", tags: [] };
  assert.equal(L.snippet(part, member()), "part.Anchored");
  assert.equal(L.snippet(part, member({ name: "Touched", kind: "event", params: [{ name: "otherPart" }] })), "part.Touched:Connect(function(otherPart)\n\t\nend)");
  const tween = { kind: "class", name: "TweenService", tags: ["Service"] };
  assert.equal(L.snippet(tween, member({ name: "Create", kind: "method", params: [{ name: "instance" }, { name: "info" }] })),
    'local tweenService = game:GetService("TweenService")\ntweenService:Create(instance, info)');
  assert.equal(L.snippet({ kind: "datatype", name: "Vector3", tags: [] }, member({ name: "new", kind: "constructor", params: [{ name: "x" }] })), "Vector3.new(x)");
  assert.equal(L.snippet({ kind: "datatype", name: "CFrame", tags: [] }, member({ name: "Inverse", kind: "method" })), "cFrame:Inverse()");
  assert.equal(L.snippet({ kind: "library", name: "math", tags: [] }, member({ name: "clamp", kind: "function", params: [{ name: "x" }] })), "math.clamp(x)");
  assert.equal(L.snippet({ kind: "global", name: "LuaGlobals", tags: [] }, member({ name: "print", kind: "function", params: [{ name: "..." }] })), "print(...)");
  assert.equal(L.variableName("UIGridLayout"), "uiGridLayout");
});

test("names copy with their owner", () => {
  assert.equal(L.symbolOf({ kind: "class", name: "Part", member: "Anchored" }), "Part.Anchored");
  assert.equal(L.symbolOf({ kind: "enum", name: "Material", member: "Neon" }), "Enum.Material.Neon");
  assert.equal(L.symbolOf({ kind: "global", name: "LuaGlobals", member: "print" }), "print");
});

test("members group by ancestor and keep what was asked for", () => {
  const entry = { name: "Part", kind: "class", chain: ["BasePart", "Instance"], members: [
    member({ name: "Shape", from: "Part" }), member(), member({ name: "Position", tags: ["Hidden"] }),
    member({ name: "Old", deprecated: "Use Anchored" }), member({ name: "Secret", access: access("roblox") }), member({ name: "Destroy", from: "Instance", kind: "method" }),
  ] };
  const names = (g) => g.map((x) => [x.name, x.members.map((m) => m.name)]);
  assert.deepEqual(names(L.groupMembers(entry, "", false)), [["Part", ["Shape"]], ["BasePart", ["Anchored", "Position"]], ["Instance", ["Destroy"]]]);
  assert.deepEqual(names(L.groupMembers(entry, "", false, "Old"))[1][1], ["Anchored", "Position", "Old"]);
  assert.deepEqual(names(L.groupMembers(entry, "dest", false)), [["Instance", ["Destroy"]]]);
  assert.equal(L.groupMembers(entry, "", true)[1].members.length, 4);
});

test("changes read as one line per class", () => {
  const groups = L.groupChanges([
    { kind: "member", owner: "Part", name: "Glow" }, { kind: "class", name: "Lamp", owner: null }, { kind: "member", owner: "Lamp", name: "On" },
    { kind: "enumItem", owner: "Material", name: "Moss" },
  ]);
  assert.deepEqual(groups.map((g) => [g.ref.kind, g.ref.name, g.whole, g.members.length]), [["class", "Lamp", true, 1], ["enum", "Material", false, 1], ["class", "Part", false, 1]]);
  assert.deepEqual(L.difference({ before: "Property bool None Hidden", after: "Property bool None Hidden,Deprecated" }), { before: "", after: "Deprecated" });
  assert.deepEqual(L.difference({ before: "Function f(Hz30, x: number)", after: "Function f(Hz60, x: number)" }), { before: "f(Hz30", after: "f(Hz60" });
  assert.deepEqual(L.difference({ before: "bool RobloxScriptSecurity Hidden", after: "bool" }), { before: "", after: "open to scripts" });
});

test("the first sentence survives names and abbreviations", () => {
  assert.equal(L.sentence("Moves `Class.Part.CFrame|CFrame` by 1.5 studs, e.g. up. Then waits."), "Moves CFrame by 1.5 studs, e.g. up.");
  assert.equal(L.sentence("A type of\n`Class.BasePart`"), "A type of BasePart");
  assert.equal(L.sentence(""), "");
});

test("an update starts once and not again within the hour", () => {
  const now = 1_800_000_000, on = { updateOnOpen: true }, ready = (lastCheck) => ({ ready: true, lastCheck });
  assert.equal(L.shouldStart({ ready: false, lastCheck: null }, { updateOnOpen: false }, now), false);
  assert.equal(L.shouldStart({ ready: false, lastCheck: null }, on, now), true);
  assert.equal(L.shouldStart(ready(null), on, now), true);
  assert.equal(L.shouldStart(ready({ at: now - 60, state: "current" }), on, now), false);
  assert.equal(L.shouldStart(ready({ at: now - 60, state: "unknown" }), on, now), true);
  assert.equal(L.shouldStart(ready({ at: now - 3600, state: "current" }), on, now), true);
  assert.equal(L.shouldStart(ready(null), { updateOnOpen: false }, now), false);
});

test("the state line is short", () => {
  const now = Date.now() / 1000;
  assert.equal(L.brief({ ready: true, engineVersion: "0.751.0.7510123", updatedAt: now }, now), "Engine 0.751, updated today");
  assert.equal(L.brief({ ready: false, engineVersion: null }), "No documentation yet");
  assert.equal(L.dayWord(now - 86_400, now), "yesterday");
});

test("highlighting keeps every character", () => {
  const code = '--[[ long\ncomment ]]\nlocal part: Part = Instance.new("Part") -- end\nif part.Anchored ~= nil then print(`a{1}`, 0xFF, [[raw]]) end\nlocal open = "no end';
  const tokens = L.lex(code);
  assert.equal(tokens.map((t) => t.text).join(""), code);
  const role = (text) => tokens.find((t) => t.text === text)?.role;
  assert.equal(role("local"), "keyword");
  assert.equal(role("Part"), "type");
  assert.equal(role("new"), "func");
  assert.equal(role("Anchored"), "prop");
  assert.equal(role("0xFF"), "number");
});

test("progress is honest about unknown amounts", () => {
  assert.equal(L.fraction(undefined), 0);
  assert.equal(L.fraction({ step: "downloading" }), null);
  assert.equal(L.fraction({ step: "downloading", done: 1, total: 4 }), 0.25);
  assert.equal(L.fraction({ step: "done" }), 1);
});

test("internal changes stand apart and members stand under their class", () => {
  const changed = [{ ref: { kind: "member", owner: "Part", name: "Size" }, before: "A", after: "B" }, { ref: { kind: "member", owner: "Part", name: "Shape" }, before: "A", after: "C" }, { ref: { kind: "member", owner: "Core", name: "X", hidden: true }, before: "A", after: "D" }];
  const { open, internal } = L.splitChanges({ added: [{ kind: "class", name: "Lamp" }, { kind: "class", name: "Secret", hidden: true }, { kind: "member", owner: "Secret", name: "Y", hidden: true }], removed: [], changed });
  assert.deepEqual(L.groupChanged(open.changed).map((g) => [g.ref.name, g.items.map((i) => i.ref.member)]), [["Part", ["Size", "Shape"]]]);
  assert.equal(open.added.length, 1);
  assert.equal(internal.entries, 2);
});

test("an export says what comes along", () => {
  assert.equal(L.takesAlong(["Part"], 66, true), "Part and 65 entries it needs");
  assert.equal(L.takesAlong(["Part", "Tool"], 3, true), "Part and Tool, and 1 entry they need");
  assert.equal(L.takesAlong(["Part", "Tool"], 2, false), "Only Part and Tool");
  assert.equal(L.takesAlong(["Vector3"], 1, true), "Vector3. Nothing else is needed");
});

test("releases stand in groups of a hundred, newest first", () => {
  assert.deepEqual(L.groupReleases([701, 700, 699, 600, 308]), [{ group: 7, list: [701, 700] }, { group: 6, list: [699, 600] }, { group: 3, list: [308] }]);
  assert.deepEqual(L.groupReleases([]), []);
});

test("keys for every program leave letters and common shortcuts alone", () => {
  const press = (code, held = "", key = code) => L.keysFrom({ code, key, ctrlKey: held.includes("c"), altKey: held.includes("a"), shiftKey: held.includes("s"), metaKey: held.includes("m") });
  assert.equal(press("F8", "cs"), "Ctrl+Shift+F8");
  assert.equal(press("KeyD", "cs"), "Ctrl+Shift+D");
  assert.equal(press("Digit1", "as"), "Alt+Shift+1");
  assert.equal(press("ControlLeft", "c", "Control"), null);
  for (const [code, held] of [["F8", ""], ["KeyC", "c"], ["KeyE", "ca"], ["F4", "a"], ["F12", "c"], ["F8", "cm"], ["Space", "cs"]]) assert.equal(press(code, held), "", code + held);
});
