/** The picture that is being read. It is only in memory, never in the history of pages, and gone when it is let go. */
import { useSyncExternalStore } from "react";
import { host, linux } from "./api";
import type { Picture } from "./reading";

/** Dots of a picture at most. Two large displays fit in it. */
const MOST = 24_000_000;

let shot: Picture | undefined;
const heard = new Set<() => void>();
export function hold(next: Picture | undefined) {
  shot = next;
  heard.forEach((f) => f());
}
export const useShot = () => useSyncExternalStore((f) => (heard.add(f), () => void heard.delete(f)), () => shot);

/** What the desktop window hands over: width, height and four bytes for each dot. */
export function pictureOf(bytes: ArrayBuffer): Picture | undefined {
  if (bytes.byteLength < 12) return undefined;
  const [width, height] = new Uint32Array(bytes, 0, 2);
  if (bytes.byteLength !== 8 + width * height * 4) return undefined;
  return { data: new Uint8ClampedArray(bytes, 8), width, height };
}
export const takeShot = async () => pictureOf(await host.screen.take());

/** The picture of a paste that brought neither text nor a file. The web view of Linux does that. */
export const pastedPicture = async () => (linux ? pictureOf(await host.pasted()) : undefined);

/** A picture from the clipboard. */
export async function pictureFrom(file: Blob): Promise<Picture> {
  const image = await createImageBitmap(file);
  try {
    if (image.width * image.height > MOST) throw new Error("This picture is too large. Cut out only the script.");
    const canvas = new OffscreenCanvas(image.width, image.height);
    const pen = canvas.getContext("2d", { willReadFrequently: true })!;
    // Clear parts of a picture count as white.
    pen.fillStyle = "white";
    pen.fillRect(0, 0, image.width, image.height);
    pen.drawImage(image, 0, 0);
    const { data } = pen.getImageData(0, 0, image.width, image.height);
    return { data, width: image.width, height: image.height };
  } finally {
    image.close();
  }
}

/** Reads in a process of its own that ends with the answer, and its memory with it. */
export function readPicture(picture: Picture): { text: Promise<string>; stop: () => void } {
  const worker = new Worker(new URL("./reading.worker.ts", import.meta.url), { type: "module" });
  const stop = () => worker.terminate();
  const text = new Promise<string>((done, failed) => {
    const no = () => failed(new Error("This picture could not be read. Try a sharper one."));
    const timer = setTimeout(no, 60_000);
    worker.onerror = no;
    worker.onmessage = (e: MessageEvent<{ text?: string }>) => {
      clearTimeout(timer);
      if (e.data.text === undefined) no();
      else done(e.data.text);
    };
    worker.postMessage(picture);
  });
  return { text: text.finally(stop), stop };
}
