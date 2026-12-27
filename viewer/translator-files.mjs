// The translator is a classic worker that loads its two other files by name, so all three stay as they are, in one folder.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const FOLDER = new URL("./node_modules/@browsermt/bergamot-translator/worker/", import.meta.url);
const FILES = { "translator-worker.js": "text/javascript", "bergamot-translator-worker.js": "text/javascript", "bergamot-translator-worker.wasm": "application/wasm" };

export const translatorFiles = () => ({
  name: "translator-files",
  configureServer(server) {
    server.middlewares.use("/translator/", (req, res, next) => {
      const name = (req.url ?? "").split("?")[0].slice(1);
      if (!Object.hasOwn(FILES, name)) return next();
      res.setHeader("Content-Type", FILES[name]);
      res.end(readFileSync(fileURLToPath(new URL(name, FOLDER))));
    });
  },
  generateBundle() {
    for (const name of Object.keys(FILES)) this.emitFile({ type: "asset", fileName: `translator/${name}`, source: readFileSync(new URL(name, FOLDER)) });
  },
});
