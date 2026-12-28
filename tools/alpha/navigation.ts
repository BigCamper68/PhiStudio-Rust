// The first contact owns navigation across both grids. A pinch consumes
// all remaining contacts, including a finger left after the primary lifts.
export type ViewControls = {
  beat: number;
  zoom: number;
  speed: number;
  busy: boolean;
  pause: () => () => void;
  scale: (zoom: number, beat?: number) => void;
  seek: (beat: number) => void;
};
type Config = { get: () => ViewControls; cancel?: () => void; start?: (resume: () => void) => void };
const clamp = (zoom: number) => Math.min(32, Math.max(2, zoom));

export function navigation(node: HTMLElement, config: Config) {
  const preview = !config.cancel;
  const points = new Map<number, PointerEvent>();
  const pair = () => {
    const [a, b] = points.values();
    return {
      y: (a.clientY + b.clientY) / 2,
      distance: Math.max(12, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)),
    };
  };
  let pinch: { anchor: number; zoom: number; distance: number } | undefined;
  let owned = false;
  let resume: (() => void) | undefined;
  let drag: { x: number; y: number; last: number; vertical?: boolean } | undefined;
  const height = () => node.getBoundingClientRect().height || 1;
  const offset = (y: number) => 0.845 - (y - node.getBoundingClientRect().top) / height();
  function start(e: PointerEvent) {
    const c = config.get();
    if (owned || !e.isPrimary || e.button !== 0 || c.busy) return;
    owned = true;
    points.set(e.pointerId, e);
    resume = c.pause();
    config.start?.(resume);
    if (preview) {
      node.setPointerCapture(e.pointerId);
      drag = { x: e.clientX, y: e.clientY, last: e.clientY };
    }
    window.addEventListener('pointerdown', extra, true);
    window.addEventListener('pointermove', move, true);
    window.addEventListener('pointerup', end, true);
    window.addEventListener('pointercancel', end, true);
    window.addEventListener('lostpointercapture', end, true);
  }
  function extra(e: PointerEvent) {
    if (!owned || e.pointerType !== 'touch' || points.has(e.pointerId)) return;
    e.stopPropagation();
    node.setPointerCapture(e.pointerId);
    points.set(e.pointerId, e);
    if (points.size === 2) {
      const c = config.get(),
        p = pair();
      pinch = { anchor: c.beat + offset(p.y) * c.zoom, zoom: c.zoom, distance: p.distance };
      config.cancel?.();
      drag = undefined;
    }
  }
  function move(e: PointerEvent) {
    if (!points.has(e.pointerId)) return;
    points.set(e.pointerId, e);
    const c = config.get();
    if (pinch) {
      e.stopPropagation();
      if (points.size !== 2) return;
      const p = pair(),
        zoom = clamp((pinch.zoom * pinch.distance) / p.distance);
      c.scale(zoom, preview ? undefined : pinch.anchor - offset(p.y) * zoom);
    } else if (drag) {
      const dx = e.clientX - drag.x,
        dy = e.clientY - drag.y;
      if (drag.vertical === undefined && Math.hypot(dx, dy) > 8) drag.vertical = Math.abs(dy) >= Math.abs(dx);
      if (drag.vertical) {
        c.seek(c.beat + ((e.clientY - drag.last) * c.speed * c.zoom) / height());
        drag.last = e.clientY;
      }
    }
  }
  function end(e: PointerEvent) {
    if (!points.has(e.pointerId)) return;
    if (e.type !== 'pointerup') resume = undefined;
    if (pinch) e.stopPropagation();
    if (drag && e.type === 'pointerup') move(e);
    points.delete(e.pointerId);
    if (points.size === 0) {
      if (pinch || preview) resume?.();
      cleanup();
    }
  }
  function cleanup() {
    points.clear();
    pinch = undefined;
    drag = undefined;
    resume = undefined;
    owned = false;
    window.removeEventListener('pointerdown', extra, true);
    window.removeEventListener('pointermove', move, true);
    window.removeEventListener('pointerup', end, true);
    window.removeEventListener('pointercancel', end, true);
    window.removeEventListener('lostpointercapture', end, true);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    const c = config.get();
    if (owned || c.busy) return;
    const dy = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? height() : 1);
    const resume = c.pause();
    if (e.ctrlKey || e.metaKey) {
      const zoom = clamp(c.zoom * Math.exp(dy * 0.003));
      c.scale(zoom, preview ? undefined : c.beat + offset(e.clientY) * (c.zoom - zoom));
    } else c.seek(c.beat - (dy * c.speed * c.zoom) / height());
    resume();
  }
  node.addEventListener('pointerdown', start, true);
  node.addEventListener('wheel', wheel, { passive: false });
  return {
    destroy() {
      cleanup();
      node.removeEventListener('pointerdown', start, true);
      node.removeEventListener('wheel', wheel);
    },
  };
}
