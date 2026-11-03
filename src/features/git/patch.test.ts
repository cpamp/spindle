import { describe, expect, it } from "vitest";
import { parsePatch } from "./patch";

const kinds = (patch: string) => parsePatch(patch).map((l) => l.kind);

describe("patch parser", () => {
  it("classifies headers, hunks and changed lines", () => {
    const patch = [
      "diff --git a/f.txt b/f.txt",
      "index 1234..5678 100644",
      "--- a/f.txt",
      "+++ b/f.txt",
      "@@ -1,3 +1,3 @@ fn main() {",
      " same",
      "-old",
      "+new",
      "\\ No newline at end of file",
      "",
    ].join("\n");
    expect(kinds(patch)).toEqual(["header", "header", "header", "header", "hunk", "context", "delete", "add", "note"]);
  });

  it("doesn't take changed lines that look like headers for headers", () => {
    const patch = [
      "--- a/f.txt",
      "+++ b/f.txt",
      "@@ -1,2 +1,2 @@",
      "-- x",
      "--- a/deleted-sql-comment",
      "++ y",
      "+++ b/added-line",
      "",
    ].join("\n");
    expect(kinds(patch)).toEqual(["header", "header", "hunk", "delete", "delete", "add", "add"]);
  });

  it("returns to headers on the next file", () => {
    const patch = [
      "diff --git a/one b/one",
      "@@ -1 +1 @@",
      "-a",
      "diff --git a/two b/two",
      "--- a/two",
      "@@ -1 +1 @@",
      "+b",
    ].join("\n");
    expect(kinds(patch)).toEqual(["header", "hunk", "delete", "header", "header", "hunk", "add"]);
  });

  it("strips a trailing carriage return and keeps the rest of the line", () => {
    const lines = parsePatch("@@ -1 +1 @@\r\n-old\r\n+new  \r\n");
    expect(lines.map((l) => l.text)).toEqual(["@@ -1 +1 @@", "-old", "+new  "]);
    expect(parsePatch("@@ -1 +1 @@\n+a\r\r\n")[1]?.text).toBe("+a\r");
  });

  it("treats binary notices as headers, and a blank hunk line as context", () => {
    expect(kinds("diff --git a/b b/b\nBinary files a/b and b/b differ\n")).toEqual(["header", "header"]);
    expect(kinds("@@ -1 +1 @@\n\n+a\n")).toEqual(["hunk", "context", "add"]);
  });

  it("handles empty output", () => {
    expect(parsePatch("")).toEqual([]);
  });

  it("keeps markup as plain text", () => {
    expect(parsePatch("@@ -1 +1 @@\n+<img src=x onerror=alert(1)>\n")[1]).toEqual({
      kind: "add",
      text: "+<img src=x onerror=alert(1)>",
    });
  });
});
