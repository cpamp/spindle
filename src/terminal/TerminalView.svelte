<script lang="ts">
  // One xterm.js instance attached to one session. The parent re-creates this component when
  // the active session changes, so no output from a previous session can leak in.
  import { onMount } from "svelte";
  import { Channel } from "@tauri-apps/api/core";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import { Unicode11Addon } from "@xterm/addon-unicode11";
  import { WebglAddon } from "@xterm/addon-webgl";
  import "@xterm/xterm/css/xterm.css";
  import { decodeFrame } from "../services/frames";
  import {
    ackOutput,
    attachSession,
    detachSession,
    errorMessage,
    resizeSession,
    writeInput,
    writeInputBytes,
  } from "../services/sessions";
  import { settingsStore } from "../state/settings.svelte";
  import { OutputStream } from "./stream";
  import { terminalTheme } from "./theme";
  import { referenceTerminals, safePasteText } from "./references";
  import { joinPastedLines, needsPasteConfirmation } from "./paste";
  import PasteDialog from "./PasteDialog.svelte";

  /** `active`: this is the focused pane, so it takes keyboard focus. */
  let { sessionId, active = true }: { sessionId: number; active?: boolean } = $props();

  let container: HTMLDivElement;
  let attachError = $state<string | null>(null);
  /** Input, resize or clipboard failures; shown instead of being dropped silently. */
  let ioError = $state<string | null>(null);
  let ready = $state(false);
  /** A multi-line paste held back until the user confirms it (see paste.ts). */
  let pendingPaste = $state<string | null>(null);
  let current: Terminal | undefined;
  const fit = new FitAddon();

  function resolvePaste(text: string | null) {
    pendingPaste = null;
    if (text) current?.paste(text);
    current?.focus();
  }

  const ioFailed = (what: string) => (error: unknown) => {
    ioError = `${what}: ${errorMessage(error)}`;
  };
  const ioOk = () => {
    if (ioError) ioError = null;
  };

  // The focused pane's terminal gets keyboard focus (on selection, pane switch, shortcut).
  $effect(() => {
    if (active && ready) current?.focus();
  });

  $effect(() => {
    const theme = terminalTheme(settingsStore.settings.appearance.theme);
    if (ready && current) current.options.theme = theme;
  });

  // Font settings apply live; refitting resizes the PTY to the new cell size.
  $effect(() => {
    const { fontFamily, fontSize } = settingsStore.settings.terminal;
    const term = current;
    if (!term || (term.options.fontFamily === fontFamily && term.options.fontSize === fontSize)) return;
    term.options.fontFamily = fontFamily;
    term.options.fontSize = fontSize;
    fit.fit();
  });

  onMount(() => {
    const id = sessionId;
    const { fontFamily, fontSize } = settingsStore.settings.terminal;
    const term = new Terminal({
      allowProposedApi: true,
      cursorBlink: true,
      fontFamily,
      fontSize,
      scrollback: 10_000,
      theme: terminalTheme(settingsStore.settings.appearance.theme),
    });
    current = term;
    term.loadAddon(fit);
    term.loadAddon(new Unicode11Addon());
    term.unicode.activeVersion = "11";
    term.open(container);
    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => webgl.dispose());
      term.loadAddon(webgl);
    } catch {
      // No WebGL: xterm.js falls back to its DOM renderer.
    }
    fit.fit();

    const stream = new OutputStream({
      write: (data, parsed) => term.write(data, parsed),
    });
    const channel = new Channel<ArrayBuffer>((message) => stream.handle(decodeFrame(message)));
    let subscriber: number | null = null;
    let disposed = false;
    // xterm emits onData synchronously from paste(). Keep its IPC promise so Send can report failure.
    let referenceWrite: Promise<void> | undefined;

    // Replies xterm.js generates while parsing replayed output (e.g. to cursor queries) are
    // stale; only forward input once replay has been parsed.
    const inputs = [
      term.onData((data) => {
        if (!stream.replaying) {
          referenceWrite = writeInput(id, data);
          void referenceWrite.then(ioOk, ioFailed("Input wasn't delivered"));
        }
      }),
      term.onBinary((data) => {
        if (!stream.replaying) {
          writeInputBytes(id, Array.from(data, (c) => c.charCodeAt(0))).then(ioOk, ioFailed("Input wasn't delivered"));
        }
      }),
      term.onResize(({ cols, rows }) => resizeSession(id, cols, rows).then(ioOk, ioFailed("Couldn't resize the terminal"))),
    ];

    const unregister = referenceTerminals.register(id, {
      ready: () => stream.whenReady(),
      paste: async (text) => {
        if (disposed || stream.replaying) throw new Error("The terminal is replaying. Try sending again.");
        const clean = safePasteText(text, term.modes.bracketedPasteMode && !term.options.ignoreBracketedPasteMode);
        referenceWrite = undefined;
        term.paste(clean);
        if (!referenceWrite) throw new Error("The terminal couldn't accept the reference.");
        await referenceWrite;
        if (!disposed && active) term.focus();
      },
    });

    term.attachCustomKeyEventHandler((event) => {
      if (event.type !== "keydown" || !event.ctrlKey || event.altKey) return true;
      const key = event.key.toLowerCase();
      // Ctrl+C copies when there is a selection (otherwise it is sent as an interrupt).
      if (key === "c" && (event.shiftKey || term.hasSelection())) {
        if (term.hasSelection()) {
          navigator.clipboard.writeText(term.getSelection()).catch(ioFailed("Couldn't copy to the clipboard"));
          term.clearSelection();
        }
        return false;
      }
      // Let the browser's paste event reach xterm.js (which handles bracketed paste).
      if (key === "v") return false;
      return true;
    });

    // Ctrl+V, Ctrl+Shift+V and right-click Paste all arrive as a paste event on xterm's textarea.
    // Catch it first (capture phase) and hold back multi-line text the program would get as
    // separate Enter presses.
    const guardPaste = (event: ClipboardEvent) => {
      const text = event.clipboardData?.getData("text/plain") ?? "";
      const bracketed = term.modes.bracketedPasteMode && !term.options.ignoreBracketedPasteMode;
      if (!needsPasteConfirmation(text, bracketed)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      pendingPaste = text;
    };
    container.addEventListener("paste", guardPaste, true);

    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (container.clientWidth > 0 && container.clientHeight > 0) fit.fit();
      });
    });
    observer.observe(container);

    (async () => {
      try {
        // Size the PTY first so the process redraws at this view's size.
        await resizeSession(id, term.cols, term.rows);
        const info = await attachSession(id, channel);
        if (disposed) {
          // Unmounted while attaching; the session may already be gone, which is fine.
          void detachSession(id, info.subscriber).catch(() => {});
          return;
        }
        subscriber = info.subscriber;
        stream.attached(info.replayEnd, (offset) => ackOutput(id, info.subscriber, offset));
      } catch (error) {
        attachError = errorMessage(error);
        stream.dispose(`Couldn't attach to this session: ${attachError}`);
      }
    })();

    ready = true;

    return () => {
      disposed = true;
      ready = false;
      unregister();
      container.removeEventListener("paste", guardPaste, true);
      pendingPaste = null;
      stream.dispose();
      observer.disconnect();
      cancelAnimationFrame(frame);
      inputs.forEach((d) => d.dispose());
      // Detaching from a session that has since been closed fails harmlessly.
      if (subscriber !== null) void detachSession(id, subscriber).catch(() => {});
      current = undefined;
      term.dispose();
    };
  });
</script>

<div class="terminal-view">
  {#if attachError}
    <div class="io-error" role="alert">Couldn't attach to this session: {attachError}</div>
  {:else if ioError}
    <div class="io-error" role="alert">
      {ioError}
      <button class="dismiss" aria-label="Dismiss" onclick={() => (ioError = null)}>×</button>
    </div>
  {/if}
  <div class="terminal-host" bind:this={container}></div>
  {#if pendingPaste !== null}
    {@const text = pendingPaste}
    <PasteDialog
      {text}
      onPaste={() => resolvePaste(text)}
      onPasteJoined={() => resolvePaste(joinPastedLines(text))}
      onCancel={() => resolvePaste(null)}
    />
  {/if}
</div>

<style>
  .terminal-view {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--terminal-bg);
  }
  .terminal-host {
    flex: 1;
    min-height: 0;
    padding: var(--space-1) 0 0 var(--space-2);
  }
  .io-error {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    font-size: 12px;
    color: var(--danger);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .dismiss {
    margin-left: auto;
    padding: 0 var(--space-2);
    background: none;
    border: 0;
  }
</style>
