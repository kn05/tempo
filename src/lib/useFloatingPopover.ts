import { useCallback, useLayoutEffect, useState, type RefObject } from "react";

export interface FloatingPopoverLayout {
  top?: number;
  bottom?: number;
  left: number;
  maxHeight: number;
  placement: "bottom" | "top";
}

interface UseFloatingPopoverOptions {
  open: boolean;
  triggerRef: RefObject<HTMLElement | null>;
  popoverRef: RefObject<HTMLElement | null>;
  preferredWidth: number;
  preferredMaxHeight?: number;
  align?: "left" | "right";
  gap?: number;
  viewportPadding?: number;
}

const DEFAULT_MAX_HEIGHT = 320;
const MIN_COMFORTABLE_HEIGHT = 220;

export function useFloatingPopover({
  open,
  triggerRef,
  popoverRef,
  preferredWidth,
  preferredMaxHeight = DEFAULT_MAX_HEIGHT,
  align = "right",
  gap = 6,
  viewportPadding = 12,
}: UseFloatingPopoverOptions): FloatingPopoverLayout | null {
  const [layout, setLayout] = useState<FloatingPopoverLayout | null>(null);

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;

    const rect = trigger.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    const measuredWidth = popoverRef.current?.offsetWidth || preferredWidth;
    const effectiveWidth = Math.min(measuredWidth, Math.max(200, vw - viewportPadding * 2));

    let left = align === "right" ? rect.right - effectiveWidth : rect.left;
    const maxLeft = Math.max(viewportPadding, vw - effectiveWidth - viewportPadding);
    left = Math.min(Math.max(viewportPadding, left), maxLeft);

    const spaceBelow = Math.max(0, vh - rect.bottom - gap - viewportPadding);
    const spaceAbove = Math.max(0, rect.top - gap - viewportPadding);

    const openUpward = spaceBelow < MIN_COMFORTABLE_HEIGHT && spaceAbove > spaceBelow;
    const availableHeight = openUpward ? spaceAbove : spaceBelow;
    const maxHeight = Math.max(140, Math.min(preferredMaxHeight, availableHeight));

    if (openUpward) {
      setLayout({
        bottom: Math.round(Math.max(viewportPadding, vh - rect.top + gap)),
        left: Math.round(left),
        maxHeight: Math.round(maxHeight),
        placement: "top",
      });
    } else {
      setLayout({
        top: Math.round(Math.max(viewportPadding, rect.bottom + gap)),
        left: Math.round(left),
        maxHeight: Math.round(maxHeight),
        placement: "bottom",
      });
    }
  }, [triggerRef, popoverRef, preferredWidth, preferredMaxHeight, align, gap, viewportPadding]);

  useLayoutEffect(() => {
    if (!open) {
      setLayout(null);
      return;
    }

    updatePosition();
    const rafId = window.requestAnimationFrame(updatePosition);

    const handleReposition = () => updatePosition();
    window.addEventListener("resize", handleReposition);
    window.addEventListener("scroll", handleReposition, true);

    return () => {
      window.cancelAnimationFrame(rafId);
      window.removeEventListener("resize", handleReposition);
      window.removeEventListener("scroll", handleReposition, true);
    };
  }, [open, updatePosition]);

  return layout;
}
