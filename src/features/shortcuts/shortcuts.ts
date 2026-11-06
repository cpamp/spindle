// App keyboard shortcuts (Spec §9). They work everywhere, including while a terminal has focus,
// because each one is a chord for which xterm.js sends the process either nothing or a byte
// that another key also produces (decisions D42). Every other key goes to the terminal.

export type ShortcutAction =
  | { kind: "agent"; index: number }
  | { kind: "cycle-agent"; delta: 1 | -1 }
  | { kind: "cycle-pane"; delta: 1 | -1 }
  | { kind: "new-agent" }
  | { kind: "toggle-split" }
  | { kind: "split-right" }
  | { kind: "split-down" }
  | { kind: "toggle-lock" }
  | { kind: "toggle-review" }
  | { kind: "focus-sidebar" }
  | { kind: "help" };

export interface KeyLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** For the help dialog; kept next to the matcher so they can't drift apart. */
export const SHORTCUTS: { keys: string; action: string }[] = [
  { keys: "Ctrl+1 … Ctrl+9", action: "Show the 1st … 9th agent (sidebar order)" },
  { keys: "Ctrl+Tab / Ctrl+Shift+Tab", action: "Next / previous agent" },
  { keys: "Ctrl+Shift+] / Ctrl+Shift+[", action: "Next / previous pane" },
  { keys: "Ctrl+Shift+S", action: "Toggle split view" },
  { keys: "Ctrl+Shift+D / Ctrl+Shift+B", action: "Open an empty pane to the right / below" },
  { keys: "Ctrl+Shift+L", action: "Lock or unlock the focused pane" },
  { keys: "Ctrl+Shift+G", action: "Switch between the Agents and Git tabs" },
  { keys: "Ctrl+Shift+N", action: "New agent in the current workspace" },
  { keys: "Ctrl+Shift+E", action: "Move focus to the sidebar" },
  { keys: "Ctrl+Shift+/", action: "Show keyboard shortcuts" },
  { keys: "Ctrl+C / Ctrl+V", action: "In a terminal: copy when text is selected (else interrupt) / paste" },
];

export function matchShortcut(e: KeyLike): ShortcutAction | null {
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  if (e.key === "Tab") return { kind: "cycle-agent", delta: e.shiftKey ? -1 : 1 };
  // Physical keys (`code`), so the shortcuts sit in the same place on every keyboard layout.
  const digit = /^Digit([1-9])$/.exec(e.code);
  if (digit && !e.shiftKey) return { kind: "agent", index: Number(digit[1]) - 1 };
  if (!e.shiftKey) return null;
  switch (e.code) {
    case "BracketRight":
      return { kind: "cycle-pane", delta: 1 };
    case "BracketLeft":
      return { kind: "cycle-pane", delta: -1 };
    case "KeyS":
      return { kind: "toggle-split" };
    case "KeyD":
      return { kind: "split-right" };
    case "KeyB":
      return { kind: "split-down" };
    case "KeyL":
      return { kind: "toggle-lock" };
    case "KeyG":
      return { kind: "toggle-review" };
    case "KeyN":
      return { kind: "new-agent" };
    case "KeyE":
      return { kind: "focus-sidebar" };
    case "Slash":
      return { kind: "help" };
    default:
      return null;
  }
}

/** The agent `delta` steps from `current` in `order`, wrapping; the first one if none is current. */
export function stepAgent(order: string[], current: string | null, delta: number): string | null {
  if (order.length === 0) return null;
  const index = current === null ? -1 : order.indexOf(current);
  if (index < 0) return delta > 0 ? (order[0] ?? null) : (order.at(-1) ?? null);
  return order[(((index + delta) % order.length) + order.length) % order.length] ?? null;
}
