import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function artworkSrc(path: string | undefined | null, rev = 0): string | undefined {
  if (!path) return undefined;
  if (path.startsWith("data:") || path.startsWith("http://") || path.startsWith("https://")) {
    return path;
  }
  if (!isTauriRuntime()) {
    return path;
  }
  const url = convertFileSrc(path, "mchart");
  return rev > 0 ? `${url}?v=${rev}` : url;
}

export async function invokeOrFallback<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  fallback: () => T | Promise<T>,
): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(cmd, args);
  }
  return fallback();
}
