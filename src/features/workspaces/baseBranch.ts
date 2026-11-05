import type { Repository } from "../../services/git";

/** The branch a new worktree starts from: the project's default while it still exists, else the checked-out one. */
export function baseBranch(repo: Pick<Repository, "branches" | "currentBranch">, projectDefault: string | null | undefined): string {
  return projectDefault && repo.branches.includes(projectDefault) ? projectDefault : (repo.currentBranch ?? "");
}
