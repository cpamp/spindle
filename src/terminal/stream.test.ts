import { describe, expect, it } from "vitest";
import { OutputStream, type TerminalWriter } from "./stream";
import type { Frame } from "../services/frames";

/** A fake terminal that parses writes only when `parseAll` is called. */
class FakeTerminal implements TerminalWriter {
  queue: { data: string; parsed: () => void }[] = [];
  written: string[] = [];
  write(data: Uint8Array | string, parsed: () => void) {
    this.queue.push({ data: typeof data === "string" ? data : new TextDecoder().decode(data), parsed });
  }
  /** Parses queued writes; `during` observes state while each chunk is parsed. */
  parseAll(during?: (data: string) => void) {
    for (const item of this.queue.splice(0)) {
      during?.(item.data);
      this.written.push(item.data);
      item.parsed();
    }
  }
}

const data = (offset: number, text: string): Frame => ({
  kind: "data",
  offset,
  bytes: new TextEncoder().encode(text),
});

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("OutputStream", () => {
  it("suppresses replies while replaying and not after", async () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.attached(5, async () => {});
    stream.handle(data(0, "hello"));
    stream.handle(data(5, "live!"));
    const replaying: boolean[] = [];
    term.parseAll(() => replaying.push(stream.replaying));
    expect(replaying).toEqual([true, false]);
  });

  it("treats frames before attach returns as replay", () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.handle(data(0, "early"));
    const replaying: boolean[] = [];
    term.parseAll(() => replaying.push(stream.replaying));
    expect(replaying).toEqual([true]);
    stream.attached(5, async () => {});
    expect(stream.replaying).toBe(false);
  });

  it("splits a frame that straddles the replay end", () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.attached(3, async () => {});
    stream.handle(data(0, "abcdef"));
    const seen: [string, boolean][] = [];
    term.parseAll((chunk) => seen.push([chunk, stream.replaying]));
    expect(seen).toEqual([
      ["abc", true],
      ["def", false],
    ]);
  });

  it("acks parsed offsets, coalescing while an ack is in flight", async () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    const acks: number[] = [];
    let release: () => void = () => {};
    stream.attached(0, (offset) => {
      acks.push(offset);
      return new Promise<void>((resolve) => (release = resolve));
    });
    stream.handle(data(0, "aa"));
    stream.handle(data(2, "bb"));
    stream.handle(data(4, "cc"));
    term.parseAll();
    expect(acks).toEqual([2]);
    release();
    await flush();
    expect(acks).toEqual([2, 6]);
  });

  it("acks that arrive before attach are sent once attached", async () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.handle(data(0, "xyz"));
    term.parseAll();
    const acks: number[] = [];
    stream.attached(3, async (offset) => {
      acks.push(offset);
    });
    await flush();
    expect(acks).toEqual([3]);
  });

  it("writes a reset in order and treats following output as replay", () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.attached(0, async () => {});
    stream.handle(data(0, "old"));
    stream.handle({ kind: "reset", replayEnd: 100 });
    stream.handle(data(90, "replayed"));
    const seen: [string, boolean][] = [];
    term.parseAll((chunk) => seen.push([chunk, stream.replaying]));
    expect(seen.map(([chunk]) => chunk)).toEqual(["old", "\x1bc", "replayed"]);
    expect(seen[2]?.[1]).toBe(true);
  });

  it("ignores frames after dispose", () => {
    const term = new FakeTerminal();
    const stream = new OutputStream(term);
    stream.dispose();
    stream.handle(data(0, "late"));
    expect(term.queue).toHaveLength(0);
  });
});
