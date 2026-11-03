// Feeds one session's output frames into a terminal, tracks replay, and acknowledges what the
// terminal has parsed so the backend keeps sending (flow control, see docs/architecture.md).

import type { Frame } from "../services/frames";

export interface TerminalWriter {
  /** Queue bytes; `parsed` runs once the terminal has processed them, in write order. */
  write(data: Uint8Array | string, parsed: () => void): void;
}

/** Full reset (RIS). Written in-band so it is ordered with the data around it. */
const FULL_RESET = "\x1bc";

export class OutputStream {
  /** Output below this offset is replayed history; replies to queries in it are suppressed. */
  private replayEnd = Number.POSITIVE_INFINITY;
  /** End offset of the last chunk the terminal finished parsing. */
  private parsedEnd = 0;
  private sendAck: ((offset: number) => Promise<unknown>) | null = null;
  private pendingAck: number | null = null;
  private ackInFlight = false;
  private disposed = false;
  private resetting = 0;
  private waiters = new Set<{ resolve: () => void; reject: (error: Error) => void }>();

  constructor(private readonly terminal: TerminalWriter) {}

  /** Called once the attach call returns. Frames may already have arrived before that. */
  attached(replayEnd: number, sendAck: (offset: number) => Promise<unknown>): void {
    this.replayEnd = replayEnd;
    this.sendAck = sendAck;
    this.notifyReady();
    void this.flushAck();
  }

  /** True while the terminal is parsing replayed output; its query replies must not reach the process. */
  get replaying(): boolean {
    return !this.sendAck || this.resetting > 0 || this.parsedEnd < this.replayEnd;
  }

  /** Includes attachment and parsing, not merely mounting the terminal component. */
  whenReady(): Promise<void> {
    if (this.disposed) return Promise.reject(new Error("The terminal was closed before the reference could be sent."));
    if (!this.replaying) return Promise.resolve();
    return new Promise((resolve, reject) => this.waiters.add({ resolve, reject }));
  }

  private notifyReady(): void {
    if (this.disposed || this.replaying) return;
    for (const waiter of this.waiters) waiter.resolve();
    this.waiters.clear();
  }

  handle(frame: Frame): void {
    if (this.disposed) return;
    if (frame.kind === "reset") {
      this.replayEnd = frame.replayEnd;
      this.resetting++;
      this.terminal.write(FULL_RESET, () => {
        this.resetting--;
        this.parsedEnd = 0;
        this.notifyReady();
      });
      return;
    }
    const { offset, bytes } = frame;
    const end = offset + bytes.length;
    // Split at the replay boundary so live output after it is never suppressed.
    if (offset < this.replayEnd && end > this.replayEnd) {
      const cut = this.replayEnd - offset;
      this.writeChunk(bytes.subarray(0, cut), this.replayEnd);
      this.writeChunk(bytes.subarray(cut), end);
    } else {
      this.writeChunk(bytes, end);
    }
  }

  dispose(reason = "The terminal was closed before the reference could be sent."): void {
    this.disposed = true;
    for (const waiter of this.waiters) waiter.reject(new Error(reason));
    this.waiters.clear();
  }

  private writeChunk(bytes: Uint8Array, end: number): void {
    this.terminal.write(bytes, () => {
      if (this.disposed) return;
      this.parsedEnd = end;
      this.notifyReady();
      this.ack(end);
    });
  }

  private ack(offset: number): void {
    this.pendingAck = Math.max(this.pendingAck ?? 0, offset);
    void this.flushAck();
  }

  /** At most one ack call in flight; later acks coalesce into the newest offset. */
  private async flushAck(): Promise<void> {
    if (this.ackInFlight || !this.sendAck) return;
    this.ackInFlight = true;
    try {
      while (this.pendingAck !== null && !this.disposed) {
        const offset = this.pendingAck;
        this.pendingAck = null;
        // Only fails once the session is gone; the view then shows its exit or attach error.
        await this.sendAck(offset).catch(() => {});
      }
    } finally {
      this.ackInFlight = false;
    }
  }
}
