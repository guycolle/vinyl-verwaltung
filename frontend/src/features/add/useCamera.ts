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
  const [restarts, setRestarts] = useState(0);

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
      for (const track of stream.getTracks()) {
        // Another app has taken the camera, or it was unplugged. Not called for our own `stop()`.
        track.addEventListener("ended", resume);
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
    // Phones may take the camera away while the app is in the background.
    const resume = () => {
      if (document.visibilityState !== "visible" || !stream) {
        return;
      }
      if (stream.getTracks().some((track) => track.readyState === "ended")) {
        setIsReady(false);
        setRestarts((count) => count + 1);
      } else {
        videoRef.current?.play().catch(() => undefined);
      }
    };
    void start();
    document.addEventListener("visibilitychange", resume);
    return () => {
      isGone = true;
      document.removeEventListener("visibilitychange", resume);
      stopTracks(stream);
    };
  }, [restarts]);

  return { videoRef, isReady, problem };
}

function stopTracks(stream: MediaStream | undefined) {
  for (const track of stream?.getTracks() ?? []) {
    track.stop();
  }
}
