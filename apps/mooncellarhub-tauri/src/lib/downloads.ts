import type { DownloadTask } from "../types";

export function isActiveDownload(task: DownloadTask): boolean {
  return (
    task.status === "queued" ||
    task.status === "downloading" ||
    task.status === "extracting"
  );
}

export function isGameDownload(task: DownloadTask): boolean {
  return (
    task.kind === "http" ||
    task.kind === "aria2c" ||
    task.kind === "system" ||
    task.kind === "legendary"
  );
}

export function canDeleteDownloadFiles(task: DownloadTask): boolean {
  return (
    !isActiveDownload(task) &&
    Boolean(task.installDir?.trim()) &&
    (task.kind === "http" || task.kind === "aria2c" || task.kind === "system")
  );
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  const digits = idx === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "0 B/s";
  return `${formatBytes(bps)}/s`;
}

export function formatEta(secs: number | null | undefined): string {
  if (secs === null || secs === undefined || !Number.isFinite(secs) || secs < 0) {
    return "—";
  }
  const s = Math.round(secs);
  if (s === 0) return "0s";
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${rem}s`;
  return `${rem}s`;
}

export interface DownloadsSummary {
  activeCount: number;
  activeSpeed: number;
}

export function summarizeDownloads(downloads: readonly DownloadTask[]): DownloadsSummary {
  let activeCount = 0;
  let activeSpeed = 0;
  for (const d of downloads) {
    if (isActiveDownload(d)) {
      activeCount += 1;
      activeSpeed += d.speedBps || 0;
    }
  }
  return { activeCount, activeSpeed };
}

/**
 * Stable key that only changes when finished/handed-off/removed downloads change,
 * avoiding disk/IPC re-scans on every in-flight progress tick.
 */
export function getDownloadsCompletionKey(downloads: readonly DownloadTask[]): string {
  const parts: string[] = [];
  for (const d of downloads) {
    if (d.status === "completed" || d.status === "handedOff" || d.status === "cancelled" || d.status === "failed") {
      parts.push(`${d.id}:${d.status}:${d.installDir ?? ""}`);
    }
  }
  return parts.join("|");
}
