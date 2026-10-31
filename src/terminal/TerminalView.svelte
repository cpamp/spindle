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

  let { sessionId }: { sessionId: number } = $props();

  let container: HTMLDivElement;
  let attachError = $state<string | null>(null);
  let current: Terminal | undefined;
  const fit = new FitAddon();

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
      theme: terminalTheme,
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

    // Replies xterm.js generates while parsing replayed output (e.g. to cursor queries) are
    // stale; only forward input once replay has been parsed.
    const inputs = [
      term.onData((data) => {
        if (!stream.replaying) void writeInput(id, data).catch(() => {});
      }),
      term.onBinary((data) => {
        if (!stream.replaying) {
          void writeInputBytes(id, Array.from(data, (c) => c.charCodeAt(0))).catch(() => {});
        }
      }),
      term.onResize(({ cols, rows }) => void resizeSession(id, cols, rows).catch(() => {})),
    ];

    term.attachCustomKeyEventHandler((event) => {
      if (event.type !== "keydown" || !event.ctrlKey || event.altKey) return true;
      const key = event.key.toLowerCase();
      // Ctrl+C copies when there is a selection (otherwise it is sent as an interrupt).
      if (key === "c" && (event.shiftKey || term.hasSelection())) {
        if (term.hasSelection()) {
          void navigator.clipboard.writeText(term.getSelection()).catch(() => {});
          term.clearSelection();
        }
        return false;
      }
      // Let the browser's paste event reach xterm.js (which handles bracketed paste).
      if (key === "v") return false;
      return true;
    });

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
          void detachSession(id, info.subscriber).catch(() => {});
          return;
        }
        subscriber = info.subscriber;
        stream.attached(info.replayEnd, (offset) => ackOutput(id, info.subscriber, offset));
      } catch (error) {
        attachError = errorMessage(error);
      }
    })();

    term.focus();

    return () => {
      disposed = true;
      stream.dispose();
      observer.disconnect();
      cancelAnimationFrame(frame);
      inputs.forEach((d) => d.dispose());
      if (subscriber !== null) void detachSession(id, subscriber).catch(() => {});
      current = undefined;
      term.dispose();
    };
  });
</script>

<div class="terminal-view">
  {#if attachError}
    <div class="attach-error" role="alert">Couldn't attach to this session: {attachError}</div>
  {/if}
  <div class="terminal-host" bind:this={container}></div>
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
    padding: 4px 0 0 6px;
  }
  .attach-error {
    padding: 6px 10px;
    color: var(--danger);
    border-bottom: 1px solid var(--border);
  }
</style>
