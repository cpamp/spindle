import { describe, expect, it } from "vitest";
import { matchShortcut, stepAgent, type KeyLike } from "./shortcuts";

const key = (code: string, key: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  code,
  key,
  ctrlKey: true,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

describe("matchShortcut", () => {
  it("maps the app chords", () => {
    expect(matchShortcut(key("Digit1", "1"))).toEqual({ kind: "agent", index: 0 });
    expect(matchShortcut(key("Digit9", "9"))).toEqual({ kind: "agent", index: 8 });
    // Physical keys: AZERTY reports "&" for Digit1.
    expect(matchShortcut(key("Digit1", "&"))).toEqual({ kind: "agent", index: 0 });
    expect(matchShortcut(key("Tab", "Tab"))).toEqual({ kind: "cycle-agent", delta: 1 });
    expect(matchShortcut(key("Tab", "Tab", { shiftKey: true }))).toEqual({ kind: "cycle-agent", delta: -1 });
    expect(matchShortcut(key("BracketRight", "}", { shiftKey: true }))).toEqual({ kind: "cycle-pane", delta: 1 });
    expect(matchShortcut(key("BracketLeft", "{", { shiftKey: true }))).toEqual({ kind: "cycle-pane", delta: -1 });
    expect(matchShortcut(key("KeyS", "S", { shiftKey: true }))).toEqual({ kind: "toggle-split" });
    expect(matchShortcut(key("KeyD", "D", { shiftKey: true }))).toEqual({ kind: "split-right" });
    expect(matchShortcut(key("KeyB", "B", { shiftKey: true }))).toEqual({ kind: "split-down" });
    expect(matchShortcut(key("KeyL", "L", { shiftKey: true }))).toEqual({ kind: "toggle-lock" });
    expect(matchShortcut(key("KeyG", "G", { shiftKey: true }))).toEqual({ kind: "toggle-review" });
    expect(matchShortcut(key("KeyN", "N", { shiftKey: true }))).toEqual({ kind: "new-agent" });
    expect(matchShortcut(key("KeyE", "E", { shiftKey: true }))).toEqual({ kind: "focus-sidebar" });
    expect(matchShortcut(key("Slash", "?", { shiftKey: true }))).toEqual({ kind: "help" });
  });

  it("leaves terminal keys alone", () => {
    // Control characters a terminal needs: Ctrl+C, Ctrl+R, Ctrl+\ (SIGQUIT), Ctrl+] , Ctrl+0.
    for (const [code, k] of [["KeyC", "c"], ["KeyR", "r"], ["Backslash", "\\"], ["BracketRight", "]"], ["Digit0", "0"], ["KeyS", "s"], ["KeyN", "n"]] as const) {
      expect(matchShortcut(key(code, k))).toBeNull();
    }
    // Ctrl+Shift+C/V are copy/paste (handled by the terminal view), and Ctrl+Shift+digits aren't ours.
    expect(matchShortcut(key("KeyC", "C", { shiftKey: true }))).toBeNull();
    expect(matchShortcut(key("KeyV", "V", { shiftKey: true }))).toBeNull();
    expect(matchShortcut(key("Digit1", "!", { shiftKey: true }))).toBeNull();
    // Alt/AltGr (Ctrl+Alt on Windows) and plain keys.
    expect(matchShortcut(key("Digit1", "1", { altKey: true }))).toBeNull();
    expect(matchShortcut(key("Tab", "Tab", { ctrlKey: false }))).toBeNull();
    expect(matchShortcut(key("KeyS", "S", { ctrlKey: false, shiftKey: true }))).toBeNull();
    expect(matchShortcut(key("KeyS", "S", { shiftKey: true, metaKey: true }))).toBeNull();
  });
});

describe("stepAgent", () => {
  it("steps with wrap-around and starts at an end when nothing is current", () => {
    const order = ["a", "b", "c"];
    expect(stepAgent(order, "a", 1)).toBe("b");
    expect(stepAgent(order, "c", 1)).toBe("a");
    expect(stepAgent(order, "a", -1)).toBe("c");
    expect(stepAgent(order, null, 1)).toBe("a");
    expect(stepAgent(order, "gone", -1)).toBe("c");
    expect(stepAgent([], null, 1)).toBeNull();
  });
});
