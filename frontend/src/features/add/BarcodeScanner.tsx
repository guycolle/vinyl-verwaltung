import { useEffect, useRef, useState } from "react";

import { Notice } from "../../ui/Notice";
import { createDetector } from "./barcodeDetector";
import { useCamera, type CameraProblem } from "./useCamera";

const problems: Record<CameraProblem | "detector", string> = {
  denied:
    "Die Kamera ist für diese Seite gesperrt. Erlaube sie in den Einstellungen des Browsers oder tippe die Nummer ein.",
  missing: "Dieses Gerät hat keine Kamera. Tippe die Nummer unter dem Barcode ein.",
  blocked: "Die Kamera lässt sich nicht öffnen. Tippe die Nummer unter dem Barcode ein.",
  detector: "Der Scanner lässt sich nicht laden. Tippe die Nummer unter dem Barcode ein.",
};

const pauseBetweenFrames = 100;
/** Seeing the same number twice rules out most reading errors. */
const requiredSightings = 2;

export function BarcodeScanner({ onScan }: { onScan: (barcode: string) => void }) {
  const { videoRef, isReady, problem } = useCamera();
  const [isBroken, setIsBroken] = useState(false);
  const report = useRef(onScan);
  useEffect(() => {
    report.current = onScan;
  });

  useEffect(() => {
    if (!isReady) {
      return;
    }
    let isGone = false;
    const scan = async () => {
      const detector = await createDetector();
      let candidate = "";
      let sightings = 0;
      const video = videoRef.current;
      while (!isGone && video) {
        const [barcode] = await detector.detect(video).catch(() => []);
        if (barcode) {
          sightings = barcode.rawValue === candidate ? sightings + 1 : 1;
          candidate = barcode.rawValue;
          if (sightings >= requiredSightings) {
            // Safari cannot vibrate.
            if ("vibrate" in navigator) {
              navigator.vibrate(60);
            }
            report.current(candidate);
            return;
          }
        }
        await new Promise((resolve) => setTimeout(resolve, pauseBetweenFrames));
      }
    };
    scan().catch(() => {
      if (!isGone) {
        setIsBroken(true);
      }
    });
    return () => {
      isGone = true;
    };
  }, [isReady, videoRef]);

  const currentProblem = problem ?? (isBroken ? "detector" : null);
  if (currentProblem) {
    return <Notice tone="info">{problems[currentProblem]}</Notice>;
  }
  return (
    <div className="scanner">
      <video ref={videoRef} muted playsInline aria-label="Bild der Kamera" />
      <span className="scanner-frame" aria-hidden />
      <p role="status">{isReady ? "Halte den Barcode in den Rahmen." : "Kamera wird geöffnet …"}</p>
    </div>
  );
}
