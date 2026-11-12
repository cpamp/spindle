// The drag in progress. Pointer events, not HTML5 drag and drop: pointer capture keeps the terminals
// from seeing the mouse, and it doesn't depend on how a webview treats native drags.

import { treeStore } from "../../state/tree.svelte";
import { ui } from "../../state/ui.svelte";
import { dropTargetAt, type DockSource, type DropTarget } from "./dock";

/** Travel before a press becomes a drag, so clicks still work. */
const THRESHOLD_PX = 5;

class DockDrag {
  /** The pane area, set by `PaneGrid`. */
  grid: HTMLElement | null = null;
  active = $state<{ source: DockSource; label: string; x: number; y: number } | null>(null);
  target = $state<DropTarget | null>(null);

  /** Call on pointerdown. Nothing visible happens until the pointer has moved. */
  begin(event: PointerEvent, source: DockSource, label: string): void {
    if (event.button !== 0) return;
    const handle = event.currentTarget as HTMLElement;
    const { pointerId, clientX: startX, clientY: startY } = event;

    const update = (x: number, y: number) => {
      if (!this.active) return;
      this.active.x = x;
      this.active.y = y;
      const box = this.grid?.getBoundingClientRect();
      this.target = box ? dropTargetAt(ui.layout, source, x - box.left, y - box.top, box.width, box.height, treeStore.placeOf) : null;
    };
    const move = (e: PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      if (!this.active) {
        if (Math.hypot(e.clientX - startX, e.clientY - startY) < THRESHOLD_PX) return;
        handle.setPointerCapture(pointerId);
        handle.style.cursor = "grabbing";
        document.body.style.userSelect = "none";
        this.active = { source, label, x: e.clientX, y: e.clientY };
      }
      update(e.clientX, e.clientY);
    };
    const finish = (drop: boolean) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key, { capture: true });
      handle.removeEventListener("lostpointercapture", cancel);
      if (!this.active) return;
      if (drop && this.target) ui.dock(source, this.target);
      this.active = null;
      this.target = null;
      handle.style.cursor = "";
      document.body.style.userSelect = "";
      if (handle.hasPointerCapture(pointerId)) handle.releasePointerCapture(pointerId);
      swallowNextClick();
    };
    const up = (e: PointerEvent) => {
      if (e.pointerId === pointerId) finish(true);
    };
    const cancel = () => finish(false);
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !this.active) return;
      e.preventDefault();
      e.stopPropagation();
      finish(false);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", key, { capture: true });
    handle.addEventListener("lostpointercapture", cancel);
  }
}

/** The click that ends a drag isn't a click on whatever it was dragged from. */
function swallowNextClick(): void {
  const swallow = (e: MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
  };
  window.addEventListener("click", swallow, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 50);
}

export const dockDrag = new DockDrag();
