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

type Props = { onScan: (barcode: string) => void };

export function BarcodeScanner({ onScan }: Props) {
  const [isBroken, setIsBroken] = useState(false);
  if (isBroken) {
    // Without the component below, the camera is off.
    return <Notice tone="info">{problems.detector}</Notice>;
  }
  return (
    <LiveScanner
      onScan={onScan}
      onBroken={() => {
        setIsBroken(true);
      }}
    />
  );
}

function LiveScanner({ onScan, onBroken }: Props & { onBroken: () => void }) {
  const { videoRef, isReady, problem } = useCamera();
  const report = useRef({ onScan, onBroken });
  useEffect(() => {
    report.current = { onScan, onBroken };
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
      while (video) {
        const [barcode] = await detector.detect(video).catch(() => []);
        // The user may have left the page during the detection.
        if (isGone) {
          return;
        }
        if (barcode) {
          sightings = barcode.rawValue === candidate ? sightings + 1 : 1;
          candidate = barcode.rawValue;
          if (sightings >= requiredSightings) {
            // Safari cannot vibrate.
            if ("vibrate" in navigator) {
              navigator.vibrate(60);
            }
            report.current.onScan(candidate);
            return;
          }
        }
        await new Promise((resolve) => setTimeout(resolve, pauseBetweenFrames));
      }
    };
    scan().catch(() => {
      if (!isGone) {
        report.current.onBroken();
      }
    });
    return () => {
      isGone = true;
    };
  }, [isReady, videoRef]);

  if (problem) {
    return <Notice tone="info">{problems[problem]}</Notice>;
  }
  return (
    <div className="scanner">
      <video ref={videoRef} muted playsInline aria-label="Bild der Kamera" />
      <span className="scanner-frame" aria-hidden />
      <p role="status">{isReady ? "Halte den Barcode in den Rahmen." : "Kamera wird geöffnet …"}</p>
    </div>
  );
}
