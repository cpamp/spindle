import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GitOperation } from "../services/git";

const api = vi.hoisted(() => ({ list: vi.fn(), cancel: vi.fn(), listen: vi.fn() }));
vi.mock("../services/git", () => ({
  gitOperations: api.list,
  cancelGitOperation: api.cancel,
  onGitOperationsChanged: api.listen,
}));
vi.mock("./ui.svelte", () => ({ ui: { error: null } }));
import { gitStore } from "./git.svelte";
import { ui } from "./ui.svelte";

const operation: GitOperation = { id: "first", workspaceId: "w", workspaceName: "Repo", path: "/repo", action: "Fetch" };

beforeEach(() => {
  vi.resetAllMocks();
  gitStore.operations = [];
  gitStore.cancelling = [];
  gitStore.clearNote();
  ui.error = null;
});

describe("success notes", () => {
  it("fades after a while, and a newer note gets its full time", () => {
    vi.useFakeTimers();
    try {
      gitStore.showNote("Pushed.");
      vi.advanceTimersByTime(5000);
      gitStore.showNote("Pulled.");
      vi.advanceTimersByTime(5000);
      expect(gitStore.note).toBe("Pulled.");
      vi.advanceTimersByTime(3000);
      expect(gitStore.note).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("running Git actions", () => {
  it("doesn't restore a finished action from an older response", async () => {
    let resolve!: (value: GitOperation[]) => void;
    api.list.mockImplementationOnce(() => new Promise<GitOperation[]>((done) => { resolve = done; }));
    const old = gitStore.refresh();
    api.list.mockResolvedValueOnce([]);
    await gitStore.refresh();
    resolve([operation]);
    await old;
    expect(gitStore.operations).toEqual([]);
  });

  it("keeps cancellation pending until the backend releases the action", async () => {
    api.cancel.mockResolvedValue(undefined);
    api.list.mockResolvedValueOnce([operation]);
    await gitStore.cancel(operation.id);
    expect(api.cancel).toHaveBeenCalledWith("first");
    expect(gitStore.cancelling).toEqual(["first"]);
    api.list.mockResolvedValueOnce([]);
    await gitStore.refresh();
    expect(gitStore.cancelling).toEqual([]);
  });

  it("reports a failed cancellation and allows retry", async () => {
    api.cancel.mockRejectedValue("couldn't cancel");
    await gitStore.cancel(operation.id);
    expect(ui.error).toBe("couldn't cancel");
    expect(gitStore.cancelling).toEqual([]);
  });

  it("subscribes before loading and refreshes on lifecycle events", async () => {
    const stop = vi.fn();
    let changed!: () => void;
    api.listen.mockImplementation(async (handler: () => void) => { changed = handler; return stop; });
    api.list.mockResolvedValue([operation]);
    const disconnect = await gitStore.connect();
    expect(gitStore.operations).toEqual([operation]);
    api.list.mockResolvedValue([]);
    changed();
    await vi.waitFor(() => expect(gitStore.operations).toEqual([]));
    disconnect();
    expect(stop).toHaveBeenCalledOnce();
  });
});
