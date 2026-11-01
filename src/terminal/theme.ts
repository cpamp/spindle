import type { ITheme } from "@xterm/xterm";
import type { Theme } from "../services/settings";

const dark: ITheme = {
  background: "#14161b",
  foreground: "#d6d9e0",
  cursor: "#d6d9e0",
  cursorAccent: "#14161b",
  selectionBackground: "#3a4256",
  black: "#1d2027",
  red: "#e06c75",
  green: "#98c379",
  yellow: "#e5c07b",
  blue: "#61afef",
  magenta: "#c678dd",
  cyan: "#56b6c2",
  white: "#d6d9e0",
  brightBlack: "#5c6370",
  brightRed: "#ef8189",
  brightGreen: "#b5e08f",
  brightYellow: "#f0d197",
  brightBlue: "#82c0f5",
  brightMagenta: "#d899ea",
  brightCyan: "#75cdd8",
  brightWhite: "#ffffff",
};

/** Colours chosen to stay readable on white (CLIs often print "yellow" and "white" text). */
const light: ITheme = {
  background: "#fbfbfc",
  foreground: "#24292f",
  cursor: "#24292f",
  cursorAccent: "#fbfbfc",
  selectionBackground: "#c8d7f5",
  black: "#24292f",
  red: "#c4303a",
  green: "#2f7d32",
  yellow: "#8a6100",
  blue: "#1f5fc4",
  magenta: "#8e3fae",
  cyan: "#137b86",
  white: "#6e7781",
  brightBlack: "#57606a",
  brightRed: "#d9434d",
  brightGreen: "#3a923d",
  brightYellow: "#a07400",
  brightBlue: "#2f6fd6",
  brightMagenta: "#a250c2",
  brightCyan: "#1b8f9b",
  brightWhite: "#8c959f",
};

export const terminalTheme = (theme: Theme): ITheme => (theme === "light" ? light : dark);
