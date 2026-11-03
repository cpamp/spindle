import { describe, expect, it } from "vitest";
import { languageLoader } from "./languages";

describe("language by file name", () => {
  it("finds a language from the extension, in any case", () => {
    for (const path of ["a.ts", "src/deep/a.TSX", "b.rs", "c.py", "d.svelte", "README.md", "e.json", "f.css", "g.html"]) {
      expect(languageLoader(path), path).not.toBeNull();
    }
  });

  it("gives files with no pack of their own the nearest language", () => {
    for (const path of ["App.svelte", "Default.aspx", "Views/Index.cshtml", "Pages/Home.razor", "Menu.ascx", "Site.master"]) expect(languageLoader(path), path).toBe(languageLoader("index.html"));
    for (const path of ["web.config", "App.Config", "packages.config", "src/App.csproj"]) expect(languageLoader(path), path).toBe(languageLoader("a.xml"));
    expect(languageLoader("vite.config.ts")).toBe(languageLoader("a.ts"));
  });

  it("covers the C and C++ extensions", () => {
    for (const path of ["a.c", "a.h", "a.cc", "a.cpp", "a.cxx", "a.hh", "a.hpp", "a.hxx"]) expect(languageLoader(path), path).toBe(languageLoader("a.cpp"));
    expect(languageLoader("a.yml")).toBe(languageLoader("a.yaml"));
  });

  it("leaves other files as plain text", () => {
    for (const path of ["Makefile", "a.unknown", ".json", ".config", "dir.rs/plain", "src/.env", "trailing."]) {
      expect(languageLoader(path), path).toBeNull();
    }
  });

  it("loads a real language", async () => {
    const expected = {
      "a.rs": "rust",
      "a.ts": "typescript",
      "a.tsx": "typescript",
      "a.svelte": "html",
      "a.aspx": "html",
      "a.cshtml": "html",
      "a.razor": "html",
      "a.ascx": "html",
      "a.master": "html",
      "a.csproj": "xml",
      "a.go": "go",
      "a.cpp": "cpp",
      "a.yaml": "yaml",
      "a.xml": "xml",
      "web.config": "xml",
      "a.cs": "csharp",
      "a.toml": "toml",
    };
    for (const [path, name] of Object.entries(expected)) {
      const support = await languageLoader(path)?.();
      expect(support?.language.name, path).toBe(name);
    }
  });
});
