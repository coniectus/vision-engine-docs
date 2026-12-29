import { createOCREngine } from "tesseract-wasm";
import { readCode, type Picture, type Reader } from "./reading";

/** How the page is laid out, as the reader counts it: one block, one line, one letter. */
const LAYOUT = { page: "6", line: "7", sign: "10" };

async function read(picture: Picture): Promise<string> {
  const [wasmBinary, model] = await Promise.all(["tesseract-core.wasm", "eng.traineddata"].map(async (name) => {
    const file = await fetch(`/reader/${name}`);
    if (!file.ok) throw new Error(name);
    return file.arrayBuffer();
  }));
  const engine = await createOCREngine({ wasmBinary });
  engine.loadModel(model);
  const words: Reader = (part, what) => {
    engine.setVariable("tessedit_pageseg_mode", LAYOUT[what]);
    engine.loadImage(part as ImageData);
    return engine.getTextBoxes("word").map(({ text, rect: r }) => ({ text, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }));
  };
  return readCode(picture, words);
}

onmessage = (e: MessageEvent<Picture>) =>
  void read(e.data).then((text) => postMessage({ text }), () => postMessage({ failed: true }));
