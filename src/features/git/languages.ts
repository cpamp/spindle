// Syntax highlighting by file name. Each language is its own chunk, loaded when a file needs it.

import { LanguageSupport, StreamLanguage, type StreamParser } from "@codemirror/language";

/** For languages with no first-party pack of their own, from CodeMirror's `legacy-modes`. */
const legacy = (load: () => Promise<StreamParser<unknown>>) => async () => new LanguageSupport(StreamLanguage.define(await load()));

const javascript = (config: { jsx?: boolean; typescript?: boolean }) => () =>
  import("@codemirror/lang-javascript").then((m) => m.javascript(config));
const html = () => import("@codemirror/lang-html").then((m) => m.html());
const xml = () => import("@codemirror/lang-xml").then((m) => m.xml());
const css = () => import("@codemirror/lang-css").then((m) => m.css());
const json = () => import("@codemirror/lang-json").then((m) => m.json());
const markdown = () => import("@codemirror/lang-markdown").then((m) => m.markdown());
const python = () => import("@codemirror/lang-python").then((m) => m.python());
const rust = () => import("@codemirror/lang-rust").then((m) => m.rust());
const go = () => import("@codemirror/lang-go").then((m) => m.go());
const cpp = () => import("@codemirror/lang-cpp").then((m) => m.cpp());
const yaml = () => import("@codemirror/lang-yaml").then((m) => m.yaml());
const toml = legacy(() => import("@codemirror/legacy-modes/mode/toml").then((m) => m.toml));
const csharp = legacy(() => import("@codemirror/legacy-modes/mode/clike").then((m) => m.csharp));

const BY_EXTENSION = new Map<string, () => Promise<LanguageSupport>>([
  ["js", javascript({})],
  ["mjs", javascript({})],
  ["cjs", javascript({})],
  ["jsx", javascript({ jsx: true })],
  ["ts", javascript({ typescript: true })],
  ["mts", javascript({ typescript: true })],
  ["cts", javascript({ typescript: true })],
  ["tsx", javascript({ jsx: true, typescript: true })],
  ["html", html],
  ["htm", html],
  // No first-party pack for these. HTML mode still handles Svelte's script and style blocks, and the
  // markup of the others, but not their embedded C#.
  ["svelte", html],
  ["aspx", html],
  ["cshtml", html],
  ["razor", html],
  ["ascx", html],
  ["master", html],
  ["xml", xml],
  ["config", xml],
  ["csproj", xml],
  ["css", css],
  ["json", json],
  ["md", markdown],
  ["markdown", markdown],
  ["py", python],
  ["pyi", python],
  ["rs", rust],
  ["go", go],
  ["c", cpp],
  ["h", cpp],
  ["cc", cpp],
  ["cpp", cpp],
  ["cxx", cpp],
  ["hh", cpp],
  ["hpp", cpp],
  ["hxx", cpp],
  ["cs", csharp],
  ["yaml", yaml],
  ["yml", yaml],
  ["toml", toml],
]);

/** Null for a file with no language here, which shows as plain text. */
export function languageLoader(path: string): (() => Promise<LanguageSupport>) | null {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  // A leading dot is a hidden file's name, not an extension.
  if (dot <= 0) return null;
  return BY_EXTENSION.get(name.slice(dot + 1).toLowerCase()) ?? null;
}
