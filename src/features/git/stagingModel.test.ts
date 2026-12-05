import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileChange, WorkspaceChanges } from "../../services/git";

// Each Git call waits until the test lets it finish, so the queue can be watched in between.
const calls: { name: string; args: unknown[]; finish: (error?: Error, value?: unknown) => void }[] = [];
const call = (name: string) => (...args: unknown[]) =>
  new Promise((resolve, reject) => {
    calls.push({ name, args: args.slice(1), finish: (error, value) => (error ? reject(error) : resolve(value)) });
  });
vi.mock("../../services/git", () => ({
  stagePaths: call("stage"),
  unstagePaths: call("unstage"),
  stageAll: call("stageAll"),
  unstageAll: call("unstageAll"),
  setIndexText: call("setText"),
}));
vi.mock("../../services/sessions", () => ({ errorMessage: (e: unknown) => String((e as Error).message ?? e) }));

const { StagingModel } = await import("./stagingModel.svelte");

const file = (path: string, status = "M"): FileChange => ({ status, path, originalPath: null, added: 1, deleted: 0, binary: false });
const changes = (staged: FileChange[], unstaged: FileChange[]): WorkspaceChanges => ({
  repoRoot: "/repo",
  branch: "main",
  head: "abc",
  upstream: null,
  ahead: null,
  behind: null,
  staged,
  totalStaged: staged.length,
  unstaged,
  totalUnstaged: unstaged.length,
  conflicts: false,
});
const paths = (files: FileChange[]) => files.map((f) => f.path);
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

let failures: string[];
let settled: number;
const model = () =>
  new StagingModel("w", {
    failed: (reason) => failures.push(reason),
    settled: () => settled++,
  });

beforeEach(() => {
  calls.length = 0;
  failures = [];
  settled = 0;
});

describe("StagingModel", () => {
  it("shows a click at once and batches the clicks made while Git works", async () => {
    const m = model();
    m.accept(changes([], [file("a"), file("b"), file("c")]), m.mark());
    m.stage(file("a"));
    expect(paths(m.lists.staged)).toEqual(["a"]);
    expect(calls.map((c) => c.name)).toEqual(["stage"]);
    // While `a` is with Git, three more clicks arrive.
    m.stage(file("b"));
    m.stage(file("c"));
    m.unstage(file("a"));
    expect(paths(m.lists.unstaged)).toEqual(["a"]);
    expect(paths(m.lists.staged)).toEqual(["b", "c"]);
    calls[0]!.finish();
    await tick();
    // One call each way for all of them.
    expect(calls.slice(1).map((c) => [c.name, c.args[0]])).toEqual([["unstage", ["a"]]]);
    calls[1]!.finish();
    await tick();
    expect(calls.slice(2).map((c) => [c.name, c.args[0]])).toEqual([["stage", ["b", "c"]]]);
    calls[2]!.finish();
    await tick();
    expect(settled).toBe(1);
    expect(m.pending).toBe(false);
  });

  it("keeps drawing a click over a read that started before Git had it", async () => {
    const m = model();
    m.accept(changes([], [file("a")]), m.mark());
    m.stage(file("a"));
    const before = m.mark();
    calls[0]!.finish();
    await tick();
    // An answer to a read started before the stage finished still has `a` unstaged.
    m.accept(changes([], [file("a")]), before);
    expect(paths(m.lists.staged)).toEqual(["a"]);
    // A read started after it is trusted.
    m.accept(changes([file("a")], []), m.mark());
    expect(paths(m.lists.staged)).toEqual(["a"]);
    m.accept(changes([], [file("a")]), m.mark());
    expect(paths(m.lists.staged)).toEqual([]);
  });

  it("puts a failed click back and reports Git's reason", async () => {
    const m = model();
    m.accept(changes([], [file("a"), file("b")]), m.mark());
    m.stage(file("a"));
    m.stage(file("b"));
    calls[0]!.finish(new Error("index.lock exists"));
    await tick();
    expect(failures).toEqual(["index.lock exists"]);
    expect(paths(m.lists.unstaged)).toEqual(["a"]);
    // `b` went in the next call and is still drawn as staged.
    expect(paths(m.lists.staged)).toEqual(["b"]);
  });

  it("stages all in order with the clicks around it", async () => {
    const m = model();
    m.accept(changes([file("s")], [file("a"), file("u", "U")]), m.mark());
    m.unstage(file("s"));
    m.stageAll();
    expect(paths(m.lists.staged)).toEqual(["a", "s"]);
    expect(paths(m.lists.unstaged)).toEqual(["u"]);
    calls[0]!.finish();
    await tick();
    expect(calls[1]!.name).toBe("stageAll");
    calls[1]!.finish();
    await m.idle();
  });

  it("chains line changes to one file on the hash the one before returned", async () => {
    const m = model();
    m.accept(changes([], [file("a")]), m.mark());
    const first = m.setText(file("a"), "stage", "one\n", "h0");
    const second = m.setText(file("a"), "stage", "one\ntwo\n", first);
    // Some lines moved: the file is on both sides.
    expect(paths(m.lists.staged)).toEqual(["a"]);
    expect(paths(m.lists.unstaged)).toEqual(["a"]);
    await tick();
    expect(calls[0]!.args).toEqual(["a", "one\n", "h0"]);
    calls[0]!.finish(undefined, "h1");
    await tick();
    expect(calls[1]!.args).toEqual(["a", "one\ntwo\n", "h1"]);
    calls[1]!.finish(undefined, "h2");
    expect(await second).toBe("h2");
  });

  it("doesn't send a line change based on one that failed", async () => {
    const m = model();
    m.accept(changes([], [file("a")]), m.mark());
    const first = m.setText(file("a"), "stage", "one\n", "h0");
    const second = m.setText(file("a"), "stage", "one\ntwo\n", first);
    await tick();
    calls[0]!.finish(new Error("changed since"));
    expect(await second).toBeUndefined();
    expect(calls).toHaveLength(1);
    expect(failures).toHaveLength(2);
  });
});
