import { describe, expect, it } from "vitest";
import { decodeFrame } from "./frames";

function frame(kind: number, offset: number, payload: number[] = []): ArrayBuffer {
  const bytes = new Uint8Array(9 + payload.length);
  const view = new DataView(bytes.buffer);
  view.setUint8(0, kind);
  view.setBigUint64(1, BigInt(offset), true);
  bytes.set(payload, 9);
  return bytes.buffer;
}

describe("decodeFrame", () => {
  it("decodes data frames", () => {
    const f = decodeFrame(frame(0, 0x0102, [104, 105]));
    expect(f).toEqual({ kind: "data", offset: 258, bytes: new Uint8Array([104, 105]) });
  });

  it("decodes reset frames", () => {
    expect(decodeFrame(frame(1, 7))).toEqual({ kind: "reset", replayEnd: 7 });
  });

  it("rejects unknown kinds", () => {
    expect(() => decodeFrame(frame(9, 0))).toThrow(/kind 9/);
  });
});
