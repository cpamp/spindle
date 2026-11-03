import { cancelGitOperation, gitOperations, onGitOperationsChanged, type GitOperation, type WorkspaceChanges } from "../services/git";
import { errorMessage } from "../services/sessions";
import { ui } from "./ui.svelte";

/** What the Changes pane on screen offers the Git sidebar. It stays there, in its action queue. */
export interface ReviewControls {
  workspaceId: string;
  readonly busy: boolean;
  readonly changes: WorkspaceChanges | null | undefined;
  run: (action: "fetch" | "pull" | "push") => void;
}

/** Runtime state survives closing a Changes pane. Events trigger reads; there is no polling. */
class GitStore {
  operations = $state<GitOperation[]>([]);
  cancelling = $state<string[]>([]);
  reviewControls = $state.raw<ReviewControls | null>(null);
  private generation = 0;

  async refresh() {
    const version = ++this.generation;
    const operations = await gitOperations();
    if (version === this.generation) {
      this.operations = operations;
      this.cancelling = this.cancelling.filter((id) => operations.some((op) => op.id === id));
    }
    return operations;
  }

  async connect() {
    const stop = await onGitOperationsChanged(() => {
      void this.refresh().catch((e) => { ui.error = errorMessage(e); });
    });
    try {
      await this.refresh();
    } catch (e) {
      stop();
      throw e;
    }
    return stop;
  }

  async cancel(id: string) {
    this.cancelling = [...this.cancelling, id];
    try {
      await cancelGitOperation(id);
      await this.refresh();
    } catch (e) {
      this.cancelling = this.cancelling.filter((value) => value !== id);
      ui.error = errorMessage(e);
    }
  }
}

export const gitStore = new GitStore();
