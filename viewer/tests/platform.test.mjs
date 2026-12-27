import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { libraryFolder, updateAction } from "../src/platform.ts";

test("a .deb cannot show an AppImage action, even with stale download state", () => {
  for (const fresh of [true, false]) {
    for (const ready of [true, false]) {
      assert.equal(updateAction(true, false, true, fresh, ready), "manual");
      assert.equal(updateAction(true, true, true, fresh, ready), "manual");
      assert.equal(updateAction(true, undefined, undefined, fresh, ready), "loading");
    }
  }
});

test("an AppImage and an installed Windows app download first, then install", () => {
  for (const linux of [true, false]) {
    assert.equal(updateAction(linux, true, false, false, false), "look");
    assert.equal(updateAction(linux, true, false, true, false), "download");
    assert.equal(updateAction(linux, true, false, true, true), "install");
  }
  assert.equal(updateAction(false, false, false, true, true), "page");
});

test("the data folder keeps path separators and literal backslashes distinct", () => {
  assert.equal(libraryFolder(true, "/Data/A\\B/docs.sqlite"), "/Data/A\\B");
  assert.equal(libraryFolder(true, "/docs.sqlite"), "/");
  assert.equal(libraryFolder(false, "C:\\Data\\docs.sqlite"), "C:\\Data");
});

test("Linux has the same window as Windows, with the app's own title bar", () => {
  const read = (file) => JSON.parse(readFileSync(new URL("../src-tauri/" + file, import.meta.url), "utf8"));
  const base = read("tauri.conf.json");
  const linux = read("tauri.linux.conf.json");
  assert.equal(base.app.windows[0].decorations, false);
  assert.equal(linux.app, undefined);
  assert.deepEqual(linux.bundle.targets, ["appimage", "deb"]);
});
