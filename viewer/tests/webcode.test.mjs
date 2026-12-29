import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { asksForWeb, codesFor, curlFor, findWeb, luauFor, pythonFor, rateWeb } from "../src/webcode.ts";

const field = (name, over = {}) => ({ name, type: "string", required: true, ...over });
const action = (over = {}) => ({
  method: "POST", address: "apis.roblox.com/cloud/v2/universes/{universe_id}:publishMessage", title: "Publish a message", group: "Messages", who: "game", deprecated: false,
  about: "", stage: "stable", instead: "", newer: null, engine: null, limit: null, scopes: [], path: [], query: [], body: [], ...over,
});
const ODD = action({
  address: "apis.roblox.com/a/{user_id}/b/{user_id}", query: [field("part", { choices: ["one"] }), field("page", { required: false })],
  body: [field("end"), field("a-b", { type: "boolean" }), field("list", { type: "array" }), field("thing", { type: "object" }), field("count", { type: "integer" }), field("spare", { required: false })],
});

test("the examples hold what has to be sent and nothing else", () => {
  const luau = luauFor(ODD);
  assert.match(luau, /`https:\/\/apis\.roblox\.com\/a\/\{user_id\}\/b\/\{user_id\}\?part=one`/);
  assert.equal(luau.match(/local user_id/g).length, 1);
  assert.match(luau, /\["end"\] = "\.\.\."/);
  assert.match(luau, /\["a-b"\] = true/);
  assert.doesNotMatch(luau, /spare|page/);
  assert.match(luauFor(action()), /local universe_id = game\.GameId/);
  assert.doesNotMatch(luauFor(action()), /Body =|Content-Type/);
  assert.match(pythonFor(ODD), /"a-b": True/);
  assert.match(curlFor(ODD), /-d '\{"end":"\.\.\."/);
});

test("a key is never written into an example, and a login has none", () => {
  for (const write of [luauFor, curlFor, pythonFor]) assert.match(write(ODD), /GetSecret\("MyKey"\)|\$MY_KEY|os\.environ/);
  assert.deepEqual(codesFor(action({ who: "login" })), []);
  assert.deepEqual(codesFor(action({ who: "key" })), ["curl", "python"]);
});

test("an open address is shown without a key", () => {
  const open = action({ method: "GET", who: "open", address: "thumbnails.roblox.com/v1/users/avatar-headshot", query: [field("userIds", { type: "array" })] });
  assert.deepEqual(codesFor(open), ["curl", "python"]);
  for (const write of [curlFor, pythonFor]) {
    assert.match(write(open), /avatar-headshot\?userIds=1"/);
    assert.doesNotMatch(write(open), /key|environ|import os/i);
  }
});

test("the best fit comes first, reads before writes and old ones last", () => {
  const item = (title, method, deprecated = false) => ({ id: title, method, address: "x", title, group: "", who: "key", deprecated });
  const list = [item("Delete entry", "DELETE"), item("Old get entry", "GET", true), item("Set entry", "POST"), item("Get entry", "GET"), item("Get the long history of another thing", "GET")];
  assert.deepEqual(rateWeb(list, ["entry"]).map((i) => i.id), ["Get entry", "Set entry", "Delete entry", "Get the long history of another thing", "Old get entry"]);
});

test("the Luau examples compile", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "vw-webcode-"));
  try {
    const files = [ODD, action(), action({ method: "GET", address: "apis.roblox.com/plain" })].map((a, i) => {
      const file = join(dir, `${i}.luau`);
      writeFileSync(file, luauFor(a));
      return file;
    });
    execFileSync("luau-compile", ["--null", ...files], { stdio: "pipe" });
  } catch (error) {
    if (error.code === "ENOENT") return t.skip("luau-compile is not here");
    throw new Error(String(error.stderr));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("only a question about the web finds addresses first", () => {
  for (const q of ["open cloud data store", "roblox web api badges", "apis.roblox.com/cloud", "api key for messages"]) assert.ok(asksForWeb(q), q);
  for (const q of ["http get request", "how to tween", "HttpService", "publish message", "cloud", "v2"]) assert.ok(!asksForWeb(q), q);
  const item = (title, over = {}) => ({ id: title, method: "GET", address: "apis.roblox.com/cloud/v2/x", title, group: "", who: "game", deprecated: false, ...over });
  const items = [item("List badges", { who: "login" }), item("List Badges of a game"), item("Old badges", { deprecated: true }), item("Send", { address: "apis.roblox.com/x/data-stores" })];
  assert.deepEqual(findWeb(items, "open cloud badge", 9).map((i) => i.id), ["List Badges of a game", "List badges", "Old badges"]);
  assert.deepEqual(findWeb(items, "web api datastore", 9).map((i) => i.id), ["Send"]);
  assert.deepEqual(findWeb(items, "web api", 9), []);
});
