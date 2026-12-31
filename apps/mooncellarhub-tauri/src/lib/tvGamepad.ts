import { useEffect, useRef } from "react";

export interface TvGamepadHandlers {
  enabled: boolean;
  onActionX?: () => void;
  onActionY?: () => void;
  onPrevSubtab?: () => void;
  onNextSubtab?: () => void;
  onMenu?: () => void;
  onView?: () => void;
  onCycleView?: () => void;
}

const NON_TEXT_INPUT_TYPES = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "hidden",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

function isTextEntryElement(el: Element | null): boolean {
  if (!el) return false;
  if (el instanceof HTMLTextAreaElement) return true;
  if (el instanceof HTMLInputElement) {
    return !NON_TEXT_INPUT_TYPES.has(el.type.toLowerCase());
  }
  return el instanceof HTMLElement && el.isContentEditable;
}

/**
 * Extended gamepad actions for TV / Gamepad Mode (X, Y, LT, RT, Menu, View, R3).
 * Works alongside mooncellar-ui-kit's `useGamepadNav` without modifying the submodule.
 */
export function useTvGamepadActions(handlers: TvGamepadHandlers) {
  const ref = useRef(handlers);
  ref.current = handlers;

  useEffect(() => {
    if (!handlers.enabled) return;

    const dispatch = (action: string) => {
      if (document.hidden || !document.hasFocus()) return;
      const cur = ref.current;
      if (!cur.enabled) return;
      switch (action) {
        case "action_x":
          cur.onActionX?.();
          break;
        case "action_y":
          cur.onActionY?.();
          break;
        case "prev_subtab":
          cur.onPrevSubtab?.();
          break;
        case "next_subtab":
          cur.onNextSubtab?.();
          break;
        case "menu":
          cur.onMenu?.();
          break;
        case "view":
          cur.onView?.();
          break;
        case "cycle_view":
          cur.onCycleView?.();
          break;
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const target = (e.target as Element | null) ?? document.activeElement;
      if (isTextEntryElement(target)) return;

      const key = e.key.toLowerCase();
      if (key === "x") {
        e.preventDefault();
        dispatch("action_x");
      } else if (key === "y") {
        e.preventDefault();
        dispatch("action_y");
      } else if (key === "q") {
        e.preventDefault();
        dispatch("prev_subtab");
      } else if (key === "e") {
        e.preventDefault();
        dispatch("next_subtab");
      } else if (key === "m") {
        e.preventDefault();
        dispatch("menu");
      } else if (key === "v") {
        e.preventDefault();
        dispatch("view");
      } else if (key === "r") {
        e.preventDefault();
        dispatch("cycle_view");
      }
    };
    window.addEventListener("keydown", onKeyDown);

    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    let disposed = false;
    let unlisten: (() => void) | null = null;

    if (isTauri) {
      import("@tauri-apps/api/event")
        .then(async ({ listen }) => {
          if (disposed) return;
          const u = await listen<string>("mc-gamepad", (ev) => dispatch(ev.payload));
          if (disposed) u();
          else unlisten = u;
        })
        .catch(() => {});
    }

    let rafId = 0;
    const prevButtons = new Map<string, boolean>();

    const poll = () => {
      const pads = navigator.getGamepads ? navigator.getGamepads() : [];
      for (const pad of pads) {
        if (!pad || !pad.connected) continue;
        const edge = (idx: number) => {
          const key = `${pad.index}:${idx}`;
          const cur = Boolean(pad.buttons[idx]?.pressed);
          const was = prevButtons.get(key) ?? false;
          prevButtons.set(key, cur);
          return cur && !was;
        };

        if (edge(2)) dispatch("action_x");
        if (edge(3)) dispatch("action_y");
        if (edge(6)) dispatch("prev_subtab");
        if (edge(7)) dispatch("next_subtab");
        if (edge(8)) dispatch("view");
        if (edge(9)) dispatch("menu");
        if (edge(11)) dispatch("cycle_view");
      }
      rafId = requestAnimationFrame(poll);
    };

    if (!isTauri) {
      rafId = requestAnimationFrame(poll);
    }

    return () => {
      disposed = true;
      unlisten?.();
      if (rafId) cancelAnimationFrame(rafId);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [handlers.enabled]);
}
