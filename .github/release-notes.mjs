// Prints what CHANGELOG.md says about one version: node .github/release-notes.mjs 0.9.0
import { readFileSync } from "node:fs";

const part = readFileSync("CHANGELOG.md", "utf8").split(/^## /m).find((p) => p.split(/[\s,]/, 1)[0] === process.argv[2]);
if (!part) throw new Error(`CHANGELOG.md does not mention ${process.argv[2]}`);
console.log(part.split(/\r?\n/).slice(1).join("\n").trim());
