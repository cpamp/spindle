import { describe, expect, it, vi } from "vitest";
import { ReferenceTerminals, safePasteText } from "./references";
import { OutputStream } from "./stream";

function setup() {
  const writes: (() => void)[] = [];
  const stream = new OutputStream({ write: (_data, parsed) => writes.push(parsed) });
  const paste = vi.fn<(text: string) => Promise<void>>(async () => {});
  const registry = new ReferenceTerminals();
  const unregister = registry.register(1, { ready: () => stream.whenReady(), paste });
  return { stream, writes, paste, registry, unregister };
}

describe("terminal reference delivery", () => {
  it("allows one-line references without bracketed paste and refuses multiline text", () => {
    expect(safePasteText("f:1-3 ", false)).toBe("f:1-3 ");
    expect(() => safePasteText("f\n```diff\n-old\n``` ", false)).toThrow("bracketed paste");
    expect(safePasteText("f\n-\x1b[201~\r\x9b\x7f\n``` ", true)).toBe("f\n-[201~\n``` ");
  });

  it("queues until both attachment and replay parsing finish, then sends exactly once", async () => {
    const { stream, writes, registry, paste } = setup();
    const result = registry.paste(1, "f:1 ", () => true);
    stream.attached(3, async () => {});
    stream.handle({ kind: "data", offset: 0, bytes: new TextEncoder().encode("abc") });
    await Promise.resolve();
    expect(paste).not.toHaveBeenCalled();
    writes.shift()!();
    await result;
    expect(paste.mock.calls).toEqual([["f:1 "]]);
  });

  it("waits for attachment even when replay arrives first, and handles empty replay", async () => {
    for (const length of [0, 3]) {
      const { stream, writes, registry, paste } = setup();
      const result = registry.paste(1, "f ", () => true);
      if (length) {
        stream.handle({ kind: "data", offset: 0, bytes: new TextEncoder().encode("abc") });
        writes.shift()!();
      }
      await Promise.resolve();
      expect(paste).not.toHaveBeenCalled();
      stream.attached(length, async () => {});
      await result;
      expect(paste).toHaveBeenCalledOnce();
    }
  });

  it("refuses a target that exited or was replaced while replaying", async () => {
    for (const replacement of [false, true]) {
      const { stream, registry, paste } = setup();
      let running = true;
      const result = registry.paste(1, "f ", () => running);
      const rejected = expect(result).rejects.toThrow("session changed");
      if (replacement) registry.register(1, { ready: async () => {}, paste });
      else running = false;
      stream.attached(0, async () => {});
      await rejected;
      expect(paste).not.toHaveBeenCalled();
    }
  });

  it("rejects pending references on detach or failed attachment, and refuses missing terminals", async () => {
    const { stream, registry, paste, unregister } = setup();
    const result = registry.paste(1, "f ", () => true);
    const rejected = expect(result).rejects.toThrow("closed");
    unregister();
    stream.dispose();
    await rejected;
    await expect(registry.paste(1, "f ", () => true)).rejects.toThrow("isn't open");
    expect(paste).not.toHaveBeenCalled();
  });

  it("keeps a new registration when an old view unmounts", async () => {
    const { registry, unregister } = setup();
    const paste = vi.fn(async () => {});
    registry.register(1, { ready: async () => {}, paste });
    unregister();
    await registry.paste(1, "f ", () => true);
    expect(paste).toHaveBeenCalledOnce();
  });

  it("propagates an input delivery failure", async () => {
    const registry = new ReferenceTerminals();
    registry.register(1, { ready: async () => {}, paste: async () => { throw new Error("input failed"); } });
    await expect(registry.paste(1, "f ", () => true)).rejects.toThrow("input failed");
  });

  it("waits for an in-band reset even when its replay is empty", async () => {
    const { stream, writes, registry, paste } = setup();
    stream.attached(0, async () => {});
    stream.handle({ kind: "reset", replayEnd: 0 });
    const result = registry.paste(1, "f ", () => true);
    await Promise.resolve();
    expect(paste).not.toHaveBeenCalled();
    writes.shift()!();
    await result;
    expect(paste).toHaveBeenCalledOnce();
  });

  it("doesn't accept input after an empty reset before attachment returns", async () => {
    const { stream, writes, registry, paste } = setup();
    const result = registry.paste(1, "f ", () => true);
    stream.handle({ kind: "reset", replayEnd: 0 });
    writes.shift()!();
    await Promise.resolve();
    expect(paste).not.toHaveBeenCalled();
    stream.attached(0, async () => {});
    await result;
    expect(paste).toHaveBeenCalledOnce();
  });
});
