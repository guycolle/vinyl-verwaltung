import { useLayoutEffect, useRef, type RefObject } from "react";
import { NavigationType, useLocation, useNavigationType } from "react-router";

/** Scroll positions by history entry. */
const positions = new Map<string, number>();

/**
 * Starts every page at its top and moves the focus there, as if the browser had loaded it.
 *
 * «Back» restores the position. The browser would try that before the longer page is there, and then
 * overwrite our position.
 */
export function useNewPage(main: RefObject<HTMLElement | null>) {
  const { pathname, key } = useLocation();
  const type = useNavigationType();
  const previous = useRef({ pathname, key });
  useLayoutEffect(() => {
    window.history.scrollRestoration = "manual";
  }, []);
  useLayoutEffect(() => {
    const isFilter = type === NavigationType.Replace && previous.current.pathname === pathname;
    if (previous.current.key !== key && !isFilter) {
      window.scrollTo(0, type === NavigationType.Pop ? (positions.get(key) ?? 0) : 0);
      main.current?.focus({ preventScroll: true });
    }
    previous.current = { pathname, key };

    const remember = () => {
      positions.set(key, window.scrollY);
    };
    remember();
    window.addEventListener("scroll", remember, { passive: true });
    return () => {
      window.removeEventListener("scroll", remember);
    };
  }, [pathname, key, type, main]);
}
