// The reader of letters and what it knows about them are files of the app, so reading never needs a connection.
import { readFileSync } from "node:fs";

const FILES = {
  "tesseract-core.wasm": [new URL("./node_modules/tesseract-wasm/dist/tesseract-core.wasm", import.meta.url), "application/wasm"],
  "eng.traineddata": [new URL("./reader/eng.traineddata", import.meta.url), "application/octet-stream"],
};

export const readerFiles = () => ({
  name: "reader-files",
  configureServer(server) {
    server.middlewares.use("/reader/", (req, res, next) => {
      const name = (req.url ?? "").split("?")[0].slice(1);
      if (!Object.hasOwn(FILES, name)) return next();
      res.setHeader("Content-Type", FILES[name][1]);
      res.end(readFileSync(FILES[name][0]));
    });
  },
  generateBundle() {
    if (this.environment && this.environment.name !== "client") return;
    for (const [name, [from]] of Object.entries(FILES)) this.emitFile({ type: "asset", fileName: `reader/${name}`, source: readFileSync(from) });
  },
});
