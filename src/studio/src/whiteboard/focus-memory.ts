import { useEffect, useRef, type RefObject } from "react";
import type { WhiteboardProps } from "../workspace/contracts.js";

export function captureWhiteboardFocusSelector(root: HTMLElement): string | null {
  if (typeof document === "undefined" || !(document.activeElement instanceof HTMLElement)) return null;
  const active = document.activeElement;
  if (!root.contains(active)) return null;
  const node = active.closest<HTMLElement>(".react-flow__node[data-id]");
  if (node?.dataset.id) {
    const role = active.classList.contains("ak-card-open")
      ? ".ak-card-open"
      : active.classList.contains("ak-card-expand") || active.classList.contains("ak-group-toggle")
        ? ".ak-card-expand, .ak-group-toggle"
        : active.classList.contains("ak-wb-group-name")
          ? ".ak-wb-group-name"
          : ".ak-wb-card-button, .ak-wb-group-name";
    return `.react-flow__node[data-id="${CSS.escape(node.dataset.id)}"] :is(${role})`;
  }
  const tile = active.closest<HTMLElement>(".ak-folder-tile[data-id]");
  if (tile?.dataset.id) return `.ak-folder-tile[data-id="${CSS.escape(tile.dataset.id)}"]`;
  const folder = active.closest<HTMLElement>("details.ak-folder[data-path]");
  if (folder?.dataset.path && active.tagName === "SUMMARY") {
    return `details.ak-folder[data-path="${CSS.escape(folder.dataset.path)}"] > summary`;
  }
  const label = active.getAttribute("aria-label");
  if (!label) return null;
  return `[aria-label="${CSS.escape(label)}"]`;
}

export function restoreWhiteboardFocus(root: HTMLElement | null, selector: string | null): void {
  if (!root || !selector || typeof requestAnimationFrame === "undefined") return;
  let attempts = 0;
  const apply = () => {
    const el = root.querySelector<HTMLElement>(selector);
    if (el && el.offsetParent !== null) {
      el.focus({ preventScroll: true });
      return;
    }
    if (++attempts < 12) requestAnimationFrame(apply);
  };
  requestAnimationFrame(apply);
}

/** Capture and restore keyboard focus inside the Whiteboard presentation root for browser history jumps. */
export function useWhiteboardFocusMemory(
  rootRef: RefObject<HTMLElement | null>,
  exploreView: WhiteboardProps["exploreView"],
): void {
  const appliedTokenRef = useRef(0);

  useEffect(() => {
    const root = rootRef.current;
    if (!root || !exploreView) return;
    const onFocusIn = () => {
      const selector = captureWhiteboardFocusSelector(root);
      if (selector) exploreView.recordFocusTarget(selector);
    };
    root.addEventListener("focusin", onFocusIn);
    return () => root.removeEventListener("focusin", onFocusIn);
  }, [exploreView, rootRef]);

  useEffect(() => {
    const token = exploreView?.restoreFocusToken ?? 0;
    const target = exploreView?.restoredFocusTarget ?? null;
    if (!token || !target || token === appliedTokenRef.current) return;
    appliedTokenRef.current = token;
    restoreWhiteboardFocus(rootRef.current, target);
  }, [exploreView?.restoreFocusToken, exploreView?.restoredFocusTarget, rootRef]);
}
