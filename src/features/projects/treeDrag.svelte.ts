// Dragging repos and workspaces within the sidebar tree: into or out of projects and features.
// Pointer events like the pane drag (`dockDrag`), for the same reasons. Drop zones are elements
// with `data-drop` (the nearest one under the pointer wins), so a whole subtree accepts a drop.

import type { Repo, Workspace } from "../../services/projects";

export type TreeDragSource = { kind: "repo"; repo: Repo } | { kind: "workspace"; workspace: Workspace };

/** `project:<id>`, `feature:<id>`, `repo:<id>`, or `top` (outside any project). */
export type DropKey = string;

const THRESHOLD_PX = 5;

class TreeDrag {
  active = $state<{ source: TreeDragSource; label: string; x: number; y: number } | null>(null);
  /** The zone under the pointer, if `accepts` allows dropping there. */
  target = $state<DropKey | null>(null);

  /** Call on pointerdown. Nothing visible happens until the pointer has moved. */
  begin(
    event: PointerEvent,
    source: TreeDragSource,
    label: string,
    accepts: (source: TreeDragSource, key: DropKey) => boolean,
    drop: (source: TreeDragSource, key: DropKey) => void,
  ): void {
    if (event.button !== 0) return;
    const handle = event.currentTarget as HTMLElement;
    const { pointerId, clientX: startX, clientY: startY } = event;

    const move = (e: PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      if (!this.active) {
        if (Math.hypot(e.clientX - startX, e.clientY - startY) < THRESHOLD_PX) return;
        handle.setPointerCapture(pointerId);
        document.body.style.userSelect = "none";
        this.active = { source, label, x: e.clientX, y: e.clientY };
      }
      this.active.x = e.clientX;
      this.active.y = e.clientY;
      const zone = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-drop]");
      const key = zone?.dataset.drop ?? null;
      this.target = key !== null && accepts(source, key) ? key : null;
    };
    const finish = (dropped: boolean) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key, { capture: true });
      handle.removeEventListener("lostpointercapture", cancel);
      if (!this.active) return;
      const target = this.target;
      this.active = null;
      this.target = null;
      document.body.style.userSelect = "";
      if (handle.hasPointerCapture(pointerId)) handle.releasePointerCapture(pointerId);
      swallowNextClick();
      if (dropped && target !== null) drop(source, target);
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

export const treeDrag = new TreeDrag();
