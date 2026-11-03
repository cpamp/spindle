<script lang="ts">
  // The highlighted view: both sides in CodeMirror, read-only, with Git's changes. ChangesPane imports
  // this on demand, so CodeMirror stays a separate chunk that panes showing Git output never download.
  import { MergeView, unifiedMergeView } from "@codemirror/merge";
  import { EditorState, type Extension } from "@codemirror/state";
  import { EditorView, lineNumbers } from "@codemirror/view";
  import { onMount } from "svelte";
  import type { Hunk } from "../../services/git";
  import { errorMessage } from "../../services/sessions";
  import { settingsStore } from "../../state/settings.svelte";
  import { terminalTheme } from "../../terminal/theme";
  import { diffHighlighting, diffTheme, syntaxVariables } from "./diffTheme";
  import { changesFromHunks } from "./hunks";
  import { languageLoader } from "./languages";
  import { selectedLines, type LineRange } from "./references";

  let { path, base, current, hunks, split, wrap, onFail, onSelection }: {
    path: string;
    base: string;
    current: string;
    hunks: Hunk[];
    split: boolean;
    /** Narrow panes wrap, like Git output. */
    wrap: boolean;
    onFail: (message: string) => void;
    onSelection: (lines: LineRange | undefined) => void;
  } = $props();

  const COLLAPSE = { margin: 3, minSize: 6 };
  let host: HTMLElement;
  /** `null` until the file's language has loaded. A language that fails to load is plain text. */
  let language = $state.raw<Extension | null>(null);
  // Kept when a refresh or a mode change rebuilds the view. A line, not pixels: the new view only
  // estimates the height of lines it hasn't drawn.
  let topLine: number | null = null;

  const colours = $derived(syntaxVariables(terminalTheme(settingsStore.settings.appearance.theme)));

  const extensions = (working = true): Extension => [
    EditorState.readOnly.of(true),
    EditorView.editable.of(false),
    // Not editable, but still reachable and scrollable from the keyboard.
    EditorView.contentAttributes.of({ tabindex: "0", "aria-label": `Changes in ${path}` }),
    lineNumbers(),
    wrap ? EditorView.lineWrapping : [],
    language ?? [],
    diffHighlighting,
    diffTheme,
    working ? [EditorView.updateListener.of((update) => {
      if (update.selectionSet) {
        const { from, to } = update.state.selection.main;
        onSelection(selectedLines(update.state.doc, from, to));
      }
    }), EditorView.domEventHandlers({ focus: (_event, view) => {
      const { from, to } = view.state.selection.main;
      onSelection(selectedLines(view.state.doc, from, to));
    } })] : EditorView.domEventHandlers({ focus: () => { onSelection(undefined); } }),
  ];

  /** `editor` shows the current side; `scroller` is what scrolls, which in Split is outside it. */
  function create(): { editor: EditorView; scroller: HTMLElement; destroy: () => void } {
    const diffConfig = { override: changesFromHunks(hunks) };
    if (split) {
      const view = new MergeView({
        a: { doc: base, extensions: extensions(false) },
        b: { doc: current, extensions: extensions() },
        parent: host,
        collapseUnchanged: COLLAPSE,
        diffConfig,
      });
      return { editor: view.b, scroller: view.dom, destroy: () => view.destroy() };
    }
    const view = new EditorView({
      doc: current,
      parent: host,
      extensions: [
        unifiedMergeView({
          original: base,
          mergeControls: false,
          collapseUnchanged: COLLAPSE,
          diffConfig,
        }),
        extensions(),
      ],
    });
    return { editor: view, scroller: view.scrollDOM, destroy: () => view.destroy() };
  }

  $effect(() => {
    if (!language) return;
    let view: ReturnType<typeof create>;
    try {
      view = create();
    } catch (e) {
      onFail(errorMessage(e));
      return;
    }
    const { editor, scroller } = view;
    onSelection(undefined);
    if (topLine !== null) {
      const { doc } = editor.state;
      const { from } = doc.line(Math.min(topLine, doc.lines));
      editor.dispatch({ effects: EditorView.scrollIntoView(from, { y: "start" }) });
    }
    return () => {
      topLine = editor.state.doc.lineAt(editor.lineBlockAtHeight(scroller.scrollTop).from).number;
      view.destroy();
    };
  });

  onMount(() => {
    const load = languageLoader(path);
    if (!load) {
      language = [];
      return;
    }
    load().then(
      (support) => (language = support),
      () => (language = []),
    );
  });
</script>

<div class="diff-view" style={colours} style:font-family={settingsStore.settings.terminal.fontFamily} bind:this={host}></div>

<style>
  .diff-view {
    height: 100%;
    background: var(--terminal-bg);
  }
  /* The whole view scrolls as one, so both sides stay lined up. */
  .diff-view :global(.cm-mergeView) {
    height: 100%;
  }
</style>
