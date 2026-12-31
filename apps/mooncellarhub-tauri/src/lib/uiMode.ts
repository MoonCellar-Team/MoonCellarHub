import { useCallback, useEffect, useState } from "react";
import { invokeOrFallback } from "./tauri";

export type UiModePreference = "auto" | "desktop" | "tv";
export type ActiveUiMode = "desktop" | "tv";
export type TvLibraryViewMode = "posters" | "banners" | "list";

const UI_MODE_STORAGE_KEY = "mch.uiMode";
const TV_VIEW_STORAGE_KEY = "mch.tvLibraryView";

function readInitialPreference(): UiModePreference {
  if (typeof window !== "undefined") {
    const query = new URLSearchParams(window.location.search).get("mode");
    if (query === "tv" || query === "desktop" || query === "auto") {
      return query;
    }
    try {
      const saved = window.localStorage.getItem(UI_MODE_STORAGE_KEY);
      if (saved === "auto" || saved === "desktop" || saved === "tv") {
        return saved;
      }
    } catch {
      // Ignore storage access failures.
    }
  }
  return "auto";
}

function readInitialTvView(): TvLibraryViewMode {
  if (typeof window !== "undefined") {
    const query = new URLSearchParams(window.location.search).get("view");
    if (query === "posters" || query === "banners" || query === "list") {
      return query;
    }
    try {
      const saved = window.localStorage.getItem(TV_VIEW_STORAGE_KEY);
      if (saved === "posters" || saved === "banners" || saved === "list") {
        return saved;
      }
    } catch {
      // Ignore storage access failures.
    }
  }
  return "posters";
}

export function useUiMode() {
  const [preference, setPreferenceState] = useState<UiModePreference>(readInitialPreference);
  const [isSteamOsGamingMode, setIsSteamOsGamingMode] = useState(false);

  useEffect(() => {
    let active = true;
    invokeOrFallback<boolean>("is_steamos_gaming_mode", undefined, () => false)
      .then((detected) => {
        if (active) setIsSteamOsGamingMode(Boolean(detected));
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const setPreference = useCallback((next: UiModePreference) => {
    setPreferenceState(next);
    try {
      window.localStorage.setItem(UI_MODE_STORAGE_KEY, next);
    } catch {
      // Ignore storage access failures.
    }
  }, []);

  const activeMode: ActiveUiMode =
    preference === "auto" ? (isSteamOsGamingMode ? "tv" : "desktop") : preference;

  const toggleActiveMode = useCallback(() => {
    setPreference(activeMode === "tv" ? "desktop" : "tv");
  }, [activeMode, setPreference]);

  useEffect(() => {
    document.documentElement.dataset.mchUiMode = activeMode;
    return () => {
      delete document.documentElement.dataset.mchUiMode;
    };
  }, [activeMode]);

  return {
    preference,
    setPreference,
    activeMode,
    isTvMode: activeMode === "tv",
    isSteamOsGamingMode,
    toggleActiveMode,
  };
}

export function useTvLibraryView() {
  const [viewMode, setViewModeState] = useState<TvLibraryViewMode>(readInitialTvView);

  const setViewMode = useCallback((next: TvLibraryViewMode) => {
    setViewModeState(next);
    try {
      window.localStorage.setItem(TV_VIEW_STORAGE_KEY, next);
    } catch {
      // Ignore storage access failures.
    }
  }, []);

  const cycleViewMode = useCallback(
    (delta = 1) => {
      const order: TvLibraryViewMode[] = ["posters", "banners", "list"];
      setViewModeState((prev) => {
        const idx = order.indexOf(prev);
        const next = order[(idx + delta + order.length) % order.length] ?? "posters";
        try {
          window.localStorage.setItem(TV_VIEW_STORAGE_KEY, next);
        } catch {
          // Ignore storage access failures.
        }
        return next;
      });
    },
    [],
  );

  return { viewMode, setViewMode, cycleViewMode };
}
