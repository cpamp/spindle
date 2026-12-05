<script lang="ts">
  // The highlighted view: both sides in CodeMirror, with Git's changes. ChangesPane imports this on
  // demand, so CodeMirror stays a separate chunk that panes showing Git output never download.
  //
  // The current side can be edited when `editable` (the unstaged view's disk copy). While it differs
  // from what was loaded, CodeMirror works out the changes itself; Git's hunks only describe the
  // text they came with. Each change gets a Stage or Unstage button in its own gutter, and a
  // selection is reported as the lines it would stage (`onPick`).
  import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
  import { MergeView, getChunks, getOriginalDoc, presentableDiff, unifiedMergeView } from "@codemirror/merge";
  import { EditorState, type Extension, type Text } from "@codemirror/state";
  import { EditorView, GutterMarker, gutter, keymap, lineNumbers } from "@codemirror/view";
  import { onMount, untrack } from "svelte";
  import type { Hunk } from "../../services/git";
  import { errorMessage } from "../../services/sessions";
  import { settingsStore } from "../../state/settings.svelte";
  import { terminalTheme } from "../../terminal/theme";
  import { diffHighlighting, diffTheme, syntaxVariables } from "./diffTheme";
  import { changesFromHunks } from "./hunks";
  import { languageLoader } from "./languages";
  import { anchorLine, effectiveHunks, hunkPick, hunksFromChunks, selectionPick, type Picked } from "./lineStaging";
  import { selectedLines, type LineRange } from "./references";

  let { path, base, current, hunks, split, wrap, editable, draft, action, onFail, onSelection, onPick, onHunk, onDraft, onSave }: {
    path: string;
    base: string;
    current: string;
    /** Git's, for `base` and `current` as given. Null: work them out here. */
    hunks: Hunk[] | null;
    split: boolean;
    /** Narrow panes wrap, like Git output. */
    wrap: boolean;
    editable: boolean;
    /** Unsaved text to start from instead of `current`, with `\n` line breaks. Read once per view. */
    draft: string | null;
    /** What a change's button does; null for no buttons. */
    action: "Stage" | "Unstage" | null;
    onFail: (message: string) => void;
    onSelection: (lines: LineRange | undefined) => void;
    onPick: (picked: Picked | null) => void;
    onHunk: (picked: Picked) => void;
    /** The edited text, or null when it's back to what was loaded. */
    onDraft: (text: string | null) => void;
    onSave: () => void;
  } = $props();

  const COLLAPSE = { margin: 3, minSize: 6 };
  let host: HTMLElement;
  /** `null` until the file's language has loaded. A language that fails to load is plain text. */
  let language = $state.raw<Extension | null>(null);
  // Kept when a refresh or a mode change rebuilds the view. A line, not pixels: the new view only
  // estimates the height of lines it hasn't drawn.
  let topLine: number | null = null;

  const colours = $derived(syntaxVariables(terminalTheme(settingsStore.settings.appearance.theme)));

  class HunkButton extends GutterMarker {
    readonly label: string;
    constructor(label: string) {
      super();
      this.label = label;
    }
    override eq(other: GutterMarker) {
      return other instanceof HunkButton && other.label === this.label;
    }
    override toDOM() {
      const button = document.createElement("button");
      button.className = "cm-hunk-button";
      button.textContent = this.label === "Stage" ? "+" : "−";
      button.title = `${this.label} this change`;
      button.setAttribute("aria-label", `${this.label} this change`);
      button.tabIndex = -1;
      return button;
    }
  }

  /** `editor` shows the current side; `scroller` is what scrolls, which in Split is outside it. */
  function create(): { editor: EditorView; scroller: HTMLElement; destroy: () => void } {
    const normalBase = base.replace(/\r\n/g, "\n");
    const normalCurrent = current.replace(/\r\n/g, "\n");
    const gitChanges = hunks ? changesFromHunks(hunks) : null;
    // Git's changes for the text they came with; CodeMirror's own once that's been edited.
    const override = (a: string, b: string) =>
      gitChanges && a === normalBase && b === normalCurrent ? gitChanges(a, b) : presentableDiff(a, b, { scanLimit: 500, timeout: 100 });
    const diffConfig = { override };
    const doc = untrack(() => draft) ?? current;
    let original: () => Text = () => { throw new Error("not ready"); };
    let currentView: EditorView | undefined;

    const cache = new WeakMap<EditorState, Hunk[]>();
    const active = (state: EditorState): Hunk[] => {
      let result = cache.get(state);
      if (!result) {
        result = hunks && state.doc.toString() === normalCurrent
          ? effectiveHunks(base, current, hunks)
          : hunksFromChunks(getChunks(state)?.chunks ?? [], original(), state.doc);
        cache.set(state, result);
      }
      return result;
    };
    /** Hunk index by the line its button is on. */
    const anchorCache = new WeakMap<EditorState, Record<number, number>>();
    const anchors = (state: EditorState): Record<number, number> => {
      let result = anchorCache.get(state);
      if (!result) {
        result = {};
        for (const [i, hunk] of active(state).entries()) result[anchorLine(hunk, state.doc.lines)] ??= i;
        anchorCache.set(state, result);
      }
      return result;
    };

    const report = (state: EditorState, side: "a" | "b") => {
      const { from, to } = state.selection.main;
      const lines = selectedLines(state.doc, from, to);
      if (side === "b") onSelection(lines);
      const target = currentView?.state;
      if (!lines || !target || !action) return onPick(null);
      const all = active(target);
      const pick = selectionPick(all, lines, side);
      onPick(pick ? { pick, hunks: all } : null);
    };

    const buttons = (): Extension => {
      if (!action) return [];
      const marker = new HunkButton(action);
      return gutter({
        class: "cm-hunk-gutter",
        lineMarker: (view, line) => (view.state.doc.lineAt(line.from).number in anchors(view.state) ? marker : null),
        lineMarkerChange: (update) => update.docChanged || update.transactions.some((t) => t.effects.length > 0),
        initialSpacer: () => marker,
        domEventHandlers: {
          mousedown: (view, line, event) => {
            if (!(event.target as HTMLElement).closest(".cm-hunk-button")) return false;
            const index = anchors(view.state)[view.state.doc.lineAt(line.from).number];
            if (index === undefined) return false;
            const all = active(view.state);
            onHunk({ pick: hunkPick(all[index]!), hunks: all });
            event.preventDefault();
            return true;
          },
        },
      });
    };

    const extensions = (side: "a" | "b"): Extension => {
      const writable = side === "b" && editable;
      return [
        writable
          ? [history(), keymap.of([{ key: "Mod-s", preventDefault: true, run: () => (onSave(), true) }, ...defaultKeymap, ...historyKeymap])]
          : [EditorState.readOnly.of(true), EditorView.editable.of(false)],
        // Reachable and scrollable from the keyboard even when not editable.
        EditorView.contentAttributes.of({ tabindex: "0", "aria-label": `${side === "b" ? "Changes in" : "Before"} ${path}` }),
        lineNumbers(),
        side === "b" ? buttons() : [],
        wrap ? EditorView.lineWrapping : [],
        language ?? [],
        diffHighlighting,
        diffTheme,
        EditorView.updateListener.of((update) => {
          if (side === "b" && update.docChanged) {
            const text = update.state.doc.toString();
            onDraft(text === normalCurrent ? null : text);
          }
          if (update.selectionSet || update.docChanged) report(update.state, side);
        }),
        EditorView.domEventHandlers({ focus: (_event, view) => { report(view.state, side); } }),
      ];
    };

    if (split) {
      const view = new MergeView({
        a: { doc: base, extensions: extensions("a") },
        b: { doc, extensions: extensions("b") },
        parent: host,
        collapseUnchanged: COLLAPSE,
        diffConfig,
      });
      original = () => view.a.state.doc;
      currentView = view.b;
      return { editor: view.b, scroller: view.dom, destroy: () => view.destroy() };
    }
    const view = new EditorView({
      doc,
      parent: host,
      extensions: [
        unifiedMergeView({
          original: base,
          mergeControls: false,
          collapseUnchanged: COLLAPSE,
          diffConfig,
        }),
        extensions("b"),
      ],
    });
    original = () => getOriginalDoc(view.state);
    currentView = view;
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
    untrack(() => {
      onSelection(undefined);
      onPick(null);
    });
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
  .diff-view :global(.cm-hunk-gutter) {
    width: 18px;
  }
  .diff-view :global(.cm-hunk-button) {
    width: 16px;
    height: 16px;
    padding: 0;
    font-size: 12px;
    line-height: 14px;
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 3px;
    cursor: pointer;
  }
  .diff-view :global(.cm-hunk-button:hover) {
    color: var(--accent);
    border-color: var(--accent);
  }
</style>
