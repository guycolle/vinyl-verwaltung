import { useEffect, useRef } from "react";
import { useLocation } from "react-router";
import { registerSW } from "virtual:pwa-register";

let isUpdateReady = false;

/** Installs the service worker and looks for a new version whenever the app comes to the front. */
export function startUpdates() {
  registerSW({
    immediate: true,
    // By default the page would reload at once and lose what somebody is typing.
    onNeedReload: () => {
      isUpdateReady = true;
    },
    onRegisteredSW: (_url, registration) => {
      document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible") {
          // Fails without a connection.
          registration?.update().catch(() => undefined);
        }
      });
    },
  });
}

/** Loads the new version when the user goes to another page. */
export function useReloadAfterUpdate() {
  const { pathname } = useLocation();
  const previous = useRef(pathname);
  useEffect(() => {
    if (previous.current !== pathname && isUpdateReady) {
      window.location.reload();
    }
    previous.current = pathname;
  }, [pathname]);
}
