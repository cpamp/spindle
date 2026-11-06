import { beforeEach, describe, expect, it } from "vitest";
import { ui } from "./ui.svelte";

describe("switching tabs", () => {
  beforeEach(() => {
    ui.closeReview();
  });

  it("hides the panes while Settings shows and returns to them", () => {
    ui.openSettings();
    expect(ui.settingsOpen).toBe(true);
    expect(ui.panesVisible).toBe(false);
    ui.closeReview();
    expect(ui.settingsOpen).toBe(false);
    expect(ui.panesVisible).toBe(true);
  });

  it("leaves the Git tab for Settings and comes back where it was", () => {
    const workspace = { id: "w1", projectId: "p1", featureId: null } as Parameters<typeof ui.openReview>[0];
    ui.openReview(workspace);
    ui.openSettings();
    expect(ui.review).toBeNull();
    expect(ui.settingsOpen).toBe(true);
    ui.openGit(undefined);
    expect(ui.settingsOpen).toBe(false);
    expect(ui.review?.workspaceId).toBe("w1");
  });

  it("leaves Settings when an agent is selected", () => {
    ui.openSettings();
    ui.select("a1");
    expect(ui.settingsOpen).toBe(false);
    expect(ui.panesVisible).toBe(true);
  });
});
