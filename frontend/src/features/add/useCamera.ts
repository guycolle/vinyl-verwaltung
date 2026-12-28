import { useEffect, useRef, useState, type RefObject } from "react";

export type CameraProblem = "denied" | "missing" | "blocked";

type Camera = {
  videoRef: RefObject<HTMLVideoElement | null>;
  isReady: boolean;
  problem: CameraProblem | null;
};

/** Shows the back camera in a video element and switches it off afterwards. */
export function useCamera(): Camera {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [isReady, setIsReady] = useState(false);
  const [problem, setProblem] = useState<CameraProblem | null>(null);

  useEffect(() => {
    let stream: MediaStream | undefined;
    let isGone = false;
    const start = async () => {
      // Missing on pages without HTTPS.
      if (!("mediaDevices" in navigator)) {
        setProblem("blocked");
        return;
      }
      try {
        stream = await navigator.mediaDevices.getUserMedia({
          audio: false,
          video: { facingMode: "environment", width: { ideal: 1920 }, height: { ideal: 1080 } },
        });
      } catch (error) {
        const name = error instanceof DOMException ? error.name : "";
        if (!isGone) {
          setProblem(name === "NotAllowedError" ? "denied" : name === "NotFoundError" ? "missing" : "blocked");
        }
        return;
      }
      const video = videoRef.current;
      // The user may have left the page while the browser was asking for permission.
      if (isGone || !video) {
        stopTracks(stream);
        return;
      }
      video.srcObject = stream;
      try {
        await video.play();
        setIsReady(true);
      } catch {
        // Interrupted because the user left the page.
      }
    };
    void start();
    return () => {
      isGone = true;
      stopTracks(stream);
    };
  }, []);

  return { videoRef, isReady, problem };
}

function stopTracks(stream: MediaStream | undefined) {
  for (const track of stream?.getTracks() ?? []) {
    track.stop();
  }
}
