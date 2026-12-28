import wasmUrl from "zxing-wasm/reader/zxing_reader.wasm?url";

type Detector = { detect: (image: HTMLVideoElement) => Promise<{ rawValue: string }[]> };

type NativeDetector = {
  new (options: { formats: string[] }): Detector;
  getSupportedFormats: () => Promise<string[]>;
};

const formats = ["ean_13", "ean_8", "upc_a", "upc_e"] as const;

/** The detector of the browser, or our own for Safari and Firefox. */
export async function createDetector(): Promise<Detector> {
  const native = (globalThis as { BarcodeDetector?: NativeDetector }).BarcodeDetector;
  if (native) {
    const supported = await native.getSupportedFormats();
    // Chrome has the class on every system, but it only works on some.
    if (supported.includes("ean_13")) {
      return new native({ formats: formats.filter((format) => supported.includes(format)) });
    }
  }
  const { BarcodeDetector, prepareZXingModule } = await import("barcode-detector/ponyfill");
  // Comes from our own server instead of a public one.
  await prepareZXingModule({ overrides: { locateFile: () => wasmUrl }, fireImmediately: true });
  return new BarcodeDetector({ formats: [...formats] });
}
