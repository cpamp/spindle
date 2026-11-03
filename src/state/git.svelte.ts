import { cancelGitOperation, gitOperations, onGitOperationsChanged, type GitOperation, type WorkspaceChanges } from "../services/git";
import { errorMessage } from "../services/sessions";
import { ui } from "./ui.svelte";

/** What the Changes pane on screen offers the Git sidebar. It stays there, in its action queue. */
export interface ReviewControls {
  workspaceId: string;
  readonly busy: boolean;
  readonly changes: WorkspaceChanges | null | undefined;
  run: (action: "pull" | "push") => void;
}

/** Runtime state survives closing a Changes pane. Events trigger reads; there is no polling. */
class GitStore {
  operations = $state<GitOperation[]>([]);
  cancelling = $state<string[]>([]);
  reviewControls = $state.raw<ReviewControls | null>(null);
  /** The last action's success, shown in the status bar. */
  note = $state<string | null>(null);
  private noteTimer: ReturnType<typeof setTimeout> | undefined;
  private generation = 0;

  /** A success is old news soon, unlike a failure, which stays until dismissed. */
  showNote(text: string) {
    clearTimeout(this.noteTimer);
    this.note = text;
    this.noteTimer = setTimeout(() => (this.note = null), 8000);
  }

  clearNote() {
    clearTimeout(this.noteTimer);
    this.note = null;
  }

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
