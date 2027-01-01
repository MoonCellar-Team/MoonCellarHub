import { invokeOrFallback } from "../../lib/tauri";
import type { MoonCellarPlaythrough } from "../../types";

const STATUS_PRIORITY: Record<string, number> = {
  playing: 1,
  mastered: 2,
  completed: 3,
  played: 4,
  backlog: 5,
  wishlist: 6,
  dropped: 7,
};

export function humanizeSlug(slug: string): string {
  return slug
    .split(/[-_]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

export function primaryStatusKey(entries: MoonCellarPlaythrough[] | undefined): string | null {
  if (!entries || entries.length === 0) return null;
  let best: string | null = null;
  let bestRank = 99;
  for (const entry of entries) {
    const key = entry.isMastered ? "mastered" : entry.category;
    const rank = STATUS_PRIORITY[key] ?? 50;
    if (rank < bestRank) {
      bestRank = rank;
      best = key;
    }
  }
  return best;
}

type StatusI18nKey =
  | "mc.statusPlaying"
  | "mc.statusWishlist"
  | "mc.statusBacklog"
  | "mc.statusCompleted"
  | "mc.statusPlayed"
  | "mc.statusDropped"
  | "mc.statusMastered";

export function mooncellarStatusLabel(
  key: string,
  t: (k: StatusI18nKey) => string,
): string {
  switch (key) {
    case "playing":
      return t("mc.statusPlaying");
    case "wishlist":
      return t("mc.statusWishlist");
    case "backlog":
      return t("mc.statusBacklog");
    case "completed":
      return t("mc.statusCompleted");
    case "played":
      return t("mc.statusPlayed");
    case "dropped":
      return t("mc.statusDropped");
    case "mastered":
      return t("mc.statusMastered");
    default:
      return key;
  }
}

export async function openExternalUrl(url: string): Promise<void> {
  await invokeOrFallback("open_external_url", { url }, () => null);
}

export function openGameOnWeb(slug: string, webBaseUrl?: string): void {
  const base = (webBaseUrl || "https://mooncellar.space").replace(/\/+$/, "");
  const url = `${base}/games/${slug}`;
  void invokeOrFallback("open_external_url", { url }, () => {
    window.open(url, "_blank", "noopener,noreferrer");
  });
}

export function buildBrowserSearchUrl(template: string, query: string): string {
  const trimmed = template.trim();
  if (!trimmed) return "";
  const encoded = encodeURIComponent(query.trim());
  if (trimmed.includes("{query}")) {
    return trimmed.replace(/\{query\}/g, encoded);
  }
  return trimmed.includes("?") ? `${trimmed}&q=${encoded}` : `${trimmed}?q=${encoded}`;
}
