/** The package has types, but does not name them for the import. Only what is used stands here. */
declare module "tesseract-wasm" {
  interface Engine {
    loadModel(model: ArrayBuffer): void;
    setVariable(name: string, value: string): void;
    loadImage(picture: ImageData): void;
    getTextBoxes(unit: "word"): { text: string; rect: { left: number; top: number; right: number; bottom: number } }[];
  }
  export function createOCREngine(options: { wasmBinary: ArrayBuffer }): Promise<Engine>;
}
