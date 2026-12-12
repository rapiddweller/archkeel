import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

export function Drawer({ side, besideTree = false, hiddenOnSmallScreen, children }: {
  side: "left" | "right"; besideTree?: boolean; hiddenOnSmallScreen: boolean; children: ReactNode;
}) {
  const left = side === "left";
  const name = left ? "Browse" : "Inspector";
  const id = left ? "architecture-tree" : "selection-details";
  const panel = useRef<HTMLElement>(null);
  const drag = useRef<{ pointer: number; x: number; width: number } | null>(null);
  const [width, setWidth] = useState<number>();
  const [actual, setActual] = useState(0);
  const [viewport, setViewport] = useState(window.innerWidth);
  const minimum = Math.min(left ? 180 : 260, Math.floor(viewport * 0.75));
  const maximum = Math.floor(viewport * (viewport <= 740 ? 0.92 : left || besideTree ? 0.4 : 0.62));
  const clamp = (value: number) => Math.min(maximum, Math.max(minimum, value));
  const direction = left ? 1 : -1;
  useLayoutEffect(() => {
    const observer = new ResizeObserver(() => {
      if (panel.current) setActual(panel.current.offsetWidth);
      setViewport(window.innerWidth);
    });
    observer.observe(document.documentElement);
    if (panel.current) observer.observe(panel.current);
    return () => observer.disconnect();
  }, []);
  return <aside ref={panel} id={id} aria-label={name}
    className={`studio-${side}${hiddenOnSmallScreen ? " studio-mobile-hidden" : ""}`}
    style={{ maxWidth: maximum, width: width === undefined ? undefined : clamp(width) }}>
    {children}
    <div role="separator" aria-label={`Resize ${name}`} aria-controls={id} aria-orientation="vertical"
      aria-valuemin={minimum} aria-valuemax={maximum} aria-valuenow={actual} aria-valuetext={`${actual} px`}
      tabIndex={0} className="studio-divider" title="Drag or use arrow keys to resize. Double-click to reset."
      onPointerDown={event => {
        if (!panel.current || !event.isPrimary || event.button !== 0 || drag.current) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { pointer: event.pointerId, x: event.clientX, width: panel.current.offsetWidth };
      }}
      onPointerMove={event => {
        const start = drag.current;
        if (start?.pointer === event.pointerId) setWidth(clamp(start.width + direction * (event.clientX - start.x)));
      }}
      onLostPointerCapture={() => { drag.current = null; }}
      onDoubleClick={() => setWidth(undefined)}
      onKeyDown={event => {
        switch (event.key) {
          case "ArrowLeft": setWidth(clamp(actual - direction * 24)); break;
          case "ArrowRight": setWidth(clamp(actual + direction * 24)); break;
          case "Home": setWidth(minimum); break;
          case "End": setWidth(maximum); break;
          case "Enter": setWidth(undefined); break;
          default: return;
        }
        event.preventDefault();
      }} />
  </aside>;
}
