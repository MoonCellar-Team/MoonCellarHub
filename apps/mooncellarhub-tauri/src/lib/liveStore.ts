import { useSyncExternalStore } from "react";
import type { DownloadTask } from "../types";

export interface ProgressState {
  fraction: number;
  label: string;
}

type Listener = () => void;

let downloadsSnapshot: DownloadTask[] = [];
const downloadListeners = new Set<Listener>();

let progressSnapshot: ProgressState | null = null;
const progressListeners = new Set<Listener>();

export function getDownloadsSnapshot(): DownloadTask[] {
  return downloadsSnapshot;
}

export function setDownloadsSnapshot(next: DownloadTask[]): void {
  if (next === downloadsSnapshot) return;
  downloadsSnapshot = next;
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
