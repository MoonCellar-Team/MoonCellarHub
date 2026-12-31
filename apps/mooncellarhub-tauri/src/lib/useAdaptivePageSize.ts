import { useEffect, useLayoutEffect, useState, type RefObject } from "react";

export interface AdaptivePageSizeOptions {
  /** Minimum card width in px (matches CSS minmax min track size). */
  minItemWidth: number;
  /** Horizontal gap between grid columns in px. */
  gap: number;
  /** Target number of cards per page; actual pageSize is rounded to a multiple of columns. */
  targetCount?: number;
  /** Minimum number of rows per page (default: 2). */
  minRows?: number;
  /** Maximum pageSize allowed (e.g. API take limit, default: 60). */
  maxCount?: number;
  /** Debounce delay in ms for subsequent resize updates to pageSize (default: 200). */
  debounceMs?: number;
}

export interface AdaptiveGridMetrics {
  columns: number;
  rows: number;
  pageSize: number;
}

export interface AdaptivePageSizeState {
  columns: number;
  pageSize: number;
  ready: boolean;
}

/**
 * Pure calculation for how many columns fit in `width` and the closest
 * column-aligned pageSize (always an exact multiple of `columns`) so non-final
 * pages have no trailing empty cells.
 */
export function computeAdaptiveGrid(
  width: number,
  options: {
    minItemWidth: number;
    gap: number;
    targetCount: number;
    minRows: number;
    maxCount: number;
  },
): AdaptiveGridMetrics {
  const { minItemWidth, gap, targetCount, minRows, maxCount } = options;
  const safeWidth = Math.max(0, width);
  const columns = Math.max(1, Math.floor((safeWidth + gap) / (minItemWidth + gap)));
  const maxRows = Math.max(1, Math.floor(maxCount / columns));
  const desiredRows = Math.max(minRows, Math.round(targetCount / columns));
  const rows = Math.min(desiredRows, maxRows);
  return {
    columns,
    rows,
    pageSize: columns * rows,
  };
}

/**
 * Observes a card-grid host element and returns:
 * - `columns`: live column count (updates immediately on resize for smooth grid reflow)
 * - `pageSize`: column-aligned page size (updates immediately on mount, debounced on resize)
 * - `ready`: true once the container width has been measured at least once
 */
export function useAdaptivePageSize(
  hostRef: RefObject<HTMLElement | null>,
  {
    minItemWidth,
    gap,
    targetCount = 24,
    minRows = 2,
    maxCount = 60,
    debounceMs = 200,
  }: AdaptivePageSizeOptions,
): AdaptivePageSizeState {
  const [columns, setColumns] = useState<number>(4);
  const [pageSize, setPageSize] = useState<number>(targetCount);
  const [ready, setReady] = useState<boolean>(false);

  useLayoutEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const width = el.clientWidth;
    if (width <= 0) return;

    const initial = computeAdaptiveGrid(width, {
      minItemWidth,
      gap,
      targetCount,
      minRows,
      maxCount,
    });
    setColumns(initial.columns);
    setPageSize(initial.pageSize);
    setReady(true);
  }, [hostRef, minItemWidth, gap, targetCount, minRows, maxCount]);

  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;

    let timer: ReturnType<typeof setTimeout> | null = null;
    let measured = el.clientWidth > 0;

    const applyWidth = (width: number, immediate: boolean) => {
      if (width <= 0) return;
      const next = computeAdaptiveGrid(width, {
        minItemWidth,
        gap,
        targetCount,
        minRows,
        maxCount,
      });

      setColumns((prev) => (prev === next.columns ? prev : next.columns));

      if (immediate) {
        if (timer !== null) {
          clearTimeout(timer);
          timer = null;
        }
        setPageSize((prev) => (prev === next.pageSize ? prev : next.pageSize));
        setReady(true);
        return;
      }

      if (timer !== null) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        setPageSize((prev) => (prev === next.pageSize ? prev : next.pageSize));
        setReady(true);
      }, debounceMs);
    };

    if (typeof ResizeObserver === "undefined") {
      applyWidth(el.clientWidth, true);
      return;
    }

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      const width = entry ? entry.contentRect.width : el.clientWidth;
      if (width <= 0) return;
      const immediate = !measured;
      measured = true;
      applyWidth(width, immediate);
    });

    observer.observe(el);
    return () => {
      observer.disconnect();
      if (timer !== null) clearTimeout(timer);
    };
  }, [hostRef, minItemWidth, gap, targetCount, minRows, maxCount, debounceMs]);

  return { columns, pageSize, ready };
}
