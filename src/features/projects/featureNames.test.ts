import { describe, expect, it } from "vitest";
import { branchFor, folderFor } from "./featureNames";

describe("feature names", () => {
  it("suggests a branch from the name", () => {
    expect(branchFor(" Checkout Redesign! ")).toBe("feature/checkout-redesign");
    expect(branchFor("  ")).toBe("");
  });

  it("previews the folder with the base folder's separators", () => {
    expect(folderFor("C:\\Users\\me\\features", "Checkout redesign")).toBe("C:\\Users\\me\\features\\Checkout-redesign");
    expect(folderFor("/home/me/features", "")).toBe("/home/me/features/name");
  });
});
