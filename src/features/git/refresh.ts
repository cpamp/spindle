// When Git views refresh, besides selection and their own Refresh button (D34, D47). No timer.

import { onWorkspaceChanged } from "../../services/git";

/** Runs `action` once after a burst of triggers: several agents can finish at about the same time. */
export function coalesce(action: () => void, delayMs = 250): { trigger: () => void; cancel: () => void } {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => clearTimeout(timer);
  return {
    cancel,
    trigger: () => {
      cancel();
      timer = setTimeout(action, delayMs);
    },
  };
}

const watchers = new Set<{ workspaceId: string; refresh: () => void }>();

/** Refreshes every view of a workspace, so the Git panel and a Changes pane never disagree. */
export function refreshWorkspace(workspaceId: string): void {
  for (const watcher of watchers) if (watcher.workspaceId === workspaceId) watcher.refresh();
}

/** Refreshes on window focus, `refreshWorkspace`, and when an agent here finishes a turn. */
export function watchWorkspace(workspaceId: string, refresh: () => void): () => void {
  const watcher = { workspaceId, refresh };
  watchers.add(watcher);
  const burst = coalesce(refresh);
  const unlisten = onWorkspaceChanged((id) => {
    if (id === workspaceId) burst.trigger();
  });
  window.addEventListener("focus", refresh);
  return () => {
    watchers.delete(watcher);
    burst.cancel();
    window.removeEventListener("focus", refresh);
    void unlisten.then((f) => f());
  };
}
