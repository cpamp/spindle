// The Changes pane's own copy of what's staged. Clicks change it at once and queue the Git work, so
// staging never waits for Git, never disables a row and never drops a click. Git's answers replace
// the copy as they come (`accept`); the lists only jump back if an action failed.
//
// One Git call runs at a time, because Git allows one index writer (`index.lock`). Clicks made
// meanwhile wait in `queue`, and file clicks next to each other there go to Git as one call.

import { setIndexText, stageAll, stagePaths, unstageAll, unstagePaths, type FileChange, type WorkspaceChanges } from "../../services/git";
import { errorMessage } from "../../services/sessions";
import { pathsOf } from "./actions";
import { applyOverlays, listsOf, netPaths, type Lists, type Op, type Overlay } from "./staging";

type Task =
  | { kind: "paths"; op: Op; paths: string[]; epoch: number }
  | { kind: "all"; op: Op; epoch: number }
  | {
      kind: "text";
      path: string;
      text: string;
      /** The hash of the index copy `text` was worked out from, or the call before this one's answer. */
      expected: string | null | Promise<string | undefined>;
      epoch: number;
      done: (hash: string | undefined) => void;
    };

export class StagingModel {
  /** Git's last answer. `undefined` until the first; `null` means not a Git repository. */
  snapshot = $state.raw<WorkspaceChanges | null | undefined>(undefined);
  /** By path; replaced, never changed in place. */
  private overlays = $state.raw<Record<string, Overlay>>({});
  private all = $state.raw<{ op: Op; epoch: number } | null>(null);
  /** What the lists show: Git's answer with clicks it doesn't have yet on top. */
  readonly lists: Lists = $derived(this.snapshot ? applyOverlays(listsOf(this.snapshot), Object.values(this.overlays), this.all) : { staged: [], unstaged: [] });

  private epoch = 0;
  /** Every click up to this epoch has finished in Git, successfully or not. */
  private done = 0;
  private queue: Task[] = [];
  private running = false;
  private waiters: (() => void)[] = [];

  constructor(
    private readonly workspaceId: string,
    private readonly events: {
      /** An action failed; Git's own reason. */
      failed: (message: string) => void;
      /** The queue emptied: time to read Git again. */
      settled: () => void;
    },
  ) {}

  /** Call when starting a read of Git, and pass the result to `accept` with its answer. */
  mark(): number {
    return this.done;
  }

  /** Git's answer to a read started at `seen`: clicks it already reflects stop being drawn over it. */
  accept(snapshot: WorkspaceChanges | null, seen: number) {
    this.snapshot = snapshot;
    this.drop((epoch) => epoch <= seen);
  }

  stage(file: FileChange) {
    this.click("stage", file);
  }

  unstage(file: FileChange) {
    this.click("unstage", file);
  }

  stageAll() {
    this.bulk("stage");
  }

  unstageAll() {
    this.bulk("unstage");
  }

  /**
   * Stages `text` as the whole of the file: some of its lines moved (`op` says which way). Resolves
   * to the new index copy's hash, for the next change to the same file, or undefined if it failed.
   */
  setText(file: FileChange, op: Op, text: string, expected: string | null | Promise<string | undefined>): Promise<string | undefined> {
    const epoch = ++this.epoch;
    this.overlay({ op, file, lines: true, epoch });
    return new Promise((done) => {
      this.enqueue({ kind: "text", path: file.path, text, expected, epoch, done });
    });
  }

  /** Resolves when every click so far has finished in Git. */
  idle(): Promise<void> {
    if (!this.running && this.queue.length === 0) return Promise.resolve();
    return new Promise((resolve) => this.waiters.push(resolve));
  }

  /** True while clicks are still on their way to Git. */
  get pending(): boolean {
    return this.running || this.queue.length > 0;
  }

  private click(op: Op, file: FileChange) {
    const epoch = ++this.epoch;
    this.overlay({ op, file, lines: false, epoch });
    this.enqueue({ kind: "paths", op, paths: pathsOf(file), epoch });
  }

  private bulk(op: Op) {
    const epoch = ++this.epoch;
    this.all = { op, epoch };
    // Everything before it is covered by it now.
    this.drop((e) => e < epoch, false);
    this.enqueue({ kind: "all", op, epoch });
  }

  private overlay(overlay: Overlay) {
    this.overlays = { ...this.overlays, [overlay.file.path]: overlay };
  }

  private drop(stale: (epoch: number) => boolean, includeAll = true) {
    const kept = Object.entries(this.overlays).filter(([, overlay]) => !stale(overlay.epoch));
    if (kept.length !== Object.keys(this.overlays).length) this.overlays = Object.fromEntries(kept);
    if (includeAll && this.all && stale(this.all.epoch)) this.all = null;
  }

  private enqueue(task: Task) {
    this.queue.push(task);
    void this.flush();
  }

  private async flush() {
    if (this.running) return;
    this.running = true;
    try {
      while (this.queue.length) await this.run(this.take());
    } finally {
      this.running = false;
      this.events.settled();
      for (const resolve of this.waiters.splice(0)) resolve();
    }
  }

  /** The next task, with file clicks right after it merged in. */
  private take(): Task[] {
    const first = this.queue.shift()!;
    if (first.kind !== "paths") return [first];
    const batch: Task[] = [first];
    while (this.queue[0]?.kind === "paths") batch.push(this.queue.shift()!);
    return batch;
  }

  private async run(batch: Task[]) {
    const last = Math.max(...batch.map((task) => task.epoch));
    const first = Math.min(...batch.map((task) => task.epoch));
    const task = batch[0]!;
    try {
      if (task.kind === "all") {
        await (task.op === "stage" ? stageAll : unstageAll)(this.workspaceId);
      } else if (task.kind === "text") {
        const expected = await task.expected;
        // `undefined`: the change before this one failed, so this one is based on a wrong copy.
        if (expected === undefined) throw new Error("An earlier change to this file failed, so this one wasn't staged.");
        task.done(await setIndexText(this.workspaceId, task.path, task.text, expected));
      } else {
        const { stage, unstage } = netPaths(batch.map((t) => t as Extract<Task, { kind: "paths" }>));
        if (unstage.length) await unstagePaths(this.workspaceId, unstage);
        if (stage.length) await stagePaths(this.workspaceId, stage);
      }
    } catch (e) {
      if (task.kind === "text") task.done(undefined);
      // Git's lists come back with the next read; until then, stop drawing what didn't happen.
      this.drop((epoch) => epoch >= first && epoch <= last);
      this.events.failed(errorMessage(e));
    } finally {
      this.done = last;
    }
  }
}
