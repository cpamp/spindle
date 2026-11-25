import { describe, expect, it } from "vitest";
import type { Agent, ProviderInfo, SessionIdSupport } from "../../services/agents";
import type { Workspace } from "../../services/projects";
import { startOptions } from "./start";

const agent = (id: string | null): Agent => ({
  id: "a", name: "a", provider: "codex", workspaceId: "w", executable: null, extraArgs: [],
  envOverrides: {}, lastProviderSessionId: id, notificationsEnabled: true, organizerMcpEnabled: false, createdByAgentId: null,
});
const provider = (sessionIds: SessionIdSupport): ProviderInfo => ({ id: "codex", displayName: "Codex CLI", sessionIds, organizerMcp: true });
const workspace = (missing: boolean): Workspace => ({
  id: "w", repoId: "r", featureId: null, name: "w", path: "C:/w", kind: "plain", branch: null, missing,
});
const ID = "0b0f4bb2-8a5e-4f3e-9d4b-1c2d3e4f5a6b";

describe("startOptions", () => {
  it("offers Resume only with a saved ID and a resumable provider", () => {
    expect(startOptions(agent(ID), provider("assigned"), workspace(false), false)).toEqual({ canStart: true, canResume: true, note: null });
    expect(startOptions(agent(null), provider("assigned"), workspace(false), false)).toEqual({ canStart: true, canResume: false, note: null });
    expect(startOptions(agent(ID), provider("manual"), workspace(false), false).canResume).toBe(true);
  });

  it("explains providers that can't resume or can't report an ID", () => {
    const none = startOptions(agent(ID), provider("unsupported"), workspace(false), false);
    expect(none).toMatchObject({ canStart: true, canResume: false });
    expect(none.note).toContain("can't resume");
    const manual = startOptions(agent(null), provider("manual"), workspace(false), false);
    expect(manual.canResume).toBe(false);
    expect(manual.note).toContain("Edit agent");
  });

  it("offers Resume after Codex reports an ID and explains capture before then", () => {
    expect(startOptions(agent(ID), provider("reported"), workspace(false), false)).toEqual({ canStart: true, canResume: true, note: null });
    expect(startOptions(agent(null), provider("reported"), workspace(false), false).note).toContain("/hooks");
    expect(startOptions(agent(null), provider("reported"), workspace(false), false).canResume).toBe(false);
  });

  it("blocks starts for a missing workspace folder", () => {
    const options = startOptions(agent(ID), provider("assigned"), workspace(true), false);
    expect(options).toMatchObject({ canStart: false, canResume: false });
    expect(options.note).toContain("C:/w is missing");
    expect(startOptions(agent(ID), provider("assigned"), undefined, false).canStart).toBe(false);
  });

  it("offers nothing while running", () => {
    expect(startOptions(agent(ID), provider("assigned"), workspace(false), true)).toEqual({ canStart: false, canResume: false, note: null });
  });
});
