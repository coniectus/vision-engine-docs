// Development only: answers POST /call with a long-running `vw-docs serve-stdio`, so the interface runs on real data.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const LIMIT = 512 * 1024;

export function bridge() {
  const program = process.env.VW_DOCS_CLI || fileURLToPath(new URL(`../target/debug/vw-docs${process.platform === "win32" ? ".exe" : ""}`, import.meta.url));
  const command = program.endsWith(".mjs") ? [process.execPath, [program, "serve-stdio"]] : [program, ["serve-stdio"]];
  const waiting = new Map();
  let child;
  let last = 0;

  function start() {
    const proc = (child = spawn(...command, { windowsHide: true, stdio: ["pipe", "pipe", "inherit"] }));
    const lost = () => {
      if (child !== proc) return;
      child = undefined;
      const error = { code: "bridge", message: "The docs process stopped. Check VW_DOCS_CLI and try again." };
      for (const [id, res] of waiting) res.end(`${JSON.stringify({ id, error })}\n`);
      waiting.clear();
    };
    proc.once("error", lost).once("close", lost);
    proc.stdin.on("error", lost);
    createInterface({ input: proc.stdout, crlfDelay: Infinity }).on("line", (line) => {
      let frame;
      try {
        frame = JSON.parse(line);
      } catch {
        proc.kill();
        return lost();
      }
      const res = waiting.get(frame.id);
      if (!res) return;
      if ("progress" in frame) return void res.write(`${line}\n`);
      waiting.delete(frame.id);
      res.end(`${line}\n`);
    });
    return proc;
  }

  async function answer(req, res) {
    // Only this computer and only the page itself may ask.
    const { host = "", origin, "content-type": type = "" } = req.headers;
    if (req.method !== "POST" || !/^127\.0\.0\.1:\d+$/.test(host) || (origin && origin !== `http://${host}`) || !type.startsWith("application/json")) return res.writeHead(403).end();
    let call;
    try {
      let body = "";
      req.setEncoding("utf8");
      for await (const chunk of req) if ((body += chunk).length > LIMIT) throw new Error("too long");
      call = JSON.parse(body);
      if (typeof call.name !== "string") throw new Error("no name");
    } catch {
      return res.writeHead(400).end();
    }
    const id = ++last;
    waiting.set(id, res);
    res.once("close", () => waiting.delete(id));
    res.writeHead(200, { "Content-Type": "application/x-ndjson", "Cache-Control": "no-store" });
    (child ?? start()).stdin.write(`${JSON.stringify({ id, name: call.name, args: call.args ?? {} })}\n`);
  }

  return {
    name: "vw-docs-bridge",
    apply: "serve",
    configureServer(server) {
      server.httpServer?.once("close", () => child?.kill());
      process.once("exit", () => child?.kill());
      server.middlewares.use("/call", answer);
    },
  };
}
