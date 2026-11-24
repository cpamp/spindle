// The display name of what a pane is locked to, for its button and menu.

import type { Tree } from "../../services/projects";
import type { PaneLock } from "./layout";

export function lockName(tree: Tree, lock: PaneLock): string | undefined {
  const list = { agent: tree.agents, workspace: tree.workspaces, feature: tree.features, repo: tree.repos, project: tree.projects }[lock.scope];
  return list.find((item) => item.id === lock.id)?.name;
}
