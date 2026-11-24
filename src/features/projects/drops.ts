// What dropping a dragged repo or workspace on a sidebar zone does (see `treeDrag.svelte.ts`).

import type { Feature, Repo, Tree } from "../../services/projects";
import type { DropKey, TreeDragSource } from "./treeDrag.svelte";

export type TreeDrop =
  /** Into a project, or to the top level with null. */
  | { kind: "move-repo"; repoId: string; projectId: string | null }
  /** Asks first: it may create a branch and a worktree. */
  | { kind: "add-to-feature"; feature: Feature; repo: Repo }
  /** Into a feature of the repo's project, or back under the repo with null. */
  | { kind: "set-feature"; workspaceId: string; featureId: string | null };

export function dropAction(tree: Tree, source: TreeDragSource, key: DropKey): TreeDrop | null {
  const [kind, id] = key === "top" ? ["top", null] : [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
  if (source.kind === "repo") {
    const { repo } = source;
    switch (kind) {
      case "top":
        return repo.projectId ? { kind: "move-repo", repoId: repo.id, projectId: null } : null;
      case "project":
        return repo.projectId !== id ? { kind: "move-repo", repoId: repo.id, projectId: id } : null;
      case "repo": {
        // Dropped among other repos: join theirs.
        const other = tree.repos.find((r) => r.id === id);
        if (!other || other.id === repo.id) return null;
        return dropAction(tree, source, other.projectId ? `project:${other.projectId}` : "top");
      }
      case "feature": {
        const feature = tree.features.find((f) => f.id === id);
        if (!feature || feature.projectId !== repo.projectId) return null;
        const joined = tree.workspaces.some((w) => w.repoId === repo.id && w.featureId === feature.id);
        return joined ? null : { kind: "add-to-feature", feature, repo };
      }
    }
    return null;
  }
  const { workspace } = source;
  const repo = tree.repos.find((r) => r.id === workspace.repoId);
  if (!repo || workspace.kind === "feature") return null;
  if (kind === "feature") {
    const feature = tree.features.find((f) => f.id === id);
    if (!feature || feature.projectId !== repo.projectId || workspace.featureId === feature.id) return null;
    return { kind: "set-feature", workspaceId: workspace.id, featureId: feature.id };
  }
  if (kind === "repo" && id === repo.id && workspace.featureId) {
    return { kind: "set-feature", workspaceId: workspace.id, featureId: null };
  }
  return null;
}
