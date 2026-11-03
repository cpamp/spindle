// Mounted terminals register by session, so opening a hidden agent can wait for its replay.
import { sanitizeReference } from "../features/git/references";

export interface ReferenceTerminal {
  ready: () => Promise<void>;
  paste: (text: string) => Promise<void>;
}

/** Checked at the last moment: replay may have changed the terminal's modes. */
export function safePasteText(text: string, bracketedPasteMode: boolean): string {
  const clean = sanitizeReference(text);
  if (clean.includes("\n") && !bracketedPasteMode) {
    throw new Error("This terminal doesn't support bracketed paste right now. Send a single-line file reference instead.");
  }
  return clean;
}

export class ReferenceTerminals {
  private handles = new Map<number, ReferenceTerminal>();

  register(sessionId: number, handle: ReferenceTerminal): () => void {
    this.handles.set(sessionId, handle);
    return () => {
      if (this.handles.get(sessionId) === handle) this.handles.delete(sessionId);
    };
  }

  async paste(sessionId: number, text: string, stillRunning: () => boolean): Promise<void> {
    const handle = this.handles.get(sessionId);
    if (!handle) throw new Error("The agent's terminal isn't open. Try sending again.");
    await handle.ready();
    if (this.handles.get(sessionId) !== handle || !stillRunning()) {
      throw new Error("The agent's session changed before the reference could be sent.");
    }
    await handle.paste(text);
  }
}

export const referenceTerminals = new ReferenceTerminals();
