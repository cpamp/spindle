// Decoding of the binary output frames sent by the backend (src-tauri/src/terminal/frame.rs).
// Layout: [kind u8][offset u64 LE][payload]. Offsets are absolute positions in the output.

export const HEADER_LEN = 9;

export type Frame =
  | { kind: "data"; offset: number; bytes: Uint8Array }
  | { kind: "reset"; replayEnd: number };

export function decodeFrame(buffer: ArrayBuffer): Frame {
  const view = new DataView(buffer);
  const kind = view.getUint8(0);
  const offset = Number(view.getBigUint64(1, true));
  switch (kind) {
    case 0:
      return { kind: "data", offset, bytes: new Uint8Array(buffer, HEADER_LEN) };
    case 1:
      return { kind: "reset", replayEnd: offset };
    default:
      throw new Error(`unknown output frame kind ${kind}`);
  }
}
