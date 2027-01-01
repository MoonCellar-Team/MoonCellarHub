import { useEffect, useRef, type RefObject } from "react";

const DEFAULT_FOCUS_SELECTOR = "[data-mc-focusable]:not([disabled])";

function setGamepadFocus(el: HTMLElement) {
  document.querySelectorAll("[data-mc-focused='true']").forEach((prev) => {
    prev.removeAttribute("data-mc-focused");
  });
  el.setAttribute("data-mc-focused", "true");
  el.focus({ preventScroll: true });
}

/**
 * Moves gamepad focus into `containerRef` when `open` becomes true,
 * and restores focus to the previously focused element when closed.
 */
export function useTvFocusTrap(
  open: boolean,
  containerRef: RefObject<HTMLElement | null>,
  preferredSelectors?: readonly string[],
) {
  const prevFocusRef = useRef<HTMLElement | null>(null);
  const selectorsRef = useRef(preferredSelectors);
  selectorsRef.current = preferredSelectors;

  useEffect(() => {
    if (open) {
      const prev =
        document.querySelector<HTMLElement>("[data-mc-focused='true']") ??
        (document.activeElement instanceof HTMLElement ? document.activeElement : null);
      if (prev && !containerRef.current?.contains(prev)) {
        prevFocusRef.current = prev;
      }
      const raf = requestAnimationFrame(() => {
        const panel = containerRef.current;
        if (!panel) return;
        let first: HTMLElement | null = null;
        const selectors = selectorsRef.current;
        if (selectors) {
          for (const sel of selectors) {
            first = panel.querySelector<HTMLElement>(sel);
            if (first) break;
          }
        }
        if (!first) {
          first = panel.querySelector<HTMLElement>(DEFAULT_FOCUS_SELECTOR);
        }
        if (first) {
          setGamepadFocus(first);
        }
      });
      return () => cancelAnimationFrame(raf);
    }

    const prev = prevFocusRef.current;
    prevFocusRef.current = null;
    if (prev && prev.isConnected && prev.hasAttribute("data-mc-focusable")) {
      setGamepadFocus(prev);
    }
  }, [open, containerRef]);
}
