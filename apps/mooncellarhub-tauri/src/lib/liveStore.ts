import { useSyncExternalStore } from "react";
import type { DownloadTask } from "../types";
import { summarizeDownloads, type DownloadsSummary } from "./downloads";

export interface ProgressState {
  fraction: number;
  label: string;
}

type Listener = () => void;

let downloadsSnapshot: DownloadTask[] = [];
let downloadsSummarySnapshot: DownloadsSummary = { activeCount: 0, activeSpeed: 0 };
const downloadListeners = new Set<Listener>();

let progressSnapshot: ProgressState | null = null;
const progressListeners = new Set<Listener>();

export function getDownloadsSnapshot(): DownloadTask[] {
  return downloadsSnapshot;
}

export function getDownloadsSummarySnapshot(): DownloadsSummary {
  return downloadsSummarySnapshot;
}

export function setDownloadsSnapshot(next: DownloadTask[]): void {
  if (next === downloadsSnapshot) return;
  downloadsSnapshot = next;
  const nextSummary = summarizeDownloads(next);
  if (
    nextSummary.activeCount !== downloadsSummarySnapshot.activeCount ||
    nextSummary.activeSpeed !== downloadsSummarySnapshot.activeSpeed
  ) {
    downloadsSummarySnapshot = nextSummary;
  }
  for (const listener of downloadListeners) {
    listener();
  }
}

function subscribeDownloads(listener: Listener): () => void {
  downloadListeners.add(listener);
  return () => {
    downloadListeners.delete(listener);
  };
}

export function useDownloads(): DownloadTask[] {
  return useSyncExternalStore(subscribeDownloads, getDownloadsSnapshot, getDownloadsSnapshot);
}

export function useDownloadsSummary(): DownloadsSummary {
  return useSyncExternalStore(
    subscribeDownloads,
    getDownloadsSummarySnapshot,
    getDownloadsSummarySnapshot,
  );
}

export function getProgressSnapshot(): ProgressState | null {
  return progressSnapshot;
}

export function setProgressSnapshot(next: ProgressState | null): void {
  if (
    next === progressSnapshot ||
    (next &&
      progressSnapshot &&
      next.fraction === progressSnapshot.fraction &&
      next.label === progressSnapshot.label)
  ) {
    return;
  }
  progressSnapshot = next;
  for (const listener of progressListeners) {
    listener();
  }
}

function subscribeProgress(listener: Listener): () => void {
  progressListeners.add(listener);
  return () => {
    progressListeners.delete(listener);
  };
}

export function useProgress(): ProgressState | null {
  return useSyncExternalStore(subscribeProgress, getProgressSnapshot, getProgressSnapshot);
}
